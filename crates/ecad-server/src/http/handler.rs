//! Routing and replies. One handler takes every request, so that a wrong
//! path, a wrong method and bad JSON get an [`ApiError`] body like any
//! command's failure, not axum's plain-text defaults. The order: `Host`,
//! token, route, content type, body, command.
//!
//! `Api` is behind an async mutex and a command runs on a blocking thread
//! (it is CPU heavy), so a slow command holds up other commands, but never
//! the async threads that read and write sockets. `job_wait` can take
//! minutes, so it holds the lock only to find its job (a slow command can
//! delay its start) and waits without it: other commands are answered
//! meanwhile, `job_stop` among them.

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, Method, StatusCode};
use axum::response::Response;
use ecad_api::command::commands;
use ecad_api::command::JobWaitArgs;
use ecad_api::spec::{openapi, to_sorted_text};
use ecad_api::{Api, ApiError, ApiResult, Cancel, Command, Reply};
use serde_json::Value;
use tokio::sync::Mutex;

use super::guard::{self, Failure};
use crate::run;

/// The most a request body may be, in bytes. Arguments are paths and
/// names; this is plenty.
pub const BODY_LIMIT: usize = 1024 * 1024;

const COMMAND_PREFIX: &str = "/v1/";
const SPEC_PATH: &str = "/openapi.json";

/// What every request needs.
pub struct Shared {
    api: Arc<Mutex<Api>>,
    token: Option<String>,
    /// Loopback with no token: the `Host` is checked.
    check_host: bool,
    spec: String,
}

impl Shared {
    /// `loopback` is whether the server is bound to a loopback address.
    pub fn new(api: Api, token: Option<String>, loopback: bool) -> Shared {
        let check_host = loopback && token.is_none();
        Shared {
            api: Arc::new(Mutex::new(api)),
            token,
            check_host,
            spec: to_sorted_text(&openapi()),
        }
    }
}

/// Every request comes here.
pub async fn handle(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    match respond(&shared, request).await {
        Ok(response) => response,
        Err(failure) => failure_response(failure),
    }
}

async fn respond(shared: &Shared, request: Request) -> Result<Response, Failure> {
    guard::check_host(request.headers(), shared.check_host)?;
    guard::check_token(request.headers(), shared.token.as_deref())?;
    let path = request.uri().path().to_string();
    if path == SPEC_PATH {
        only(request.method(), Method::GET)?;
        return Ok(json_response(200, shared.spec.clone().into_bytes()));
    }
    let Some(name) = path.strip_prefix(COMMAND_PREFIX) else {
        return Err(not_found(format!("no route {path}")));
    };
    if !commands().iter().any(|c| c.name == name) {
        return Err(not_found(format!("no command {name}")));
    }
    only(request.method(), Method::POST)?;
    guard::check_json(request.headers())?;
    guard::check_length(request.headers(), BODY_LIMIT)?;
    let args = read_args(request.into_body()).await?;
    let reply = call(shared, name.to_string(), args).await;
    Ok(match reply {
        Ok(value) => json_response(200, value.to_string().into_bytes()),
        Err(error) => failure_response(Failure::new(error.code.http_status(), error)),
    })
}

fn not_found(message: String) -> Failure {
    Failure::new(404, ApiError::not_found(message))
}

/// 405 unless `method` is the one the route takes.
fn only(method: &Method, allowed: Method) -> Result<(), Failure> {
    if *method == allowed {
        return Ok(());
    }
    let allow = if allowed == Method::GET {
        "GET"
    } else {
        "POST"
    };
    let error = ApiError::bad_argument(format!("use {allow} here"));
    Err(Failure::new(405, error).with_header("allow", allow))
}

/// The body as the command's arguments: a JSON object, or nothing.
async fn read_args(body: Body) -> Result<Value, Failure> {
    let bytes = to_bytes(body, BODY_LIMIT)
        .await
        .map_err(|_| guard::too_large(BODY_LIMIT))?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&bytes).map_err(|e| {
        Failure::new(
            400,
            ApiError::bad_argument(format!("the body isn't JSON: {e}")),
        )
    })
}

/// Run a command on a blocking thread, holding the `Api` for its length.
async fn call(shared: &Shared, name: String, args: Value) -> ApiResult<Value> {
    let command = Command::from_args(&name, args)?;
    if let Command::JobWait(args) = command {
        return wait(shared, &args).await;
    }
    let mut api = shared.api.clone().lock_owned().await;
    let reply = blocking(move || run::carry_out(&mut api, command)).await??;
    run::to_json(reply)
}

/// `job_wait`, on a blocking thread, without the `Api`.
async fn wait(shared: &Shared, args: &JobWaitArgs) -> ApiResult<Value> {
    let waiter = shared.api.lock().await.waiter(args)?;
    let _hung_up = CancelOnDrop(waiter.cancel());
    let status = blocking(move || waiter.wait(&mut |_| {})).await?;
    run::to_json(Reply::JobWait(status))
}

/// Ends a wait when its call goes: a client that hangs up drops the call
/// partway, and its thread would wait on for no one.
struct CancelOnDrop(Cancel);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// Run `work` on a blocking thread.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ApiError::failed(format!("the command's thread ended: {e}")))
}

fn failure_response(failure: Failure) -> Response {
    let body = serde_json::to_vec(&failure.error).unwrap_or_default();
    let mut response = json_response(failure.status, body);
    if let Some((name, value)) = failure.header {
        response
            .headers_mut()
            .insert(name, header::HeaderValue::from_static(value));
    }
    response
}

/// JSON with `status`. Never cached, never sniffed, and never with CORS
/// headers.
fn json_response(status: u16, body: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(body));
    *response.status_mut() =
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    response
}

//! Running a command by name and JSON arguments on an [`Api`], as every way
//! in does it: MCP's tools, HTTP's routes and `call`. A panic inside a
//! command comes back as a `failed` error, not the end of the server.

use std::panic::{catch_unwind, AssertUnwindSafe};

use ecad_api::{Api, ApiError, ApiResult, Command, Reply};
use serde_json::Value;

/// Run `f` for the command `name`. A panic in it is a `failed` error.
pub fn guarded<T>(name: &str, f: impl FnOnce() -> ApiResult<T>) -> ApiResult<T> {
    catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(ApiError::failed(format!("{name} panicked"))))
}

/// The command `name` with `args`, carried out.
pub fn execute(api: &mut Api, name: &str, args: Value) -> ApiResult<Reply> {
    let command = Command::from_args(name, args)?;
    guarded(name, || api.call(command))
}

/// [`execute`], the reply as JSON.
pub fn run(api: &mut Api, name: &str, args: Value) -> ApiResult<Value> {
    to_json(execute(api, name, args)?)
}

/// A reply as JSON.
pub fn to_json(reply: Reply) -> ApiResult<Value> {
    serde_json::to_value(reply).map_err(|e| ApiError::failed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_api::{Config, ErrorCode};
    use serde_json::json;

    fn api() -> Api {
        Api::new(Config::default()).unwrap()
    }

    #[test]
    fn a_command_runs_by_name() {
        let reply = run(&mut api(), "sessions", Value::Null).unwrap();
        assert_eq!(reply, json!({"sessions": []}));
        let error = run(&mut api(), "nope", json!({})).unwrap_err();
        assert_eq!(error.code, ErrorCode::BadArgument);
    }

    #[test]
    fn a_panic_is_a_failed_error() {
        let result: ApiResult<()> = guarded("boom", || panic!("on purpose"));
        let error = result.unwrap_err();
        assert_eq!(error.code, ErrorCode::Failed);
        assert!(error.message.contains("boom"));
    }
}

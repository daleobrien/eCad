//! `ecad-server http [--addr 127.0.0.1:7878] [--token t] [--root DIR]...
//! [--library DIR]`: the commands over HTTP. `POST /v1/<command>` takes the
//! command's arguments as JSON and answers with its reply; `GET
//! /openapi.json` is the spec. Errors are always an [`ecad_api::ApiError`]
//! as JSON, with the status [`ecad_api::ErrorCode::http_status`] gives.
//!
//! Safety, for a server that can read and write files: it binds loopback
//! unless told otherwise, and any other address needs `--token`. With a
//! token every request, `/openapi.json` too, needs `Authorization: Bearer`.
//! A web page the user visits can't drive a local server: POSTs must be
//! `application/json` (which a page can't send across sites without a
//! preflight, and no CORS headers are ever sent), and on loopback with no
//! token a `Host` that isn't loopback is refused (DNS rebinding).
//!
//! - `guard`: the checks on a request; `handler`: routing and replies.

mod guard;
mod handler;

use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use axum::Router;
use ecad_api::Api;
use tokio::net::TcpListener;

use crate::options::Options;
use handler::Shared;

/// Where `http` listens when not told.
const DEFAULT_ADDR: &str = "127.0.0.1:7878";

/// `http`'s own options.
#[derive(Debug, PartialEq)]
struct Settings {
    addr: SocketAddr,
    token: Option<String>,
}

impl Settings {
    /// `--addr` and `--token` from `args`; anything else is refused. An
    /// address that isn't loopback needs a token.
    fn parse(args: &[String]) -> Result<Settings> {
        let mut addr = DEFAULT_ADDR.to_string();
        let mut token = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
                _ => (arg.as_str(), None),
            };
            if flag != "--addr" && flag != "--token" {
                bail!("http: unexpected argument {arg}");
            }
            let value = match inline.or_else(|| args.next().cloned()) {
                Some(value) if !value.is_empty() => value,
                _ => bail!("{flag} needs a value"),
            };
            if flag == "--addr" {
                addr = value;
            } else {
                token = Some(value);
            }
        }
        let addr = addr
            .to_socket_addrs()
            .with_context(|| format!("--addr {addr}: want host:port, as 127.0.0.1:7878"))?
            .next()
            .ok_or_else(|| anyhow!("--addr {addr}: no address"))?;
        if !addr.ip().is_loopback() && token.is_none() {
            bail!("http: {addr} isn't a loopback address, so --token is needed");
        }
        Ok(Settings { addr, token })
    }
}

/// `ecad-server http ...`: serve until the process is stopped.
pub fn run(args: &[String]) -> Result<()> {
    let (options, rest) = Options::take(args)?;
    let settings = Settings::parse(&rest)?;
    let api = Api::new(options.config())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    runtime.block_on(serve(settings, api, options.first_root()?))
}

async fn serve(settings: Settings, api: Api, folder: std::path::PathBuf) -> Result<()> {
    let listener = TcpListener::bind(settings.addr)
        .await
        .with_context(|| format!("could not listen on {}", settings.addr))?;
    let bound = listener.local_addr()?;
    let shared = Shared::new(api, settings.token.clone(), bound.ip().is_loopback());
    let app = Router::new()
        .fallback(handler::handle)
        .with_state(Arc::new(shared));
    eprintln!(
        "ecad-server http: listening on http://{bound} ({}; folder {})",
        if settings.token.is_some() {
            "token required"
        } else {
            "no token"
        },
        folder.display()
    );
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn loopback_needs_no_token_and_the_default_is_7878() {
        let s = Settings::parse(&[]).unwrap();
        assert_eq!(s.addr, "127.0.0.1:7878".parse().unwrap());
        assert_eq!(s.token, None);
        assert!(Settings::parse(&args(&["--addr", "[::1]:0"])).is_ok());
        assert!(Settings::parse(&args(&["--addr=localhost:9000"])).is_ok());
    }

    #[test]
    fn any_other_address_needs_a_token() {
        for addr in ["0.0.0.0:7878", "192.168.1.5:80", "[::]:80"] {
            assert!(Settings::parse(&args(&["--addr", addr])).is_err(), "{addr}");
        }
        let s = Settings::parse(&args(&["--addr", "0.0.0.0:7878", "--token", "t"])).unwrap();
        assert_eq!(s.token.as_deref(), Some("t"));
    }

    #[test]
    fn bad_options_are_refused() {
        for bad in [
            &["--addr"][..],
            &["--addr", "nonsense"],
            &["--token="],
            &["--port", "80"],
        ] {
            assert!(Settings::parse(&args(bad)).is_err(), "{bad:?}");
        }
    }
}

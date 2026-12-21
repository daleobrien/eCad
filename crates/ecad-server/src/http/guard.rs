//! The checks on a request before it reaches a command: the `Host` (DNS
//! rebinding), the bearer token, and the `Content-Type` of a POST. Each
//! gives a [`Failure`] to send back, or lets it through.

use std::net::IpAddr;

use axum::http::{header, HeaderMap};
use ecad_api::ApiError;

/// A refusal: a status and the error body, and a header some statuses
/// carry (`WWW-Authenticate` with 401, `Allow` with 405).
#[derive(Debug)]
pub struct Failure {
    pub status: u16,
    pub error: ApiError,
    pub header: Option<(&'static str, &'static str)>,
}

impl Failure {
    pub fn new(status: u16, error: ApiError) -> Failure {
        Failure {
            status,
            error,
            header: None,
        }
    }

    pub fn with_header(mut self, name: &'static str, value: &'static str) -> Failure {
        self.header = Some((name, value));
        self
    }
}

/// With `check` on (loopback, no token), only a loopback `Host` passes. A
/// page on another site that has rebound its name to 127.0.0.1 still sends
/// its own name as `Host`.
pub fn check_host(headers: &HeaderMap, check: bool) -> Result<(), Failure> {
    if !check {
        return Ok(());
    }
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    match host {
        Some(host) if host_is_loopback(host) => Ok(()),
        _ => Err(Failure::new(
            403,
            ApiError::unauthorized(
                "this server answers only to localhost or 127.0.0.1 unless it has a --token",
            ),
        )),
    }
}

/// Whether a `Host` value (`localhost:7878`, `[::1]:80`, `127.0.0.1`) names
/// the local machine.
pub fn host_is_loopback(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(inside) => inside.split(']').next().unwrap_or(""),
        None => match host.rsplit_once(':') {
            Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
            _ => host,
        },
    };
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    if name == "localhost" || name.ends_with(".localhost") {
        return true;
    }
    name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// With a token set, the request must carry it as `Authorization: Bearer`.
pub fn check_token(headers: &HeaderMap, token: Option<&str>) -> Result<(), Failure> {
    let Some(token) = token else { return Ok(()) };
    let refuse = |why: &str| {
        Failure::new(401, ApiError::unauthorized(why)).with_header("www-authenticate", "Bearer")
    };
    let Some(value) = headers.get(header::AUTHORIZATION) else {
        return Err(refuse("send the token as `Authorization: Bearer <token>`"));
    };
    let given = value
        .to_str()
        .ok()
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, given)| given.trim());
    match given {
        Some(given) if constant_time_eq(given.as_bytes(), token.as_bytes()) => Ok(()),
        Some(_) => Err(refuse("the token is wrong")),
        None => Err(refuse("send the token as `Authorization: Bearer <token>`")),
    }
}

/// Equal bytes, in a time that doesn't depend on where they first differ.
/// (The length can show; the token's length isn't the secret.)
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= usize::from(a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

/// A POST's body must be declared `application/json`: a web page can't
/// send that to another site without a preflight, which is never allowed.
pub fn check_json(headers: &HeaderMap) -> Result<(), Failure> {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .map(str::trim);
    match kind {
        Some(kind) if kind.eq_ignore_ascii_case("application/json") => Ok(()),
        _ => Err(Failure::new(
            415,
            ApiError::bad_argument("send the arguments with `Content-Type: application/json`"),
        )),
    }
}

/// A body that says it is over `limit` bytes is refused before any of it
/// is read. (One that doesn't say, or lies, is cut off at the limit as it
/// is read.)
pub fn check_length(headers: &HeaderMap, limit: usize) -> Result<(), Failure> {
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<usize>().ok());
    match declared {
        Some(length) if length > limit => Err(too_large(limit)),
        _ => Ok(()),
    }
}

/// 413, for a body over `limit` bytes.
pub fn too_large(limit: usize) -> Failure {
    Failure::new(
        413,
        ApiError::bad_argument(format!("the body is over {limit} bytes")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn with(name: header::HeaderName, value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(name, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn local_hosts_are_told_from_others() {
        for local in [
            "localhost",
            "localhost:7878",
            "LOCALHOST.:80",
            "app.localhost:1",
            "127.0.0.1",
            "127.0.0.1:7878",
            "127.5.5.5",
            "[::1]:80",
            "[::1]",
        ] {
            assert!(host_is_loopback(local), "{local}");
        }
        for other in [
            "evil.example",
            "evil.example:7878",
            "localhost.evil.example",
            "10.0.0.1:80",
            "0.0.0.0:80",
            "[::]:80",
            "127.0.0.1.evil.example",
            "",
        ] {
            assert!(!host_is_loopback(other), "{other}");
        }
    }

    #[test]
    fn the_host_is_checked_only_when_asked_and_must_be_there() {
        let evil = with(header::HOST, "evil.example");
        assert!(check_host(&evil, false).is_ok());
        assert_eq!(check_host(&evil, true).unwrap_err().status, 403);
        assert!(check_host(&HeaderMap::new(), true).is_err());
        assert!(check_host(&with(header::HOST, "localhost:1"), true).is_ok());
    }

    #[test]
    fn the_token_must_match() {
        let bearer = |v: &str| with(header::AUTHORIZATION, v);
        assert!(check_token(&HeaderMap::new(), None).is_ok());
        assert!(check_token(&bearer("Bearer s3cret"), Some("s3cret")).is_ok());
        assert!(check_token(&bearer("bearer  s3cret"), Some("s3cret")).is_ok());
        for bad in [
            "Bearer s3cre",
            "Bearer s3cret!",
            "Basic s3cret",
            "s3cret",
            "Bearer",
        ] {
            let failure = check_token(&bearer(bad), Some("s3cret")).unwrap_err();
            assert_eq!(failure.status, 401, "{bad}");
            assert!(failure.header.is_some());
        }
        assert!(check_token(&HeaderMap::new(), Some("s3cret")).is_err());
    }

    #[test]
    fn equality_is_exact() {
        assert!(constant_time_eq(b"", b""));
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(!constant_time_eq(b"abcd", b"abc"));
    }

    #[test]
    fn a_declared_length_over_the_limit_is_refused() {
        let length = |v: &str| with(header::CONTENT_LENGTH, v);
        assert!(check_length(&length("10"), 10).is_ok());
        assert_eq!(check_length(&length("11"), 10).unwrap_err().status, 413);
        assert!(check_length(&HeaderMap::new(), 10).is_ok());
    }

    #[test]
    fn only_json_posts_pass() {
        for ok in ["application/json", "Application/JSON; charset=utf-8"] {
            assert!(check_json(&with(header::CONTENT_TYPE, ok)).is_ok(), "{ok}");
        }
        for bad in [
            "text/plain",
            "application/x-www-form-urlencoded",
            "application/jsonp",
        ] {
            let failure = check_json(&with(header::CONTENT_TYPE, bad)).unwrap_err();
            assert_eq!(failure.status, 415, "{bad}");
        }
        assert!(check_json(&HeaderMap::new()).is_err());
    }
}

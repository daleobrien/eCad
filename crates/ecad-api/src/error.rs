//! The one error every command can give: a code a client can act on, and
//! a plain message saying what went wrong.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What kind of failure it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// No session, job, net, part, page, file, track or problem by that name.
    NotFound,
    /// The drawing has moved on from `base_revision` or since the routing
    /// job began, a routing job is running on it, the swap or fix a key names
    /// has changed, a part is locked, the drawing has unsaved changes the call
    /// would lose, or there's nothing to undo or redo.
    Conflict,
    /// A path outside the folders the server was given.
    OutsideRoot,
    /// The call's arguments don't make sense.
    BadArgument,
    /// The work itself failed: a file that won't read or write, a board
    /// that won't import.
    Failed,
    /// Over HTTP: the token is missing or wrong, or the `Host` isn't one
    /// the server answers. No command gives it.
    Unauthorized,
}

impl ErrorCode {
    /// The HTTP status this code is sent with. The spec documents the same
    /// table. (`Unauthorized` is 401 for the token and 403 for the host, so
    /// this is its usual one.)
    pub fn http_status(self) -> u16 {
        match self {
            ErrorCode::NotFound => 404,
            ErrorCode::Conflict => 409,
            ErrorCode::OutsideRoot => 403,
            ErrorCode::BadArgument => 400,
            ErrorCode::Failed => 500,
            ErrorCode::Unauthorized => 401,
        }
    }
}

/// A command's failure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> ApiError {
        ApiError {
            code,
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> ApiError {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> ApiError {
        Self::new(ErrorCode::Conflict, message)
    }

    pub fn outside_root(message: impl Into<String>) -> ApiError {
        Self::new(ErrorCode::OutsideRoot, message)
    }

    pub fn bad_argument(message: impl Into<String>) -> ApiError {
        Self::new(ErrorCode::BadArgument, message)
    }

    pub fn failed(message: impl Into<String>) -> ApiError {
        Self::new(ErrorCode::Failed, message)
    }

    pub fn unauthorized(message: impl Into<String>) -> ApiError {
        Self::new(ErrorCode::Unauthorized, message)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let code = serde_json::to_value(self.code)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        write!(f, "{code}: {}", self.message)
    }
}

impl std::error::Error for ApiError {}

/// What every command returns.
pub type ApiResult<T> = Result<T, ApiError>;

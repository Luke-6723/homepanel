use axum::{
    Json,
    extract::{
        rejection::{JsonRejection, PathRejection, QueryRejection},
        ws::rejection::WebSocketUpgradeRejection,
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use homepanel_protocol::{AgentError, ChangeStep};
use serde::Serialize;

use crate::{agent_client::CallError, cookie};

const SESSION_REQUIRED: &str = "session_required";

#[derive(Debug, Serialize)]
struct ErrorBody {
    code: &'static str,
    message: String,
    /// Text to show as it is: a tool's own error or a file difference.
    detail: Option<String>,
}

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    body: ErrorBody,
    retry_after_seconds: Option<i64>,
    clears_cookie: bool,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            body: ErrorBody {
                code,
                message: message.into(),
                detail: None,
            },
            retry_after_seconds: None,
            clears_cookie: false,
        }
    }

    /// Drops a session cookie that no longer works. A request that came without the
    /// cookie must not do this: another site can cause one, and would sign the user out.
    pub fn for_request_with_cookie(mut self) -> Self {
        self.clears_cookie = self.body.code == SESSION_REQUIRED;
        self
    }

    fn with_detail(mut self, detail: String) -> Self {
        self.body.detail = Some(detail);
        self
    }

    pub fn foreign_origin() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "foreign_origin",
            "This request did not come from the panel's own address.",
        )
    }

    pub fn not_found() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "There is nothing at this address.",
        )
    }

    /// The agent answered with a message that does not fit the request.
    pub fn unexpected_answer() -> Self {
        tracing::error!("the agent sent an unexpected answer");
        Self::internal()
    }

    pub fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong on the server. The system journal has the details.",
        )
    }

    fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_input", message)
    }
}

impl From<CallError> for ApiError {
    fn from(error: CallError) -> Self {
        match error {
            CallError::Agent(error) => error.into(),
            CallError::Unreachable(error) => {
                tracing::error!("the agent cannot be reached: {error}");
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "agent_unavailable",
                    "The homepanel agent is not answering.",
                )
            }
        }
    }
}

impl From<AgentError> for ApiError {
    fn from(error: AgentError) -> Self {
        match error {
            AgentError::SignInFailed => Self::new(
                StatusCode::UNAUTHORIZED,
                "sign_in_failed",
                "The username or password is wrong.",
            ),
            AgentError::TooManyAttempts {
                retry_after_seconds,
            } => Self {
                retry_after_seconds: Some(retry_after_seconds),
                ..Self::new(
                    StatusCode::TOO_MANY_REQUESTS,
                    "too_many_attempts",
                    too_many_attempts(retry_after_seconds),
                )
            },
            AgentError::SessionRequired => Self::new(
                StatusCode::UNAUTHORIZED,
                SESSION_REQUIRED,
                "Sign in to continue.",
            ),
            AgentError::InvalidInput(message) => Self::invalid_input(message),
            AgentError::NotFound(message) => Self::new(StatusCode::NOT_FOUND, "not_found", message),
            AgentError::ChangedOutside { path, difference } => Self::new(
                StatusCode::CONFLICT,
                "changed_outside",
                format!("{path} was changed outside homepanel, so nothing was saved."),
            )
            .with_detail(difference),
            AgentError::ChangeFailed {
                step,
                path,
                message,
                restore_error,
            } => change_failed(step, &path, message, restore_error),
            AgentError::ToolFailed { message, detail } => {
                Self::new(StatusCode::UNPROCESSABLE_ENTITY, "tool_failed", message)
                    .with_detail(detail)
            }
            AgentError::NotRecorded { path } => Self::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "not_recorded",
                format!("{path} was changed, but this could not be added to the activity log."),
            ),
            AgentError::Internal => Self::internal(),
        }
    }
}

fn too_many_attempts(retry_after_seconds: i64) -> String {
    let minutes = (retry_after_seconds + 59) / 60;
    if minutes <= 1 {
        return "Too many failed attempts. Try again in 1 minute.".to_owned();
    }

    format!("Too many failed attempts. Try again in {minutes} minutes.")
}

fn change_failed(
    step: ChangeStep,
    path: &str,
    message: String,
    restore_error: Option<String>,
) -> ApiError {
    let step = match step {
        ChangeStep::Validate => "checking the new version",
        ChangeStep::BackUp => "backing up the original",
        ChangeStep::Write => "writing the file",
        ChangeStep::Apply => "applying the change",
        ChangeStep::HealthCheck => "checking the service afterwards",
    };
    let Some(restore_error) = restore_error else {
        return ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "change_failed",
            format!("{path} was not changed. The problem came up while {step}."),
        )
        .with_detail(message);
    };

    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "restore_failed",
        format!(
            "The change to {path} failed while {step}, and the original could not be fully restored."
        ),
    )
    .with_detail(format!("{message}\n\nRestoring: {restore_error}"))
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self::invalid_input(rejection.body_text())
    }
}

impl From<PathRejection> for ApiError {
    fn from(rejection: PathRejection) -> Self {
        Self::invalid_input(rejection.body_text())
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self::invalid_input(rejection.body_text())
    }
}

impl From<WebSocketUpgradeRejection> for ApiError {
    fn from(rejection: WebSocketUpgradeRejection) -> Self {
        Self::invalid_input(rejection.body_text())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut response = (self.status, Json(self.body)).into_response();

        if let Some(seconds) = self.retry_after_seconds {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        if self.clears_cookie {
            response
                .headers_mut()
                .insert(header::SET_COOKIE, cookie::clear());
        }

        response
    }
}

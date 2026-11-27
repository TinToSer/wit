use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::broadcast;
use wit_automation::{AutomationDaemon, LiveEvent, WitStore};
use wit_core::GitEngine;
use wit_plugins::PluginManager;

#[derive(Clone)]
pub struct AppState {
    pub git: GitEngine,
    pub plugins: Arc<PluginManager>,
    pub store: Arc<WitStore>,
    pub daemon: Arc<AutomationDaemon>,
    pub events: broadcast::Sender<LiveEvent>,
    pub started_at: Instant,
    pub default_repo: Option<PathBuf>,
    pub dev_web_dist: Option<PathBuf>,
}

pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self(StatusCode::NOT_FOUND, msg.into())
    }
    pub fn internal(msg: impl Into<String>) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, msg.into())
    }
}

impl From<wit_core::WitError> for ApiError {
    fn from(e: wit_core::WitError) -> Self {
        match e {
            wit_core::WitError::InvalidRepo(m) | wit_core::WitError::InvalidArgument(m) => {
                Self(StatusCode::BAD_REQUEST, m)
            }
            other => Self(StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
        }
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, axum::Json(json!({ "error": self.1 }))).into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

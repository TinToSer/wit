use crate::state::{ApiError, ApiResult, AppState};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use wit_plugins::{CompareRequest, ComparatorOutput, CreatePluginRequest, MatchedPlugin, PluginManifest};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/plugins", get(list_plugins).post(create_plugin))
        .route("/plugins/reload", post(reload_plugins))
        .route("/plugins/toggle", post(toggle_plugin))
        .route("/plugins/match", get(match_plugins))
        .route("/plugins/compare", post(run_compare))
        .route("/plugins/{id}/assets/{*asset}", get(serve_plugin_asset))
}

async fn list_plugins(State(state): State<AppState>) -> Json<Vec<PluginManifest>> {
    Json(state.plugins.list())
}

async fn reload_plugins(State(state): State<AppState>) -> Json<Vec<PluginManifest>> {
    state.plugins.reload();
    Json(state.plugins.list())
}

#[derive(Deserialize)]
struct ToggleReq {
    id: String,
    enabled: bool,
}

async fn toggle_plugin(
    State(state): State<AppState>,
    Json(req): Json<ToggleReq>,
) -> ApiResult<Json<PluginManifest>> {
    Ok(Json(state.plugins.set_enabled(&req.id, req.enabled)?))
}

#[derive(Deserialize)]
struct MatchQuery {
    path: String,
    mime_type: Option<String>,
    magic_hex: Option<String>,
}

async fn match_plugins(
    State(state): State<AppState>,
    Query(q): Query<MatchQuery>,
) -> Json<Vec<MatchedPlugin>> {
    let mime = q.mime_type.as_deref().unwrap_or("");
    let magic = q.magic_hex.as_deref().unwrap_or("");
    Json(state.plugins.match_for_file(&q.path, mime, magic))
}

#[derive(Deserialize)]
struct RunCompareReq {
    repo: String,
    plugin_id: String,
    path: String,
    old_path: Option<String>,
    old_ref: String,
    new_ref: String,
}

async fn run_compare(
    State(state): State<AppState>,
    Json(req): Json<RunCompareReq>,
) -> ApiResult<Json<ComparatorOutput>> {
    let rp = PathBuf::from(req.repo.trim());
    let left_path = req.old_path.as_deref().unwrap_or(&req.path);
    let (left_blob, right_blob) = tokio::join!(
        state.git.read_blob(&rp, &req.old_ref, left_path),
        state.git.read_blob(&rp, &req.new_ref, &req.path)
    );

    let compare_req = CompareRequest {
        plugin_id: req.plugin_id,
        file_path: req.path,
        left_label: req.old_ref,
        right_label: req.new_ref,
        left_bytes: left_blob.map(|b| b.bytes).unwrap_or_default(),
        right_bytes: right_blob.map(|b| b.bytes).unwrap_or_default(),
        base_bytes: None,
    };

    let output = state.plugins.run_compare(compare_req).await?;
    Ok(Json(output))
}

async fn create_plugin(
    State(state): State<AppState>,
    Json(req): Json<CreatePluginRequest>,
) -> ApiResult<Json<PluginManifest>> {
    Ok(Json(state.plugins.create_custom_plugin(req)?))
}

async fn serve_plugin_asset(
    State(state): State<AppState>,
    AxumPath((id, asset)): AxumPath<(String, String)>,
) -> ApiResult<impl IntoResponse> {
    let path = state
        .plugins
        .resolve_asset_path(&id, &asset)
        .ok_or_else(|| ApiError::not_found("Plugin asset not found"))?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let mime = mime_guess::from_path(&path)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let ct = HeaderValue::from_str(&mime).unwrap_or_else(|_| HeaderValue::from_static("text/plain"));
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, ct),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src 'self' 'unsafe-inline' data: blob:;"),
            ),
        ],
        bytes,
    ))
}

#[allow(dead_code)]
fn _unused(_: Value) -> Value {
    json!({})
}

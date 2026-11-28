pub mod automation;
pub mod fs;
pub mod git;
pub mod plugins;

use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use rust_embed::RustEmbed;
use serde_json::json;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
struct EmbeddedAssets;

pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws_handler))
        .merge(fs::router())
        .merge(git::router())
        .merge(plugins::router())
        .merge(automation::router());

    // Restrict cross-origin requests strictly to local loopback dev/UI origins
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            origin
                .to_str()
                .map(|s| {
                    s.starts_with("http://127.0.0.1")
                        || s.starts_with("http://localhost")
                        || s.starts_with("https://127.0.0.1")
                        || s.starts_with("https://localhost")
                })
                .unwrap_or(false)
        }))
        .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION]);

    Router::new()
        .nest("/api", api)
        .fallback(static_handler)
        .layer(CompressionLayer::new())
        .layer(cors)
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "name": "wit",
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_secs": state.started_at.elapsed().as_secs(),
        "automation_enabled": state.store.get_automation_config().enabled,
        "watched_repos": state.daemon.watched_count(),
    }))
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.events.subscribe();

    let send_task = tokio::spawn(async move {
        while let Ok(evt) = rx.recv().await {
            if let Ok(text) = serde_json::to_string(&evt) {
                if sender.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        if matches!(msg, Message::Close(_)) {
            break;
        }
    }

    send_task.abort();
}

async fn static_handler(State(state): State<AppState>, uri: Uri) -> Response {
    let rel = uri.path().trim_start_matches('/');
    let target = if rel.is_empty() { "index.html" } else { rel };

    // 1. Prefer live disk assets if `web/dist` exists (great for zero-recompile frontend iteration)
    if let Some(ref dist_dir) = state.dev_web_dist {
        let candidate = dist_dir.join(target);
        if candidate.exists() && candidate.is_file() {
            if let Ok(bytes) = tokio::fs::read(&candidate).await {
                return asset_response(target, bytes);
            }
        }
        let fallback_index = dist_dir.join("index.html");
        if fallback_index.exists() {
            if let Ok(bytes) = tokio::fs::read(&fallback_index).await {
                return asset_response("index.html", bytes);
            }
        }
    }

    // 2. Fallback to embedded single-binary assets
    if let Some(file) = EmbeddedAssets::get(target) {
        return asset_response(target, file.data.into_owned());
    }
    if let Some(index) = EmbeddedAssets::get("index.html") {
        return asset_response("index.html", index.data.into_owned());
    }

    (StatusCode::NOT_FOUND, "UI assets not found").into_response()
}

fn asset_response(path: &str, bytes: Vec<u8>) -> Response {
    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let ct = HeaderValue::from_str(&mime).unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    (StatusCode::OK, [(header::CONTENT_TYPE, ct)], bytes).into_response()
}

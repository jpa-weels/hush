//! HTTP API and embedded web panel.

pub mod auth;

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rust_embed::RustEmbed;
use serde_json::json;

use crate::state::AppState;

pub struct ApiState {
    pub app: Arc<AppState>,
    setup_code: Mutex<Option<String>>,
    pub(crate) login_fail: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

impl ApiState {
    /// When no admin exists yet, generates and logs a one-time setup code.
    pub async fn new(app: Arc<AppState>) -> anyhow::Result<Arc<ApiState>> {
        let has_user = auth::user_exists(&app.db).await?;
        let code = (!has_user).then(|| format!("{:06}", rand::random::<u32>() % 1_000_000));
        if let Some(c) = &code {
            tracing::warn!("Código para criar o acesso ao painel: {c}");
        }
        Ok(Arc::new(ApiState { app, setup_code: Mutex::new(code), login_fail: Mutex::new(HashMap::new()) }))
    }

    pub fn setup_code(&self) -> Option<String> {
        self.setup_code.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn take_setup_code(&self) {
        *self.setup_code.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// JSON error `{ "error": "..." }` with a user-facing Portuguese message.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn new(code: StatusCode, msg: impl Into<String>) -> Self {
        Self(code, msg.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        tracing::error!("erro interno: {e:#}");
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Erro interno. Veja o log do servidor.".into())
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct WebAssets;

const NO_PANEL: &str = "<!DOCTYPE html><html lang=\"pt-BR\"><body><h1>Painel não compilado</h1><p>Rode npm run build na pasta web e compile de novo.</p></body></html>";

async fn static_or_index(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") || path == "api" {
        return ApiError::new(StatusCode::NOT_FOUND, "Rota não encontrada").into_response();
    }
    if let Some(f) = WebAssets::get(path).filter(|_| !path.is_empty()) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return ([(header::CONTENT_TYPE, mime.as_ref().to_string())], f.data.into_owned()).into_response();
    }
    match WebAssets::get("index.html") {
        Some(f) => ([(header::CONTENT_TYPE, "text/html; charset=utf-8".to_string())], f.data.into_owned()).into_response(),
        None => ([(header::CONTENT_TYPE, "text/html; charset=utf-8".to_string())], NO_PANEL).into_response(),
    }
}

pub fn router(api: Arc<ApiState>) -> Router {
    Router::new()
        .route("/api/auth/status", get(auth::status))
        .route("/api/auth/setup", post(auth::setup))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
        .fallback(static_or_index)
        .with_state(api)
}

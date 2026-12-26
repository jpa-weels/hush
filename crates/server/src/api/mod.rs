//! HTTP API and embedded web panel.

pub mod ai_routes;
pub mod backup_routes;
pub mod category_routes;
pub mod auth;
pub mod config_routes;
pub mod stats_routes;

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use axum::extract::{Request, State};
use axum::middleware::Next;
use rust_embed::RustEmbed;

use crate::i18n::Text;
use serde_json::json;

use crate::state::AppState;

pub struct ApiState {
    pub app: Arc<AppState>,
    setup_code: Mutex<Option<String>>,
    pub(crate) login_fail: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    /// Wrong setup codes (all clients together) and when the last one came.
    pub(crate) setup_fail: Mutex<(u32, Instant)>,
    /// Active recordings: id -> (client ip, start ts).
    pub(crate) recordings: Mutex<HashMap<u64, (String, i64)>>,
}

fn new_setup_code() -> String {
    format!("{:08}", rand::random::<u32>() % 100_000_000)
}

impl ApiState {
    /// When no admin exists yet, generates and logs a one-time setup code.
    pub async fn new(app: Arc<AppState>) -> anyhow::Result<Arc<ApiState>> {
        crate::i18n::load_lang(&app).await?;
        let has_user = auth::user_exists(&app.db).await?;
        let code = (!has_user).then(new_setup_code);
        if let Some(c) = &code {
            tracing::warn!("Código / Code para criar o acesso ao painel: {c}");
        }
        Ok(Arc::new(ApiState { app, setup_code: Mutex::new(code), login_fail: Mutex::new(HashMap::new()), setup_fail: Mutex::new((0, Instant::now())), recordings: Mutex::new(HashMap::new()) }))
    }

    pub fn setup_code(&self) -> Option<String> {
        self.setup_code.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Forgotten password, from the tray on the machine itself: removes the
    /// login and every session, and issues a new setup code.
    pub async fn reset_access(&self) -> anyhow::Result<String> {
        self.app
            .db
            .call(|c| {
                c.execute("DELETE FROM sessions", [])?;
                c.execute("DELETE FROM users", [])?;
                Ok(())
            })
            .await?;
        let code = new_setup_code();
        tracing::warn!("Acesso ao painel redefinido. Código / Code para criar o acesso: {code}");
        *self.setup_code.lock().unwrap_or_else(|e| e.into_inner()) = Some(code.clone());
        *self.setup_fail.lock().unwrap_or_else(|e| e.into_inner()) = (0, Instant::now());
        Ok(code)
    }

    pub(crate) fn take_setup_code(&self) {
        *self.setup_code.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// JSON error `{ "error": "..." }` with a message for the person, in the
/// three languages; [`localize`] answers in the language of the install.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub Text);

impl ApiError {
    pub fn new(code: StatusCode, msg: Text) -> Self {
        Self(code, msg)
    }
}

/// The message of an error response, picked up by [`localize`].
#[derive(Clone)]
struct ErrorText(Text);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut r = (self.0, Json(json!({ "error": self.1.pt }))).into_response();
        r.extensions_mut().insert(ErrorText(self.1));
        r
    }
}

/// Rewrites every error response in the language of the install.
async fn localize(State(api): State<Arc<ApiState>>, req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    match resp.extensions_mut().remove::<ErrorText>() {
        Some(ErrorText(t)) => (resp.status(), Json(json!({ "error": t.get(api.app.lang.get()) }))).into_response(),
        None => resp,
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        tracing::error!("erro interno: {e:#}");
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            Text::new("Erro interno. Veja o log do servidor.", "Internal error. Check the server log.", "Error interno. Revisa el registro del servidor."),
        )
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
        return ApiError::new(StatusCode::NOT_FOUND, Text::new("Rota não encontrada", "Route not found", "Ruta no encontrada")).into_response();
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
        .route("/api/auth/password", post(auth::change_password))
        .route("/api/language", put(auth::language_put))
        .route("/api/lists", get(config_routes::lists).post(config_routes::list_add))
        .route("/api/lists/update-all", post(config_routes::lists_update_all))
        .route("/api/lists/{id}", patch(config_routes::list_patch).delete(config_routes::list_delete))
        .route("/api/lists/{id}/update", post(config_routes::list_update))
        .route("/api/rules", get(config_routes::rules).post(config_routes::rule_add))
        .route("/api/rules/{id}", delete(config_routes::rule_delete))
        .route("/api/upstreams", get(config_routes::upstreams).put(config_routes::upstreams_put))
        .route("/api/upstreams/test", post(config_routes::upstream_test))
        .route("/api/upstreams/status", get(config_routes::upstreams_status))
        .route("/api/upstreams/mode", put(config_routes::upstreams_mode))
        .route("/api/upstreams/presets", get(config_routes::upstream_presets))
        .route("/api/clients", get(config_routes::clients))
        .route("/api/clients/prune", post(config_routes::clients_prune))
        .route("/api/clients/{ip}", put(config_routes::client_put).delete(config_routes::client_delete))
        .route("/api/settings", get(config_routes::settings).put(config_routes::settings_put))
        .route("/api/auto", get(config_routes::auto_list))
        .route("/api/auto/dismiss", post(config_routes::auto_dismiss))
        .route("/api/categories", get(category_routes::categories).put(category_routes::categories_put))
        .route("/api/categories/schedules", put(category_routes::schedules_put))
        .route("/api/groups", get(category_routes::groups).put(category_routes::groups_put))
        .route("/api/usage", get(category_routes::usage))
        .route("/api/backup", get(backup_routes::backup_get).post(backup_routes::backup_put))
        .route("/api/ai", get(ai_routes::ai_get).put(ai_routes::ai_put))
        .route("/api/ai/models", get(ai_routes::ai_models))
        .route("/api/ai/review", post(ai_routes::ai_review))
        .route("/api/ai/review-auto", post(ai_routes::ai_review_auto))
        .route("/api/ai/verdicts", delete(ai_routes::ai_clear))
        .route("/api/pause", get(config_routes::pause_get).post(config_routes::pause_post).delete(config_routes::pause_delete))
        .route("/api/stats/summary", get(stats_routes::summary))
        .route("/api/history", delete(stats_routes::history_clear))
        .route("/api/stats/timeseries", get(stats_routes::timeseries))
        .route("/api/stats/top", get(stats_routes::top))
        .route("/api/log", get(stats_routes::log))
        .route("/api/log/live", get(stats_routes::live))
        .route("/api/sites/search", get(stats_routes::sites_search))
        .route("/api/sites/domains", get(stats_routes::sites_domains))
        .route("/api/record/start", post(stats_routes::record_start))
        .route("/api/record/{id}/stop", post(stats_routes::record_stop))
        .fallback(static_or_index)
        .layer(axum::middleware::from_fn_with_state(api.clone(), localize))
        .with_state(api)
}

//! OpenAI review: settings (the key never goes back to the browser), models,
//! reviewing a recording, clearing verdicts.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::auth::AuthUser;
use super::{ApiError, ApiResult, ApiState};
use crate::ai::{self, AiSettings, Source, Verdict};

const NEED_KEY: &str = "Ligue a IA e cole a chave da OpenAI em Configurações";

fn bad(msg: &str) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, msg)
}

/// "sk-…wxyz": enough to recognize which key is saved.
fn key_hint(key: &str) -> Option<String> {
    let k = key.trim();
    if k.is_empty() {
        return None;
    }
    let tail: String = k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    Some(format!("{}…{tail}", k.chars().take(3).collect::<String>()))
}

/// Dollar rate the person typed, to show the cost in reais.
const USD_BRL: &str = "ai_usd_brl";

pub async fn ai_get(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Value>> {
    let s = api.app.ai.settings();
    let usd_brl: Option<f64> = api.app.db.setting_get(USD_BRL).await?;
    Ok(Json(json!({
        "enabled": s.enabled,
        "model": s.model,
        "key_set": !s.api_key.trim().is_empty(),
        "key_hint": key_hint(&s.api_key),
        "verdicts": api.app.ai.verdict_count(),
        "pending": api.app.ai.pending_len(),
        "last_error": api.app.ai.last_error(),
        "usd_brl": usd_brl,
        "usage": ai::spending(&api.app).await?,
    })))
}

#[derive(Deserialize)]
pub struct AiPut {
    enabled: bool,
    model: String,
    /// Missing: keep the saved key. Empty: remove it.
    api_key: Option<String>,
    /// R$ per US$. Missing: keep the saved one.
    usd_brl: Option<f64>,
}

pub async fn ai_put(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<AiPut>) -> ApiResult<StatusCode> {
    let model = b.model.trim().to_string();
    if model.is_empty() {
        return Err(bad("Escolha um modelo"));
    }
    if let Some(rate) = b.usd_brl {
        if !(rate.is_finite() && rate > 0.0 && rate < 1000.0) {
            return Err(bad("Cotação do dólar inválida"));
        }
    }
    let current = api.app.ai.settings();
    let api_key = b.api_key.map(|k| k.trim().to_string()).unwrap_or_else(|| current.api_key.clone());
    ai::save_settings(&api.app, AiSettings { enabled: b.enabled, api_key, model }).await?;
    if let Some(rate) = b.usd_brl {
        api.app.db.setting_set(USD_BRL, &rate).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn ai_models(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Value>> {
    let key = api.app.ai.settings().api_key.clone();
    if key.trim().is_empty() {
        return Err(bad("Cole a chave da OpenAI primeiro"));
    }
    let models = ai::list_models(&key).await.map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, format!("{e:#}")))?;
    Ok(Json(json!({ "models": models })))
}

#[derive(Deserialize)]
pub struct ReviewBody {
    domains: Vec<String>,
}

/// Reviews what a recording captured. Waits for the answer (a few seconds).
pub async fn ai_review(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<ReviewBody>) -> ApiResult<Json<Vec<Verdict>>> {
    if !api.app.ai.settings().ready() {
        return Err(bad(NEED_KEY));
    }
    if b.domains.len() > 2000 {
        return Err(bad("Domínios demais de uma vez"));
    }
    let verdicts = ai::review(&api.app, b.domains, Source::Recording)
        .await
        .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, format!("{e:#}")))?;
    Ok(Json(verdicts))
}

/// Sends to the AI the domains of the Automático page (last 7 days) that it
/// still catches and that have no verdict yet.
pub async fn ai_review_auto(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Value>> {
    if !api.app.ai.settings().ready() {
        return Err(bad(NEED_KEY));
    }
    let since = crate::db::now_ms() - 7 * 86_400_000;
    let domains: Vec<String> = api
        .app
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT DISTINCT domain FROM query_log WHERE ts_ms >= ?1 AND json_extract(reason, '$.kind') IN ('auto', 'auto_marked') LIMIT 2000",
            )?;
            let rows = st.query_map([since], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<String>>>()
        })
        .await?;
    let engine = api.app.engine.load();
    let todo: Vec<String> = domains
        .into_iter()
        .filter(|d| api.app.ai.lookup(d).is_none() && super::config_routes::caught_by_auto(&engine, d))
        .collect();
    let n = todo.len();
    if n > 0 {
        ai::review(&api.app, todo, Source::Auto)
            .await
            .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, format!("{e:#}")))?;
    }
    Ok(Json(json!({ "reviewed": n })))
}

pub async fn ai_clear(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<StatusCode> {
    ai::clear_verdicts(&api.app).await?;
    Ok(StatusCode::NO_CONTENT)
}

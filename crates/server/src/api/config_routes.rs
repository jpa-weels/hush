//! Lists, rules, upstreams, clients, settings and auto-detected domains.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::auth::AuthUser;
use super::{ApiError, ApiResult, ApiState};
use crate::db::now_ms;
use crate::i18n::{text_of, Text};
use crate::db::repo::{ListRow, RepoError, Rule, RuleKind};
use crate::state::RuntimeSettings;
use crate::updater::{list_path, rebuild_engine, update_all, update_list};
use crate::upstream::{probe, FallbackForwarder, UpstreamConfig, UpstreamKind};
use addns_core::domain::normalize;
use addns_core::engine::ListId;

pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(2);

fn bad(msg: Text) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, msg)
}

fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, Text::new("Não encontrado", "Not found", "No encontrado"))
}

// ---- lists ----

/// Adds how many domains each list puts in use, from the last engine rebuild.
fn with_in_use(api: &ApiState, mut row: ListRow) -> ListRow {
    row.in_use = api.app.list_in_use.load().get(&row.id).copied();
    row
}

pub async fn lists(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Vec<ListRow>>> {
    Ok(Json(api.app.db.lists_all().await?.into_iter().map(|r| with_in_use(&api, r)).collect()))
}

#[derive(Deserialize)]
pub struct NewList {
    name: String,
    url: String,
}

pub async fn list_add(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<NewList>) -> ApiResult<(StatusCode, Json<ListRow>)> {
    let name = b.name.trim();
    let url = b.url.trim();
    if name.is_empty() {
        return Err(bad(Text::new("Dê um nome para a lista", "Give the list a name", "Ponle un nombre a la lista")));
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(bad(Text::new("O endereço precisa começar com http:// ou https://", "The address must start with http:// or https://", "La dirección debe empezar con http:// o https://")));
    }
    let id = api.app.db.list_insert(name, url).await?;
    if update_list(&api.app, id).await.is_ok() {
        rebuild_engine(&api.app).await?;
    }
    let row = api.app.db.list_get(id).await?.ok_or_else(not_found)?;
    Ok((StatusCode::CREATED, Json(with_in_use(&api, row))))
}

#[derive(Deserialize)]
pub struct ListPatch {
    enabled: bool,
}

pub async fn list_patch(_: AuthUser, State(api): State<Arc<ApiState>>, Path(id): Path<ListId>, Json(b): Json<ListPatch>) -> ApiResult<StatusCode> {
    if !api.app.db.list_set_enabled(id, b.enabled).await? {
        return Err(not_found());
    }
    if b.enabled && !list_path(&api.app, id).exists() {
        let _ = update_list(&api.app, id).await;
    }
    rebuild_engine(&api.app).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_delete(_: AuthUser, State(api): State<Arc<ApiState>>, Path(id): Path<ListId>) -> ApiResult<StatusCode> {
    if !api.app.db.list_delete(id).await? {
        return Err(not_found());
    }
    let _ = std::fs::remove_file(list_path(&api.app, id));
    rebuild_engine(&api.app).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_update(_: AuthUser, State(api): State<Arc<ApiState>>, Path(id): Path<ListId>) -> ApiResult<Json<ListRow>> {
    let r = update_list(&api.app, id).await;
    if r.is_ok() {
        rebuild_engine(&api.app).await?;
    }
    Ok(Json(with_in_use(&api, api.app.db.list_get(id).await?.ok_or_else(not_found)?)))
}

pub async fn lists_update_all(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Vec<ListRow>>> {
    update_all(&api.app).await;
    Ok(Json(api.app.db.lists_all().await?.into_iter().map(|r| with_in_use(&api, r)).collect()))
}

// ---- rules ----

pub async fn rules(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Vec<Rule>>> {
    Ok(Json(api.app.db.rules_all().await?))
}

#[derive(Deserialize)]
pub struct NewRule {
    kind: RuleKind,
    domain: String,
}

pub async fn rule_add(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<NewRule>) -> ApiResult<(StatusCode, Json<Value>)> {
    let domain = normalize(&b.domain).ok_or_else(|| bad(Text::new("Domínio inválido", "Invalid domain", "Dominio no válido")))?;
    let opposite = match b.kind {
        RuleKind::Block => RuleKind::Allow,
        RuleKind::Allow => RuleKind::Block,
    };
    api.app.db.rule_delete_by_domain(opposite, &domain).await?;
    let id = match api.app.db.rule_add(b.kind, &domain).await {
        Ok(id) => id,
        Err(RepoError::Duplicate) => return Err(ApiError::new(StatusCode::CONFLICT, Text::new("Esse domínio já está na lista", "This domain is already on the list", "Este dominio ya está en la lista"))),
        Err(e) => return Err(anyhow::anyhow!(e.to_string()).into()),
    };
    rebuild_engine(&api.app).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "kind": b.kind, "domain": domain, "created": now_ms() }))))
}

pub async fn rule_delete(_: AuthUser, State(api): State<Arc<ApiState>>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    if !api.app.db.rule_delete(id).await? {
        return Err(not_found());
    }
    rebuild_engine(&api.app).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- upstreams ----

pub async fn upstreams(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Vec<UpstreamConfig>>> {
    Ok(Json(api.app.db.upstreams_all().await?))
}

pub async fn upstreams_put(_: AuthUser, State(api): State<Arc<ApiState>>, Json(ups): Json<Vec<UpstreamConfig>>) -> ApiResult<StatusCode> {
    let fwd = FallbackForwarder::new(ups.clone(), UPSTREAM_TIMEOUT).map_err(|e| bad(text_of(&e)))?;
    api.app.db.upstreams_replace(ups).await?;
    crate::upstream::install(&api.app, Box::new(fwd)).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The DNS page: mode and each upstream's average time.
pub async fn upstreams_status(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Value>> {
    let fastest = crate::upstream::fastest_setting(&api.app.db).await;
    Ok(Json(json!({ "fastest": fastest, "upstreams": api.app.forwarder.load().stats() })))
}

#[derive(Deserialize)]
pub struct UpstreamMode {
    fastest: bool,
}

pub async fn upstreams_mode(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<UpstreamMode>) -> ApiResult<StatusCode> {
    api.app.db.setting_set(crate::upstream::FASTEST_KEY, &b.fastest).await?;
    api.app.forwarder.load().set_fastest(b.fastest);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct ProbeResult {
    ok: bool,
    ms: Option<u32>,
    error: Option<String>,
}

pub async fn upstream_test(_: AuthUser, Json(cfg): Json<UpstreamConfig>) -> Json<ProbeResult> {
    Json(match probe(&cfg).await {
        Ok(d) => ProbeResult { ok: true, ms: Some(d.as_millis() as u32), error: None },
        Err(e) => ProbeResult { ok: false, ms: None, error: Some(e) },
    })
}

pub async fn upstream_presets(_: AuthUser) -> Json<Vec<UpstreamConfig>> {
    let p = |name: &str, kind, addr: &str| UpstreamConfig { name: name.into(), kind, addr: addr.into() };
    use UpstreamKind::*;
    Json(vec![
        p("Cloudflare", Udp, "1.1.1.1:53"),
        p("Cloudflare (DoH)", Doh, "https://cloudflare-dns.com/dns-query@1.1.1.1"),
        p("Cloudflare (DoT)", Dot, "one.one.one.one@1.1.1.1"),
        p("Cloudflare Malware (DoH)", Doh, "https://security.cloudflare-dns.com/dns-query@1.1.1.2"),
        p("Cloudflare Malware (DoT)", Dot, "security.cloudflare-dns.com@1.1.1.2"),
        p("Quad9", Udp, "9.9.9.9:53"),
        p("Quad9 (DoH)", Doh, "https://dns.quad9.net/dns-query@9.9.9.9"),
        p("Quad9 (DoT)", Dot, "dns.quad9.net@9.9.9.9"),
        p("Google", Udp, "8.8.8.8:53"),
        p("Google (DoH)", Doh, "https://dns.google/dns-query@8.8.8.8"),
        p("Google (DoT)", Dot, "dns.google@8.8.8.8"),
        p("AdGuard DNS", Udp, "94.140.14.14:53"),
        p("AdGuard DNS (DoH)", Doh, "https://dns.adguard-dns.com/dns-query@94.140.14.14"),
        p("AdGuard DNS (DoT)", Dot, "dns.adguard-dns.com@94.140.14.14"),
    ])
}

// ---- clients ----

#[derive(Serialize)]
pub struct ClientOut {
    /// IP, or "mac:<mac>" for a device that is away and whose IP went to another one.
    ip: String,
    name: Option<String>,
    last_seen_ms: Option<i64>,
    mac: Option<String>,
}

const CLIENTS_WINDOW_MS: i64 = 30 * 86_400_000;

pub async fn clients(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Vec<ClientOut>>> {
    let rows = api.app.db.clients_seen(now_ms() - CLIENTS_WINDOW_MS).await?;
    let macs: std::collections::HashMap<String, String> = crate::devices::bindings(&api.app).await?.into_iter().map(|(m, k)| (k, m)).collect();
    Ok(Json(rows.into_iter().map(|c| ClientOut { mac: macs.get(&c.ip).cloned(), ip: c.ip, name: c.name, last_seen_ms: c.last_seen_ms }).collect()))
}

pub async fn client_delete(_: AuthUser, State(api): State<Arc<ApiState>>, Path(ip): Path<String>) -> ApiResult<StatusCode> {
    let ip: std::net::IpAddr = ip.parse().map_err(|_| bad(Text::new("IP inválido", "Invalid IP", "IP no válida")))?;
    api.app.db.client_hide(&ip.to_string()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Keeps only the devices that used DNS in the last 24 hours.
pub async fn clients_prune(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<serde_json::Value>> {
    let now = now_ms();
    let removed = api.app.db.clients_prune(now - CLIENTS_WINDOW_MS, now - 86_400_000).await?;
    Ok(Json(serde_json::json!({ "removed": removed })))
}

#[derive(Deserialize)]
pub struct ClientName {
    name: Option<String>,
}

pub async fn client_put(_: AuthUser, State(api): State<Arc<ApiState>>, Path(ip): Path<String>, Json(b): Json<ClientName>) -> ApiResult<StatusCode> {
    let ip: std::net::IpAddr = ip.parse().map_err(|_| bad(Text::new("IP inválido", "Invalid IP", "IP no válida")))?;
    let name = b.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    api.app.db.client_set_name(&ip.to_string(), name).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- settings ----

pub async fn settings(_: AuthUser, State(api): State<Arc<ApiState>>) -> Json<RuntimeSettings> {
    Json((**api.app.settings.load()).clone())
}

pub async fn settings_put(_: AuthUser, State(api): State<Arc<ApiState>>, Json(s): Json<RuntimeSettings>) -> ApiResult<StatusCode> {
    if s.allowed_nets.is_empty() {
        return Err(bad(Text::new("Informe pelo menos uma faixa de IP permitida", "Enter at least one allowed IP range", "Escribe al menos un rango de IP permitido")));
    }
    if s.rate_limit == 0 || s.retention_days == 0 || s.list_interval_h == 0 {
        return Err(bad(Text::new("Os valores precisam ser maiores que zero", "The values must be greater than zero", "Los valores deben ser mayores que cero")));
    }
    let old = api.app.settings.load();
    let auto_changed = old.auto != s.auto || old.tz_offset_min != s.tz_offset_min;
    api.app.db.setting_set("runtime", &s).await?;
    api.app.settings.store(Arc::new(s));
    if auto_changed {
        rebuild_engine(&api.app).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

// ---- pause ----

#[derive(Serialize)]
pub struct PauseOut {
    paused: bool,
    /// End of the pause in ms; null when it lasts until resumed.
    until: Option<i64>,
}

pub async fn pause_get(_: AuthUser, State(api): State<Arc<ApiState>>) -> Json<PauseOut> {
    let until = api.app.paused_until();
    Json(PauseOut { paused: until.is_some(), until: until.filter(|u| *u != i64::MAX) })
}

#[derive(Deserialize)]
pub struct PauseBody {
    minutes: Option<u32>,
}

pub async fn pause_post(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<PauseBody>) -> ApiResult<StatusCode> {
    if matches!(b.minutes, Some(m) if m == 0 || m > 24 * 60) {
        return Err(bad(Text::new("A pausa vai de 1 minuto a 24 horas", "The pause goes from 1 minute to 24 hours", "La pausa va de 1 minuto a 24 horas")));
    }
    api.app.pause_for(b.minutes.map(|m| std::time::Duration::from_secs(m as u64 * 60)));
    Ok(StatusCode::NO_CONTENT)
}

pub async fn pause_delete(_: AuthUser, State(api): State<Arc<ApiState>>) -> StatusCode {
    api.app.resume();
    StatusCode::NO_CONTENT
}

// ---- auto ----

#[derive(Serialize)]
pub struct AutoRow {
    domain: String,
    /// Latest situation: auto, auto_marked, ai_block or ai_allow.
    kind: String,
    /// Highest Automático score seen (0 when only the AI saw it).
    score: i64,
    count: i64,
    last_ts: i64,
    /// The AI verdict, when there is one.
    ai: Option<Value>,
    /// Would the Automático catch it today? Old rows can come from an older,
    /// stricter version: those never reach the AI queue again.
    caught_now: bool,
    /// What happens to it today, same order as the DNS: manual_block,
    /// manual_allow, list, list_exception, ai_block, ai_allow, auto,
    /// auto_marked or none (passes).
    now: &'static str,
}

/// The Automático (name heuristic) catches it now, and no rule or list decides it first.
pub fn caught_by_auto(engine: &addns_core::engine::Engine, domain: &str) -> bool {
    matches!(engine.decide(domain).reason, addns_core::engine::Reason::Auto { .. } | addns_core::engine::Reason::AutoMarked { .. })
}

/// Today's decision for a domain, as the DNS would take it.
pub fn situation(engine: &addns_core::engine::Engine, ai: &crate::ai::Ai, domain: &str) -> &'static str {
    use addns_core::engine::Reason;
    let reason = engine.decide(domain).reason;
    if matches!(reason, Reason::None | Reason::Auto { .. } | Reason::AutoMarked { .. }) {
        match ai.lookup(domain) {
            Some(true) => return "ai_block",
            Some(false) => return "ai_allow",
            None => {}
        }
    }
    match reason {
        Reason::ManualBlock => "manual_block",
        Reason::Category { .. } => "category",
        Reason::ManualAllow => "manual_allow",
        Reason::List { .. } => "list",
        Reason::ListException { .. } => "list_exception",
        Reason::Auto { .. } => "auto",
        Reason::AutoMarked { .. } => "auto_marked",
        _ => "none",
    }
}

const AUTO_IGNORE: &str = "auto_ignore";

#[derive(Deserialize)]
pub struct Dismiss {
    domain: String,
}

/// Takes a domain off the Automático list and leaves it unblocked: your rules for it,
/// the AI verdict and the name heuristic all let it go. Lists and categories still apply.
pub async fn auto_dismiss(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<Dismiss>) -> ApiResult<StatusCode> {
    let domain = normalize(&b.domain).ok_or_else(|| bad(Text::new("Domínio inválido", "Invalid domain", "Dominio no válido")))?;
    api.app.db.rule_delete_by_domain(RuleKind::Block, &domain).await?;
    api.app.db.rule_delete_by_domain(RuleKind::Allow, &domain).await?;
    crate::ai::forget(&api.app, &domain).await?;
    let mut ignored = api.app.db.setting_get::<Vec<String>>(AUTO_IGNORE).await?.unwrap_or_default();
    if !ignored.contains(&domain) {
        ignored.push(domain);
        api.app.db.setting_set(AUTO_IGNORE, &ignored).await?;
    }
    rebuild_engine(&api.app).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn auto_list(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Vec<AutoRow>>> {
    let since = now_ms() - 7 * 86_400_000;
    let mut rows = api
        .app
        .db
        .call(move |c| {
            // One row per domain; `kind` comes from the newest query (SQLite takes
            // bare columns from the row that holds MAX(ts_ms)).
            let mut st = c.prepare(
                "SELECT q.domain, q.k, q.score, q.n, q.last, v.block, v.category, v.reason, v.source, v.model, v.ts_ms
                 FROM (SELECT domain, json_extract(reason, '$.kind') AS k, COALESCE(MAX(json_extract(reason, '$.score')), 0) AS score,
                              COUNT(*) AS n, MAX(ts_ms) AS last
                       FROM query_log WHERE ts_ms >= ?1 AND json_extract(reason, '$.kind') IN ('auto', 'auto_marked', 'ai_block', 'ai_allow')
                       GROUP BY domain) q
                 LEFT JOIN ai_verdicts v ON v.domain = q.domain
                 ORDER BY q.n DESC LIMIT 500",
            )?;
            let rows = st.query_map([since], |r| {
                let block: Option<bool> = r.get(5)?;
                let ai = match block {
                    Some(block) => Some(json!({
                        "block": block, "category": r.get::<_, String>(6)?, "reason": r.get::<_, String>(7)?,
                        "source": r.get::<_, String>(8)?, "model": r.get::<_, String>(9)?, "ts_ms": r.get::<_, i64>(10)?,
                    })),
                    None => None,
                };
                Ok(AutoRow { domain: r.get(0)?, kind: r.get(1)?, score: r.get(2)?, count: r.get(3)?, last_ts: r.get(4)?, ai, caught_now: false, now: "none" })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?;
    let ignored: std::collections::HashSet<String> = api.app.db.setting_get::<Vec<String>>(AUTO_IGNORE).await?.unwrap_or_default().into_iter().collect();
    rows.retain(|r| !ignored.contains(&r.domain));
    let engine = api.app.engine.load();
    for r in &mut rows {
        r.caught_now = caught_by_auto(&engine, &r.domain);
        r.now = situation(&engine, &api.app.ai, &r.domain);
    }
    Ok(Json(rows))
}

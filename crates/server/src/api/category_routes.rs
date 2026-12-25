//! Regras > Categorias: the catalog with each service's switch, and turning
//! one service or a whole card on and off.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::auth::AuthUser;
use super::{ApiError, ApiResult, ApiState};
use crate::categories::{self, Group, Schedule, CATALOG, GROUP_PREFIX};
use crate::i18n::Text;
use crate::state::AppState;
use crate::updater::{rebuild_engine, update_list};

async fn list_enabled(state: &AppState, url: &str) -> anyhow::Result<bool> {
    Ok(state.db.lists_all().await?.iter().any(|l| l.url == url && l.enabled))
}

pub async fn categories(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Value>> {
    let lang = api.app.lang.get();
    let on = categories::enabled(&api.app).await?;
    let schedules = categories::schedules(&api.app).await?;
    let now = categories::now_moment(&api.app);
    let of = |target: &str| -> Vec<&Schedule> { schedules.iter().filter(|s| s.target == target).collect() };
    let mut cards = Vec::new();
    for c in CATALOG {
        let mut services = Vec::new();
        for s in c.services {
            let enabled = match s.list {
                Some((_, url)) => list_enabled(&api.app, url).await?,
                None => on.contains(s.id),
            };
            let (blocked_now, next) = match s.list {
                Some(_) => (enabled, None),
                None => (
                    categories::blocked_at(&on, &schedules, s.id, now, None),
                    categories::next_change(&on, &schedules, s.id, now, None).map(|m| json!({ "weekday": m.weekday, "time": m.hhmm() })),
                ),
            };
            services.push(json!({
                "id": s.id, "name": s.name.get(lang), "domains": s.domains, "list": s.list.is_some(), "rewrite": s.rewrite, "enabled": enabled,
                "blocked_now": blocked_now, "next_change": next, "schedules": of(s.id),
            }));
        }
        cards.push(json!({ "id": c.id, "name": c.name.get(lang), "about": c.about.get(lang), "services": services, "schedules": of(c.id) }));
    }
    Ok(Json(Value::Array(cards)))
}

#[derive(Deserialize)]
pub struct Toggle {
    services: Vec<String>,
    enabled: bool,
}

pub async fn categories_put(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<Toggle>) -> ApiResult<StatusCode> {
    let mut found = Vec::new();
    for id in &b.services {
        found.push(categories::find(id).ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, Text::new("Serviço desconhecido", "Unknown service", "Servicio desconocido")))?);
    }
    let mut on = categories::enabled(&api.app).await?;
    for s in &found {
        match s.list {
            Some((name, url)) => toggle_list(&api.app, name, url, b.enabled).await?,
            None if b.enabled => {
                on.insert(s.id.to_string());
            }
            None => {
                on.remove(s.id);
            }
        }
    }
    api.app.db.setting_set("categories", &on).await?;
    rebuild_engine(&api.app).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct SchedIn {
    days: Vec<u8>,
    from: String,
    to: String,
    action: categories::SchedAction,
    #[serde(default)]
    devices: Vec<String>,
}

#[derive(Deserialize)]
pub struct SchedulesPut {
    target: String,
    schedules: Vec<SchedIn>,
}

/// Replaces every window of one card or service.
pub async fn schedules_put(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<SchedulesPut>) -> ApiResult<StatusCode> {
    let groups = categories::groups(&api.app).await?;
    let mut new = Vec::new();
    for s in b.schedules {
        let mut days = s.days;
        days.sort_unstable();
        days.dedup();
        let mut devices: Vec<String> = s.devices.iter().map(|d| d.trim().to_string()).collect();
        devices.sort();
        devices.dedup();
        let s = Schedule { target: b.target.clone(), days, from: s.from.trim().to_string(), to: s.to.trim().to_string(), action: s.action, devices };
        categories::validate_with(&s, &groups).map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, e))?;
        new.push(s);
    }
    if new.is_empty() && !CATALOG.iter().any(|c| c.id == b.target) && categories::find(&b.target).is_none() {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, Text::new("Cartão ou serviço desconhecido", "Unknown card or service", "Tarjeta o servicio desconocido")));
    }
    let mut all = categories::schedules(&api.app).await?;
    all.retain(|s| s.target != b.target);
    all.extend(new);
    api.app.db.setting_set("schedules", &all).await?;
    rebuild_engine(&api.app).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Creates or enables the list behind a service. A list never downloaded is
/// fetched in the background (it can be large), then the engine is rebuilt.
async fn toggle_list(state: &Arc<AppState>, name: &str, url: &str, enabled: bool) -> anyhow::Result<()> {
    let existing = state.db.lists_all().await?.into_iter().find(|l| l.url == url);
    let (id, fresh) = match existing {
        Some(l) => {
            state.db.list_set_enabled(l.id, enabled).await?;
            (l.id, l.last_updated.is_none())
        }
        None if enabled => (state.db.list_insert(name, url).await?, true),
        None => return Ok(()),
    };
    if enabled && fresh {
        let state = Arc::clone(state);
        tokio::spawn(async move {
            if update_list(&state, id).await.is_ok() {
                let _ = rebuild_engine(&state).await;
            }
        });
    }
    Ok(())
}

// ---- profiles (device groups) ----

pub async fn groups(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Vec<Group>>> {
    Ok(Json(categories::groups(&api.app).await?))
}

#[derive(Deserialize)]
pub struct GroupIn {
    #[serde(default)]
    id: Option<String>,
    name: String,
    devices: Vec<String>,
}

#[derive(Deserialize)]
pub struct GroupsPut {
    groups: Vec<GroupIn>,
}

/// Replaces every profile. A rule that named a deleted profile loses it, and
/// goes away when it named nothing else.
pub async fn groups_put(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<GroupsPut>) -> ApiResult<Json<Vec<Group>>> {
    let bad = |m: Text| ApiError::new(StatusCode::BAD_REQUEST, m);
    let mut out: Vec<Group> = Vec::new();
    let stamp = categories::now_ms();
    for (i, g) in b.groups.into_iter().enumerate() {
        let name = g.name.trim().to_string();
        if name.is_empty() {
            return Err(bad(Text::new("Dê um nome para o perfil", "Give the profile a name", "Ponle un nombre al perfil")));
        }
        if out.iter().any(|o| o.name.to_lowercase() == name.to_lowercase()) {
            return Err(bad(Text::new("Já existe um perfil com esse nome", "A profile with this name already exists", "Ya existe un perfil con ese nombre")));
        }
        let mut devices: Vec<String> = g.devices.iter().map(|d| d.trim().to_string()).collect();
        if !devices.iter().all(|d| crate::devices::valid_key(d)) {
            return Err(bad(Text::new("Aparelho inválido", "Invalid device", "Dispositivo no válido")));
        }
        devices.sort();
        devices.dedup();
        let id = g.id.filter(|id| !id.trim().is_empty()).unwrap_or_else(|| format!("p{stamp}{i}"));
        out.push(Group { id, name, devices });
    }
    api.app.db.setting_set("groups", &out).await?;

    let schedules: Vec<Schedule> = categories::schedules(&api.app)
        .await?
        .into_iter()
        .filter_map(|mut s| {
            let named = !s.devices.is_empty();
            s.devices.retain(|d| d.strip_prefix(GROUP_PREFIX).is_none_or(|id| out.iter().any(|g| g.id == id)));
            // A rule that only named deleted profiles now names nothing: drop it, or it would apply to everyone.
            (!(named && s.devices.is_empty())).then_some(s)
        })
        .collect();
    api.app.db.setting_set("schedules", &schedules).await?;
    rebuild_engine(&api.app).await?;
    Ok(Json(out))
}

// ---- usage per device ----

#[derive(Deserialize)]
pub struct UsageQuery {
    client: String,
    /// 1 = today (since local midnight), otherwise the last N days.
    #[serde(default = "one")]
    days: u32,
}

fn one() -> u32 {
    1
}

/// Which catalog service a domain belongs to (block services only, catalog order).
fn service_of(domain: &str) -> Option<(&'static categories::Card, &'static categories::Service)> {
    CATALOG.iter().find_map(|c| {
        c.services
            .iter()
            .filter(|s| s.list.is_none() && s.rewrite.is_none())
            .find(|s| s.domains.iter().any(|d| domain == *d || domain.ends_with(&format!(".{d}"))))
            .map(|s| (c, s))
    })
}

/// Per service a device used: queries, blocked tries, minutes with DNS activity, last time.
pub async fn usage(_: AuthUser, State(api): State<Arc<ApiState>>, axum::extract::Query(q): axum::extract::Query<UsageQuery>) -> ApiResult<Json<Value>> {
    let lang = api.app.lang.get();
    let now = categories::now_ms();
    let from = if q.days <= 1 {
        let off = api.app.settings.load().tz_offset_min as i64 * 60_000;
        let local = now + off;
        local - local.rem_euclid(86_400_000) - off
    } else {
        now - q.days.min(90) as i64 * 86_400_000
    };
    let client = q.client.trim().to_string();
    let c2 = client.clone();
    let per_domain: Vec<(String, i64, i64, i64)> = api
        .app
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT domain, COUNT(*), SUM(action = 'block'), MAX(ts_ms) FROM query_log WHERE client = ?1 AND ts_ms >= ?2 GROUP BY domain",
            )?;
            let rows = st.query_map(rusqlite::params![c2, from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            rows.collect::<Result<Vec<_>, _>>()
        })
        .await?;

    // service id -> (card, service, queries, blocked, last, domains)
    let mut by: Vec<(&categories::Card, &categories::Service, i64, i64, i64, Vec<String>)> = Vec::new();
    for (domain, n, blocked, last) in per_domain {
        let Some((card, svc)) = service_of(&domain) else { continue };
        match by.iter_mut().find(|e| e.1.id == svc.id) {
            Some(e) => {
                e.2 += n;
                e.3 += blocked;
                e.4 = e.4.max(last);
                e.5.push(domain);
            }
            None => by.push((card, svc, n, blocked, last, vec![domain])),
        }
    }
    let mut out = Vec::new();
    for (card, svc, n, blocked, last, domains) in by {
        let c2 = client.clone();
        let minutes: i64 = api
            .app
            .db
            .call(move |c| {
                let marks = vec!["?"; domains.len()].join(",");
                let sql = format!("SELECT COUNT(DISTINCT ts_ms / 60000) FROM query_log WHERE client = ? AND ts_ms >= ? AND domain IN ({marks})");
                let mut params: Vec<rusqlite::types::Value> = vec![c2.into(), from.into()];
                params.extend(domains.into_iter().map(rusqlite::types::Value::from));
                c.query_row(&sql, rusqlite::params_from_iter(params), |r| r.get(0))
            })
            .await?;
        out.push(json!({
            "card": card.id, "card_name": card.name.get(lang), "service": svc.id, "name": svc.name.get(lang),
            "queries": n, "blocked": blocked, "minutes": minutes, "last_ts": last,
        }));
    }
    out.sort_by(|a, b| (b["minutes"].as_i64(), b["queries"].as_i64()).cmp(&(a["minutes"].as_i64(), a["queries"].as_i64())));
    Ok(Json(json!({ "from_ms": from, "services": out })))
}

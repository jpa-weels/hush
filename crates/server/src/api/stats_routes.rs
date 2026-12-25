//! Metrics, query log, live stream, Sites and recording.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures_util::{Stream, StreamExt};
use rusqlite::params_from_iter;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;

use super::auth::AuthUser;
use super::{ApiError, ApiResult, ApiState};
use crate::db::now_ms;
use crate::i18n::Text;
use addns_core::domain::registrable;
use addns_core::engine::{Engine, Reason};

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;
const MAX_RECORDING_MS: i64 = 10 * 60_000;

fn range_ms(r: Option<&str>) -> i64 {
    match r.unwrap_or("24h") {
        "7d" => 7 * DAY_MS,
        "30d" => 30 * DAY_MS,
        _ => DAY_MS,
    }
}

// ---- summary / timeseries / top ----

pub async fn summary(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Value>> {
    let since = now_ms() - DAY_MS;
    let (total, blocked, auto): (i64, i64, i64) = api
        .app
        .db
        .call(move |c| {
            c.query_row(
                "SELECT COALESCE(SUM(total),0), COALESCE(SUM(blocked),0), COALESCE(SUM(auto_blocked),0) FROM hourly WHERE hour_ts >= ?1",
                [since - since.rem_euclid(HOUR_MS)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })
        .await?;
    let pct = |a: f64, b: f64| if b == 0.0 { 0.0 } else { (a / b * 1000.0).round() / 10.0 };
    let (hits, misses) = (api.app.cache.hits() as f64, api.app.cache.misses() as f64);
    Ok(Json(json!({
        "total_today": total,
        "blocked_today": blocked,
        "blocked_pct": pct(blocked as f64, total as f64),
        "auto_blocked_today": auto,
        "upstream_avg_ms": (api.app.metrics.upstream_avg_ms() * 10.0).round() / 10.0,
        "cache_hit_pct": pct(hits, hits + misses),
        "rules_active": api.app.engine.load().rule_count(),
        "log_dropped": api.app.log.dropped(),
        "servfail": api.app.metrics.servfail.load(Ordering::Relaxed),
    })))
}

#[derive(Deserialize)]
pub struct RangeQ {
    range: Option<String>,
}

/// Apaga o histórico: as consultas linha a linha e o resumo por hora.
pub async fn history_clear(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<StatusCode> {
    api.app.log.flush().await;
    api.app
        .db
        .call(|c| {
            c.execute_batch("DELETE FROM query_log; DELETE FROM hourly;")
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn timeseries(_: AuthUser, State(api): State<Arc<ApiState>>, Query(q): Query<RangeQ>) -> ApiResult<Json<Value>> {
    let span = range_ms(q.range.as_deref());
    let bucket = if span <= DAY_MS { HOUR_MS } else { DAY_MS };
    let since = now_ms() - span;
    let rows: Vec<(i64, i64, i64)> = api
        .app
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT (hour_ts / ?2) * ?2 AS b, SUM(total), SUM(blocked) FROM hourly WHERE hour_ts >= ?1 GROUP BY b ORDER BY b",
            )?;
            let rows = st.query_map([since - since.rem_euclid(HOUR_MS), bucket], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
        .await?;
    Ok(Json(json!(rows.into_iter().map(|(ts, total, blocked)| json!({"ts": ts, "total": total, "blocked": blocked})).collect::<Vec<_>>())))
}

#[derive(Deserialize)]
pub struct TopQ {
    kind: Option<String>,
    range: Option<String>,
    limit: Option<u32>,
}

pub async fn top(_: AuthUser, State(api): State<Arc<ApiState>>, Query(q): Query<TopQ>) -> ApiResult<Json<Value>> {
    let since = now_ms() - range_ms(q.range.as_deref());
    let limit = q.limit.unwrap_or(10).clamp(1, 100) as i64;
    let kind = q.kind.unwrap_or_else(|| "domains".into());
    let rows: Vec<(String, Option<String>, i64)> = api
        .app
        .db
        .call(move |c| {
            let sql = match kind.as_str() {
                "clients" => "SELECT client, (SELECT name FROM clients WHERE ip = client), SUM(total) AS n FROM hourly WHERE hour_ts >= ?1 GROUP BY client ORDER BY n DESC LIMIT ?2",
                "blocked" => "SELECT domain, NULL, COUNT(*) AS n FROM query_log WHERE ts_ms >= ?1 AND action = 'block' GROUP BY domain ORDER BY n DESC LIMIT ?2",
                _ => "SELECT domain, NULL, COUNT(*) AS n FROM query_log WHERE ts_ms >= ?1 GROUP BY domain ORDER BY n DESC LIMIT ?2",
            };
            let mut st = c.prepare(sql)?;
            let rows = st.query_map([since, limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
        .await?;
    Ok(Json(json!(rows.into_iter().map(|(key, name, count)| json!({"key": key, "name": name, "count": count})).collect::<Vec<_>>())))
}

// ---- log ----

#[derive(Deserialize)]
pub struct LogQ {
    client: Option<String>,
    q: Option<String>,
    only_blocked: Option<bool>,
    before_ts: Option<i64>,
    limit: Option<u32>,
}

#[derive(Serialize)]
pub struct LogRow {
    ts_ms: i64,
    client: String,
    client_name: Option<String>,
    domain: String,
    qtype: u16,
    action: String,
    reason: Value,
    upstream: Option<String>,
    elapsed_us: i64,
    cached: bool,
}

pub async fn log(_: AuthUser, State(api): State<Arc<ApiState>>, Query(q): Query<LogQ>) -> ApiResult<Json<Vec<LogRow>>> {
    api.app.log.flush().await;
    let rows = api
        .app
        .db
        .call(move |c| {
            let mut sql = String::from(
                "SELECT ts_ms, client, (SELECT name FROM clients WHERE ip = client), domain, qtype, action, reason, upstream, elapsed_us, cached FROM query_log WHERE 1=1",
            );
            let mut args: Vec<rusqlite::types::Value> = vec![];
            if let Some(cl) = q.client.filter(|s| !s.is_empty()) {
                sql.push_str(" AND client = ?");
                args.push(cl.into());
            }
            if let Some(s) = q.q.filter(|s| !s.is_empty()) {
                sql.push_str(" AND domain LIKE ?");
                args.push(format!("%{}%", s.to_lowercase()).into());
            }
            if q.only_blocked.unwrap_or(false) {
                sql.push_str(" AND action = 'block'");
            }
            if let Some(b) = q.before_ts {
                sql.push_str(" AND ts_ms < ?");
                args.push(b.into());
            }
            sql.push_str(" ORDER BY ts_ms DESC, rowid DESC LIMIT ?");
            args.push((q.limit.unwrap_or(100).clamp(1, 1000) as i64).into());
            let mut st = c.prepare(&sql)?;
            let rows = st.query_map(params_from_iter(args), |r| {
                let reason: String = r.get(6)?;
                Ok(LogRow {
                    ts_ms: r.get(0)?,
                    client: r.get(1)?,
                    client_name: r.get(2)?,
                    domain: r.get(3)?,
                    qtype: r.get(4)?,
                    action: r.get(5)?,
                    reason: serde_json::from_str(&reason).unwrap_or(Value::Null),
                    upstream: r.get(7)?,
                    elapsed_us: r.get(8)?,
                    cached: r.get(9)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct LiveQ {
    client: Option<String>,
}

pub async fn live(_: AuthUser, State(api): State<Arc<ApiState>>, Query(q): Query<LiveQ>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let filter: Option<IpAddr> = q.client.and_then(|c| c.parse().ok());
    let stream = BroadcastStream::new(api.app.log.subscribe()).filter_map(move |r| async move {
        let ev = r.ok()?;
        if filter.is_some_and(|f| f != ev.client) {
            return None;
        }
        Some(Ok(Event::default().json_data(&ev).unwrap_or_default()))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

// ---- sites ----

#[derive(Deserialize)]
pub struct SearchQ {
    q: String,
    client: Option<String>,
    range: Option<String>,
}

fn matches_site(reg: &str, q: &str) -> bool {
    reg == q || reg.starts_with(&format!("{q}."))
}

pub async fn sites_search(_: AuthUser, State(api): State<Arc<ApiState>>, Query(q): Query<SearchQ>) -> ApiResult<Json<Value>> {
    api.app.log.flush().await;
    let needle = q.q.trim().to_lowercase();
    if needle.is_empty() {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, Text::new("Digite o nome de um site", "Type the name of a site", "Escribe el nombre de un sitio")));
    }
    let since = now_ms() - range_ms(q.range.as_deref());
    let like = format!("%{needle}%");
    let client = q.client.filter(|c| !c.is_empty());
    let rows: Vec<(String, String, Option<String>, i64, i64)> = api
        .app
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT domain, client, (SELECT name FROM clients WHERE ip = client), MIN(ts_ms), COUNT(*) FROM query_log
                 WHERE ts_ms >= ?1 AND domain LIKE ?2 AND (?3 IS NULL OR client = ?3) GROUP BY domain, client LIMIT 5000",
            )?;
            let rows = st.query_map(rusqlite::params![since, like, client], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
            rows.collect()
        })
        .await?;
    let mut groups: HashMap<(String, String), (Option<String>, i64, i64)> = HashMap::new();
    for (domain, client, name, first, n) in rows {
        let Some(reg) = registrable(&domain) else { continue };
        if !matches_site(&reg, &needle) {
            continue;
        }
        let g = groups.entry((reg, client)).or_insert((name, first, 0));
        g.1 = g.1.min(first);
        g.2 += n;
    }
    let mut out: Vec<Value> = groups
        .into_iter()
        .map(|((site, client), (name, first, visits))| json!({"site": site, "client": client, "client_name": name, "first_ts": first, "visits": visits}))
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v["visits"].as_i64().unwrap_or(0)));
    Ok(Json(json!(out)))
}

#[derive(Serialize)]
pub struct SiteDomain {
    domain: String,
    registrable: Option<String>,
    count: i64,
    status: &'static str,
    known_ad: bool,
    #[serde(skip)]
    first_ts: i64,
}

fn status_of(engine: &Engine, ai: &crate::ai::Ai, domain: &str) -> &'static str {
    let reason = engine.decide(domain).reason;
    // Same order as the DNS: the AI acts only where no rule or list decided.
    if matches!(reason, Reason::None | Reason::Auto { .. } | Reason::AutoMarked { .. }) {
        match ai.lookup(domain) {
            Some(true) => return "blocked_ai",
            Some(false) => return "allowed_ai",
            None => {}
        }
    }
    match reason {
        Reason::List { .. } => "blocked_list",
        Reason::ManualBlock | Reason::Category { .. } => "blocked_manual",
        Reason::Auto { .. } => "blocked_auto",
        Reason::AutoMarked { .. } => "marked_auto",
        _ => "allowed",
    }
}

/// Counts queries per domain inside the given (client, from, to) intervals.
async fn aggregate(api: &ApiState, intervals: Vec<(String, i64, i64)>) -> ApiResult<Vec<SiteDomain>> {
    let rows: Vec<(String, i64, i64)> = api
        .app
        .db
        .call(move |c| {
            let mut acc: HashMap<String, (i64, i64)> = HashMap::new();
            let mut st = c.prepare("SELECT domain, COUNT(*), MIN(ts_ms) FROM query_log WHERE client = ?1 AND ts_ms BETWEEN ?2 AND ?3 GROUP BY domain")?;
            for (client, a, b) in &intervals {
                let rows = st.query_map(rusqlite::params![client, a, b], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
                for row in rows {
                    let (d, n, first) = row?;
                    let e = acc.entry(d).or_insert((0, first));
                    e.0 += n;
                    e.1 = e.1.min(first);
                }
            }
            Ok(acc.into_iter().map(|(d, (n, f))| (d, n, f)).collect())
        })
        .await?;
    let engine = api.app.engine.load();
    let mut out: Vec<SiteDomain> = rows
        .into_iter()
        .map(|(domain, count, first_ts)| SiteDomain {
            registrable: registrable(&domain),
            status: status_of(&engine, &api.app.ai, &domain),
            known_ad: engine.is_known_ad(&domain),
            domain,
            count,
            first_ts,
        })
        .collect();
    out.sort_by(|a, b| b.known_ad.cmp(&a.known_ad).then(b.count.cmp(&a.count)).then(a.first_ts.cmp(&b.first_ts)).then(a.domain.cmp(&b.domain)));
    Ok(out)
}

#[derive(Deserialize)]
pub struct DomainsQ {
    site: String,
    client: Option<String>,
    range: Option<String>,
}

pub async fn sites_domains(_: AuthUser, State(api): State<Arc<ApiState>>, Query(q): Query<DomainsQ>) -> ApiResult<Json<Vec<SiteDomain>>> {
    api.app.log.flush().await;
    let site = q.site.trim().to_lowercase();
    let since = now_ms() - range_ms(q.range.as_deref());
    let (before, after) = api.app.settings.load().sites_window;
    let like = format!("%{site}");
    let client = q.client.filter(|c| !c.is_empty());
    let anchors: Vec<(String, String, i64)> = api
        .app
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT domain, client, ts_ms FROM query_log WHERE ts_ms >= ?1 AND domain LIKE ?2 AND (?3 IS NULL OR client = ?3)
                 ORDER BY ts_ms DESC LIMIT 2000",
            )?;
            let rows = st.query_map(rusqlite::params![since, like, client], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
        .await?;
    // merge overlapping windows per client
    let mut per_client: HashMap<String, Vec<(i64, i64)>> = HashMap::new();
    for (domain, client, ts) in anchors {
        if registrable(&domain).as_deref() != Some(site.as_str()) {
            continue;
        }
        per_client.entry(client).or_default().push((ts - before as i64 * 1000, ts + after as i64 * 1000));
    }
    let mut intervals = Vec::new();
    for (client, mut w) in per_client {
        w.sort();
        let mut cur: Option<(i64, i64)> = None;
        for (a, b) in w {
            cur = match cur {
                Some((ca, cb)) if a <= cb => Some((ca, cb.max(b))),
                Some(prev) => {
                    intervals.push((client.clone(), prev.0, prev.1));
                    Some((a, b))
                }
                None => Some((a, b)),
            };
        }
        if let Some((a, b)) = cur {
            intervals.push((client.clone(), a, b));
        }
    }
    Ok(Json(aggregate(&api, intervals).await?))
}

// ---- recording ----

#[derive(Deserialize)]
pub struct RecordStart {
    client: String,
}

pub async fn record_start(_: AuthUser, State(api): State<Arc<ApiState>>, Json(b): Json<RecordStart>) -> ApiResult<Json<Value>> {
    let ip: IpAddr = b.client.trim().parse().map_err(|_| ApiError::new(StatusCode::BAD_REQUEST, Text::new("Escolha um aparelho", "Choose a device", "Elige un dispositivo")))?;
    let id: u64 = rand::random::<u32>() as u64;
    api.recordings.lock().unwrap_or_else(|e| e.into_inner()).insert(id, (ip.to_string(), now_ms()));
    Ok(Json(json!({ "id": id })))
}

pub async fn record_stop(_: AuthUser, State(api): State<Arc<ApiState>>, Path(id): Path<u64>) -> ApiResult<Json<Vec<SiteDomain>>> {
    let rec = api.recordings.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    let (client, start) = rec.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, Text::new("Gravação não encontrada", "Recording not found", "Grabación no encontrada")))?;
    api.app.log.flush().await;
    let end = now_ms().min(start + MAX_RECORDING_MS);
    Ok(Json(aggregate(&api, vec![(client, start, end)]).await?))
}

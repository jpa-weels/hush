mod support;

use std::net::IpAddr;
use std::sync::Arc;

use addns::db::now_ms;
use addns::db::querylog::QueryEvent;
use addns_core::engine::{Action, Engine, EngineInput, Reason};
use addns_core::lists::ParsedList;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use support::api::{api, Api};

fn ev(client: &str, domain: &str, ts_ms: i64, blocked: bool) -> QueryEvent {
    QueryEvent {
        ts_ms,
        client: client.parse::<IpAddr>().unwrap(),
        domain: domain.into(),
        qtype: 1,
        action: if blocked { Action::Block } else { Action::Allow },
        reason: if blocked { Reason::ManualBlock } else { Reason::None },
        upstream: None,
        elapsed_us: 100,
        cached: false,
    }
}

async fn push(a: &Api, evs: Vec<QueryEvent>) {
    for e in evs {
        a.api.app.log.send(e);
    }
    a.api.app.log.flush().await;
}

fn domains(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|d| d["domain"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn sites_window_correlates_same_client() {
    let mut a = api().await;
    a.login().await;
    let input = EngineInput { lists: vec![(1, ParsedList { block: vec!["doubleclick.net".into()], allow: vec![], ignored: 0 })], ..Default::default() };
    a.api.app.engine.store(Arc::new(Engine::build(input)));
    let t = now_ms() - 60_000;
    push(&a, vec![
        ev("192.168.0.10", "youtube.com", t, false),
        ev("192.168.0.20", "other.com", t + 1000, false),
        ev("192.168.0.10", "i.ytimg.com", t + 3000, false),
        ev("192.168.0.10", "doubleclick.net", t + 20_000, false),
        ev("192.168.0.10", "late.com", t + 40_000, false),
    ])
    .await;
    let (s, v, _) = a.call(Method::GET, "/api/sites/domains?site=youtube.com&range=24h", None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(domains(&v), vec!["doubleclick.net", "youtube.com", "i.ytimg.com"]);
    assert_eq!(v[0]["known_ad"], true);
    assert_eq!(v[0]["status"], "blocked_list");
    assert_eq!(v[1]["status"], "allowed");
    assert_eq!(v[1]["registrable"], "youtube.com");
}

#[tokio::test]
async fn sites_search_prefix() {
    let mut a = api().await;
    a.login().await;
    let t = now_ms() - 60_000;
    push(&a, vec![
        ev("192.168.0.10", "www.youtube.com", t, false),
        ev("192.168.0.10", "youtube.com.br", t + 1, false),
        ev("192.168.0.10", "myyoutube.net", t + 2, false),
    ])
    .await;
    a.call(Method::PUT, "/api/clients/192.168.0.10", Some(json!({"name": "Celular"}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/sites/search?q=YouTube&range=24h", None).await;
    let mut sites: Vec<String> = v.as_array().unwrap().iter().map(|s| s["site"].as_str().unwrap().to_string()).collect();
    sites.sort();
    assert_eq!(sites, vec!["youtube.com", "youtube.com.br"]);
    assert_eq!(v[0]["client_name"], "Celular");
}

#[tokio::test]
async fn summary_counts() {
    let mut a = api().await;
    a.login().await;
    let t = now_ms() - 1000;
    let evs = (0..10).map(|i| ev("192.168.0.10", "x.com", t, i < 3)).collect();
    push(&a, evs).await;
    let (_, v, _) = a.call(Method::GET, "/api/stats/summary", None).await;
    assert_eq!(v["total_today"], 10);
    assert_eq!(v["blocked_today"], 3);
    assert_eq!(v["blocked_pct"], 30.0);
    let (_, ts, _) = a.call(Method::GET, "/api/stats/timeseries?range=24h", None).await;
    let total: i64 = ts.as_array().unwrap().iter().map(|p| p["total"].as_i64().unwrap()).sum();
    assert_eq!(total, 10);
    let (_, top, _) = a.call(Method::GET, "/api/stats/top?kind=blocked&range=24h&limit=5", None).await;
    assert_eq!(top[0]["key"], "x.com");
    assert_eq!(top[0]["count"], 3);
    let (_, log, _) = a.call(Method::GET, "/api/log?only_blocked=true&limit=100", None).await;
    assert_eq!(log.as_array().unwrap().len(), 3);
    assert_eq!(log[0]["reason"]["kind"], "manual_block");
}

#[tokio::test]
async fn recording_collects_between_start_stop() {
    let mut a = api().await;
    a.login().await;
    let (s, v, _) = a.call(Method::POST, "/api/record/start", Some(json!({"client": "192.168.0.10"}))).await;
    assert_eq!(s, StatusCode::OK);
    let id = v["id"].as_u64().unwrap();
    let t = now_ms();
    push(&a, vec![ev("192.168.0.10", "a.com", t, false), ev("192.168.0.20", "b.com", t, false), ev("192.168.0.10", "a.com", t, false)]).await;
    let (s, v, _) = a.call(Method::POST, &format!("/api/record/{id}/stop"), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(domains(&v), vec!["a.com"]);
    assert_eq!(v[0]["count"], 2);
    assert_eq!(a.call(Method::POST, &format!("/api/record/{id}/stop"), None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn stats_require_login() {
    let a = api().await;
    assert_eq!(a.call(Method::GET, "/api/stats/summary", None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(a.call(Method::GET, "/api/log/live", None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn clearing_history_empties_log_and_dashboard() {
    let mut a = api().await;
    a.login().await;
    let t = now_ms() - 60_000;
    push(&a, vec![ev("192.168.0.10", "x.com", t, true), ev("192.168.0.10", "y.com", t, false)]).await;
    let (_, s, _) = a.call(Method::GET, "/api/stats/summary", None).await;
    assert_eq!(s["total_today"], 2);

    assert_eq!(a.call(Method::DELETE, "/api/history", None).await.0, StatusCode::NO_CONTENT);

    let (_, s, _) = a.call(Method::GET, "/api/stats/summary", None).await;
    assert_eq!(s["total_today"], 0);
    assert_eq!(s["blocked_today"], 0);
    let (_, log, _) = a.call(Method::GET, "/api/log?limit=100", None).await;
    assert!(log.as_array().unwrap().is_empty());
    let (_, top, _) = a.call(Method::GET, "/api/stats/top?kind=domains&range=24h&limit=5", None).await;
    assert!(top.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn clearing_history_requires_login() {
    let a = api().await;
    assert_eq!(a.call(Method::DELETE, "/api/history", None).await.0, StatusCode::UNAUTHORIZED);
}

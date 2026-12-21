mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::api::api;

#[tokio::test]
async fn add_rule_normalizes_and_applies() {
    let mut a = api().await;
    a.login().await;
    let (s, v, _) = a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "https://Ads.Foo.com/x"}))).await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(v["domain"], "ads.foo.com");
    let d = a.api.app.engine.load().decide("x.ads.foo.com");
    assert_eq!(d.reason, addns_core::engine::Reason::ManualBlock);
    let (_, list, _) = a.call(Method::GET, "/api/rules", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn invalid_and_duplicate_rule() {
    let mut a = api().await;
    a.login().await;
    let (s, v, _) = a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "não é domínio"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["error"], "Domínio inválido");
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "x.com"}))).await;
    let (s, v, _) = a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "X.com"}))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(v["error"], "Esse domínio já está na lista");
}

#[tokio::test]
async fn allow_replaces_block_and_delete() {
    let mut a = api().await;
    a.login().await;
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "x.com"}))).await;
    let (_, v, _) = a.call(Method::POST, "/api/rules", Some(json!({"kind": "allow", "domain": "x.com"}))).await;
    let (_, list, _) = a.call(Method::GET, "/api/rules", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["kind"], "allow");
    let id = v["id"].as_i64().unwrap();
    assert_eq!(a.call(Method::DELETE, &format!("/api/rules/{id}"), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(a.api.app.engine.load().decide("x.com").reason, addns_core::engine::Reason::None);
}

#[tokio::test]
async fn empty_upstreams_rejected_and_bad_addr() {
    let mut a = api().await;
    a.login().await;
    assert_eq!(a.call(Method::PUT, "/api/upstreams", Some(json!([]))).await.0, StatusCode::BAD_REQUEST);
    let bad = json!([{"name": "x", "kind": "dot", "addr": "sem-ip"}]);
    assert_eq!(a.call(Method::PUT, "/api/upstreams", Some(bad)).await.0, StatusCode::BAD_REQUEST);
    let ok = json!([{"name": "Quad9", "kind": "udp", "addr": "9.9.9.9:53"}]);
    assert_eq!(a.call(Method::PUT, "/api/upstreams", Some(ok)).await.0, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/upstreams", None).await;
    assert_eq!(v[0]["name"], "Quad9");
    let (_, p, _) = a.call(Method::GET, "/api/upstreams/presets", None).await;
    assert!(p.as_array().unwrap().len() >= 12);
}

#[tokio::test]
async fn lists_crud_and_unreachable_url() {
    let mut a = api().await;
    a.login().await;
    let (_, v, _) = a.call(Method::GET, "/api/lists", None).await;
    assert_eq!(v.as_array().unwrap().len(), 3);
    let (s, v, _) = a.call(Method::POST, "/api/lists", Some(json!({"name": "Minha", "url": "http://127.0.0.1:1/x.txt"}))).await;
    assert_eq!(s, StatusCode::CREATED);
    assert!(v["last_error"].is_string());
    let id = v["id"].as_i64().unwrap();
    assert_eq!(a.call(Method::PATCH, &format!("/api/lists/{id}"), Some(json!({"enabled": false}))).await.0, StatusCode::NO_CONTENT);
    assert_eq!(a.call(Method::DELETE, &format!("/api/lists/{id}"), None).await.0, StatusCode::NO_CONTENT);
    let (s, _, _) = a.call(Method::POST, "/api/lists", Some(json!({"name": "", "url": "ftp://x"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn settings_roundtrip_and_clients() {
    let mut a = api().await;
    a.login().await;
    let (_, mut v, _) = a.call(Method::GET, "/api/settings", None).await;
    assert_eq!(v["retention_days"], 30);
    v["retention_days"] = json!(7);
    v["auto"]["mode"] = json!("off");
    assert_eq!(a.call(Method::PUT, "/api/settings", Some(v)).await.0, StatusCode::NO_CONTENT);
    assert_eq!(a.api.app.settings.load().retention_days, 7);
    assert_eq!(a.api.app.engine.load().decide("ads.foo.com").reason, addns_core::engine::Reason::None);
    assert_eq!(a.call(Method::PUT, "/api/clients/192.168.0.5", Some(json!({"name": "Celular"}))).await.0, StatusCode::NO_CONTENT);
    let (_, c, _) = a.call(Method::GET, "/api/clients", None).await;
    assert_eq!(c[0]["name"], "Celular");
}

#[tokio::test]
async fn config_routes_require_login() {
    let a = api().await;
    for (m, u) in [(Method::GET, "/api/lists"), (Method::GET, "/api/rules"), (Method::GET, "/api/settings"), (Method::GET, "/api/auto")] {
        assert_eq!(a.call(m, u, None).await.0, StatusCode::UNAUTHORIZED, "{u}");
    }
}

#[tokio::test]
async fn pause_and_resume() {
    let mut a = api().await;
    a.login().await;
    let (_, v, _) = a.call(Method::GET, "/api/pause", None).await;
    assert_eq!(v["paused"], false);
    assert_eq!(a.call(Method::POST, "/api/pause", Some(json!({"minutes": 5}))).await.0, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/pause", None).await;
    assert_eq!(v["paused"], true);
    let until = v["until"].as_i64().unwrap();
    let left = until - addns::db::now_ms();
    assert!(left > 290_000 && left <= 300_000, "{left}");
    assert_eq!(a.call(Method::POST, "/api/pause", Some(json!({}))).await.0, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/pause", None).await;
    assert_eq!((v["paused"].clone(), v["until"].clone()), (json!(true), json!(null)));
    assert_eq!(a.call(Method::DELETE, "/api/pause", None).await.0, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/pause", None).await;
    assert_eq!(v["paused"], false);
    a.cookie = None;
    assert_eq!(a.call(Method::POST, "/api/pause", Some(json!({}))).await.0, StatusCode::UNAUTHORIZED);
}

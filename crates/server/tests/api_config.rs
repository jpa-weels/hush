mod support;

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use support::api::{api, Api};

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
    assert_eq!(v.as_array().unwrap().len(), 9);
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
async fn lists_count_what_they_put_in_use_in_the_order_turned_on() {
    let mut a = api().await;
    a.login().await;
    let (_, v, _) = a.call(Method::GET, "/api/lists", None).await;
    let rows = v.as_array().unwrap();
    let id = |i: usize| rows[i]["id"].as_i64().unwrap();
    assert_eq!(rows[0]["name"], "HaGeZi Pro");
    assert_eq!(rows.iter().filter(|r| r["enabled"] == true).count(), 1, "instalação nova: só o HaGeZi Pro ligado");
    let (pro, other, off) = (id(0), id(1), id(2));
    let write = |id: i64, text: &str| {
        let path = addns::updater::list_path(&a.api.app, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(pro, "||a.com^\n||shared.com^\n||a2.com^\n");
    write(other, "||b.com^\n||shared.com^\n");
    write(off, "||shared.com^\n||new.com^\n");
    assert_eq!(a.call(Method::PATCH, &format!("/api/lists/{other}"), Some(json!({"enabled": true}))).await.0, StatusCode::NO_CONTENT);
    let in_use = |v: &serde_json::Value, id: i64| v.as_array().unwrap().iter().find(|r| r["id"] == id).unwrap()["in_use"].clone();
    let (_, v, _) = a.call(Method::GET, "/api/lists", None).await;
    assert_eq!(in_use(&v, pro), 3, "ligada primeiro: tudo o que tem");
    assert_eq!(in_use(&v, other), 1, "ligada depois: só o que trouxe de novo");
    assert_eq!(in_use(&v, off), 1, "desligada: o que ela acrescentaria");
    let missing = id(3);
    assert!(in_use(&v, missing).is_null(), "lista sem arquivo baixado não tem número");
    let (_, s, _) = a.call(Method::GET, "/api/stats/summary", None).await;
    assert_eq!(s["rules_active"], 4, "a soma do que está em uso é o total da Dashboard");

    // turning the Pro off and on again puts it after the other one
    a.call(Method::PATCH, &format!("/api/lists/{pro}"), Some(json!({"enabled": false}))).await;
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    a.call(Method::PATCH, &format!("/api/lists/{pro}"), Some(json!({"enabled": true}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/lists", None).await;
    assert_eq!((in_use(&v, other), in_use(&v, pro)), (json!(2), json!(2)));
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

// --- Aparelhos: delete a device and clear the inactive ones ---

const HOUR: i64 = 3_600_000;

async fn seen(a: &Api, ip: &str, ms_ago: i64) {
    let ip = ip.to_string();
    let ts = addns::db::now_ms() - ms_ago;
    let hour = ts - ts.rem_euclid(HOUR);
    a.api.app.db.call(move |c| c.execute("INSERT OR REPLACE INTO hourly (hour_ts, client, total, blocked, auto_blocked) VALUES (?1, ?2, 1, 0, 0)", rusqlite::params![hour, ip]).map(|_| ())).await.unwrap();
}

async fn client_ips(a: &Api) -> Vec<String> {
    let (s, v, _) = a.call(Method::GET, "/api/clients", None).await;
    assert_eq!(s, StatusCode::OK);
    v.as_array().unwrap().iter().map(|c| c["ip"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn clients_show_when_last_seen() {
    let mut a = api().await;
    a.login().await;
    seen(&a, "192.168.0.5", 0).await;
    let (_, v, _) = a.call(Method::GET, "/api/clients", None).await;
    let last = v[0]["last_seen_ms"].as_i64().expect("last_seen_ms");
    assert!(addns::db::now_ms() - last < 2 * HOUR, "{v}");
    a.call(Method::PUT, "/api/clients/192.168.0.9", Some(json!({"name": "TV"}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/clients", None).await;
    let tv = v.as_array().unwrap().iter().find(|c| c["ip"] == "192.168.0.9").unwrap();
    assert_eq!(tv["last_seen_ms"], Value::Null, "nunca usou o DNS");
}

#[tokio::test]
async fn delete_client_hides_it_and_its_name() {
    let mut a = api().await;
    a.login().await;
    seen(&a, "192.168.0.5", 0).await;
    seen(&a, "192.168.0.6", 3 * 24 * HOUR).await;
    a.call(Method::PUT, "/api/clients/192.168.0.6", Some(json!({"name": "Celular velho"}))).await;
    assert_eq!(client_ips(&a).await, vec!["192.168.0.5", "192.168.0.6"]);
    assert_eq!(a.call(Method::DELETE, "/api/clients/192.168.0.6", None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(client_ips(&a).await, vec!["192.168.0.5"]);
    assert!(a.api.app.db.clients_all().await.unwrap().iter().all(|c| c.ip != "192.168.0.6"), "nome apagado");
    assert_eq!(a.call(Method::DELETE, "/api/clients/xyz", None).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn deleted_client_comes_back_when_it_uses_dns_again() {
    let mut a = api().await;
    a.login().await;
    seen(&a, "192.168.0.6", 3 * 24 * HOUR).await;
    a.call(Method::DELETE, "/api/clients/192.168.0.6", None).await;
    assert!(client_ips(&a).await.is_empty());
    seen(&a, "192.168.0.6", -2 * HOUR).await; // a later hour than the delete
    assert_eq!(client_ips(&a).await, vec!["192.168.0.6"]);
}

#[tokio::test]
async fn naming_a_deleted_client_shows_it_again() {
    let mut a = api().await;
    a.login().await;
    seen(&a, "192.168.0.6", 3 * 24 * HOUR).await;
    a.call(Method::DELETE, "/api/clients/192.168.0.6", None).await;
    a.call(Method::PUT, "/api/clients/192.168.0.6", Some(json!({"name": "Notebook"}))).await;
    assert_eq!(client_ips(&a).await, vec!["192.168.0.6"]);
}

#[tokio::test]
async fn prune_keeps_only_devices_active_in_the_last_day() {
    let mut a = api().await;
    a.login().await;
    seen(&a, "192.168.0.5", HOUR).await;
    seen(&a, "192.168.0.6", 3 * 24 * HOUR).await;
    a.call(Method::PUT, "/api/clients/192.168.0.7", Some(json!({"name": "IP antigo do celular"}))).await;
    a.call(Method::PUT, "/api/clients/192.168.0.5", Some(json!({"name": "PC"}))).await;
    let (s, v, _) = a.call(Method::POST, "/api/clients/prune", None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["removed"], 2);
    assert_eq!(client_ips(&a).await, vec!["192.168.0.5"]);
    let (_, v, _) = a.call(Method::GET, "/api/clients", None).await;
    assert_eq!(v[0]["name"], "PC", "o ativo mantém o nome");
}

#[tokio::test]
async fn client_delete_and_prune_require_login() {
    let a = api().await;
    assert_eq!(a.call(Method::DELETE, "/api/clients/192.168.0.6", None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(a.call(Method::POST, "/api/clients/prune", None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn upstreams_use_the_fastest_unless_set_to_keep_the_order() {
    use std::sync::Arc;
    use std::time::Duration;
    let answers: support::Responder = Arc::new(|_q| vec![support::a("example.com.", [1, 2, 3, 4], 300)]);
    let (slow, _) = support::spawn_slow_dns(answers.clone(), Duration::from_millis(120)).await;
    let (fast, _) = support::spawn_fake_dns(answers).await;
    let mut a = api().await;
    a.login().await;
    let (_, v, _) = a.call(Method::GET, "/api/upstreams/status", None).await;
    assert_eq!(v["fastest"], true, "padrão: usar o mais rápido");

    let ups = json!([{"name": "lento", "kind": "udp", "addr": slow.to_string()}, {"name": "rápido", "kind": "udp", "addr": fast.to_string()}]);
    assert_eq!(a.call(Method::PUT, "/api/upstreams", Some(ups)).await.0, StatusCode::NO_CONTENT);
    let in_use = |v: &Value| v["upstreams"].as_array().unwrap().iter().find(|u| u["in_use"] == true).map(|u| u["name"].clone());
    // saving measures both right away
    let mut v = Value::Null;
    for _ in 0..40 {
        v = a.call(Method::GET, "/api/upstreams/status", None).await.1;
        if v["upstreams"].as_array().unwrap().iter().all(|u| u["ms"].is_number()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(in_use(&v), Some(json!("rápido")), "{v}");

    assert_eq!(a.call(Method::PUT, "/api/upstreams/mode", Some(json!({"fastest": false}))).await.0, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/upstreams/status", None).await;
    assert_eq!(v["fastest"], false);
    assert_eq!(in_use(&v), Some(json!("lento")), "na ordem da lista");
    assert_eq!(a.api.app.db.setting_get::<bool>("upstream_fastest").await.unwrap(), Some(false), "fica guardado");
}

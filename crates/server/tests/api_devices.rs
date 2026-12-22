mod support;

use std::net::IpAddr;

use addns::devices;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use support::api::{api, Api};

const A: &str = "aa:bb:cc:00:00:01";
const B: &str = "aa:bb:cc:00:00:02";

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

async fn see(a: &Api, snap: &[(&str, &str)]) {
    let snap: Vec<(IpAddr, String)> = snap.iter().map(|(i, m)| (ip(i), m.to_string())).collect();
    devices::sync_with(&a.api.app, snap).await.unwrap();
}

async fn name_of(a: &Api, key: &str) -> Value {
    let (_, v, _) = a.call(Method::GET, "/api/clients", None).await;
    v.as_array().unwrap().iter().find(|c| c["ip"] == key).map(|c| c["name"].clone()).unwrap_or(Value::Null)
}

async fn group_devices(a: &Api) -> Value {
    a.call(Method::GET, "/api/groups", None).await.1[0]["devices"].clone()
}

async fn name(a: &mut Api, ip: &str, name: &str) {
    let (s, _, _) = a.call(Method::PUT, &format!("/api/clients/{ip}"), Some(json!({ "name": name }))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn name_profile_and_schedule_follow_the_mac_when_the_ip_changes() {
    let mut a = api().await;
    a.login().await;
    name(&mut a, "192.168.0.10", "Tablet").await;
    a.call(Method::PUT, "/api/groups", Some(json!({"groups": [{"name": "Crianças", "devices": ["192.168.0.10"]}]}))).await;
    let sched = json!({"target": "games", "schedules": [{"days": [1,2,3,4,5,6,7], "from": "00:00", "to": "24:00", "action": "block", "devices": ["192.168.0.10"]}]});
    assert_eq!(a.call(Method::PUT, "/api/categories/schedules", Some(sched)).await.0, StatusCode::NO_CONTENT);

    see(&a, &[("192.168.0.10", A)]).await;
    see(&a, &[("192.168.0.20", A)]).await;

    assert_eq!(name_of(&a, "192.168.0.20").await, "Tablet");
    assert_eq!(name_of(&a, "192.168.0.10").await, Value::Null);
    assert_eq!(group_devices(&a).await, json!(["192.168.0.20"]));
    let (_, cats, _) = a.call(Method::GET, "/api/categories", None).await;
    let games = cats.as_array().unwrap().iter().find(|c| c["id"] == "games").unwrap().clone();
    assert_eq!(games["schedules"][0]["devices"], json!(["192.168.0.20"]));
    let e = a.api.app.engine.load();
    assert!(e.blocked_by_rules_for("roblox.com", Some("192.168.0.20")), "a regra vale no IP novo");
    assert!(!e.blocked_by_rules_for("roblox.com", Some("192.168.0.10")), "e não fica no IP antigo");

    let (_, list, _) = a.call(Method::GET, "/api/clients", None).await;
    let row = list.as_array().unwrap().iter().find(|c| c["ip"] == "192.168.0.20").unwrap().clone();
    assert_eq!(row["mac"], A);
}

#[tokio::test]
async fn a_new_device_on_an_old_ip_does_not_inherit_the_name_and_the_old_one_gets_it_back() {
    let mut a = api().await;
    a.login().await;
    name(&mut a, "192.168.0.10", "Tablet").await;
    a.call(Method::PUT, "/api/groups", Some(json!({"groups": [{"name": "Crianças", "devices": ["192.168.0.10"]}]}))).await;
    see(&a, &[("192.168.0.10", A)]).await;

    // A saiu da rede e o roteador deu o mesmo IP para B.
    see(&a, &[("192.168.0.10", B)]).await;
    assert_eq!(name_of(&a, "192.168.0.10").await, Value::Null);
    let parked = format!("mac:{A}");
    assert_eq!(group_devices(&a).await, json!([parked.clone()]));
    assert!(!a.api.app.engine.load().blocked_by_rules_for("x.com", Some("192.168.0.10")));

    // O painel manda o perfil de volta como recebeu: tem de aceitar o aparelho fora da rede.
    let g = a.call(Method::GET, "/api/groups", None).await.1;
    assert_eq!(a.call(Method::PUT, "/api/groups", Some(json!({"groups": g}))).await.0, StatusCode::OK);
    assert_eq!(name_of(&a, &parked).await, "Tablet", "o nome fica guardado pelo MAC");

    // A voltou com outro IP.
    see(&a, &[("192.168.0.10", B), ("192.168.0.30", A)]).await;
    assert_eq!(name_of(&a, "192.168.0.30").await, "Tablet");
    assert_eq!(group_devices(&a).await, json!(["192.168.0.30"]));
}

#[tokio::test]
async fn two_devices_that_swap_ips_swap_names() {
    let mut a = api().await;
    a.login().await;
    name(&mut a, "192.168.0.10", "Celular").await;
    name(&mut a, "192.168.0.20", "Notebook").await;
    see(&a, &[("192.168.0.10", A), ("192.168.0.20", B)]).await;
    see(&a, &[("192.168.0.20", A), ("192.168.0.10", B)]).await;
    assert_eq!(name_of(&a, "192.168.0.20").await, "Celular");
    assert_eq!(name_of(&a, "192.168.0.10").await, "Notebook");
}

#[tokio::test]
async fn a_found_device_name_fills_an_empty_name_but_never_replaces_yours() {
    let mut a = api().await;
    a.login().await;
    name(&mut a, "192.168.0.20", "Meu notebook").await;
    see(&a, &[("192.168.0.10", A), ("192.168.0.20", B)]).await;
    devices::found_name(&a.api.app, A, Some("iPhone-de-Ana".into())).await.unwrap();
    devices::found_name(&a.api.app, B, Some("DESKTOP-123".into())).await.unwrap();
    assert_eq!(name_of(&a, "192.168.0.10").await, "iPhone-de-Ana");
    assert_eq!(name_of(&a, "192.168.0.20").await, "Meu notebook");
}

#[tokio::test]
async fn a_device_seen_for_the_first_time_keeps_the_name_already_on_its_ip() {
    let mut a = api().await;
    a.login().await;
    name(&mut a, "192.168.0.10", "TV da sala").await;
    see(&a, &[("192.168.0.10", A)]).await;
    assert_eq!(name_of(&a, "192.168.0.10").await, "TV da sala");
}

mod support;

use addns_core::engine::Reason;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use support::api::{api, Api};

async fn logged() -> Api {
    let mut a = api().await;
    a.login().await;
    a
}

fn service<'a>(v: &'a Value, id: &str) -> &'a Value {
    v.as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["services"].as_array().unwrap())
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("serviço {id} não está no catálogo"))
}

fn card<'a>(v: &'a Value, id: &str) -> &'a Value {
    v.as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("cartão {id}"))
}

#[tokio::test]
async fn catalog_lists_the_cards_and_starts_all_off() {
    let a = logged().await;
    let (s, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(s, StatusCode::OK);
    let ids: Vec<_> = v.as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids, ["social", "messages", "video", "shopping", "bets", "games", "adult"]);
    let tiktok = service(&v, "tiktok");
    assert_eq!(tiktok["name"], "TikTok");
    assert!(tiktok["domains"].as_array().unwrap().contains(&json!("tiktok.com")));
    assert!(v.as_array().unwrap().iter().flat_map(|c| c["services"].as_array().unwrap()).all(|s| s["enabled"] == false));
}

#[tokio::test]
async fn turning_one_service_on_blocks_its_domains_at_once() {
    let a = logged().await;
    let (s, _, _) = a.call(Method::PUT, "/api/categories", Some(json!({"services": ["tiktok"], "enabled": true}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let engine = a.api.app.engine.load();
    assert_eq!(engine.decide("v16m.tiktokcdn.com").reason, Reason::Category { service: "TikTok".into() });
    assert_eq!(engine.decide("youtube.com").reason, Reason::None, "só o TikTok");

    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "tiktok")["enabled"], true);
    assert_eq!(service(&v, "instagram")["enabled"], false);
}

#[tokio::test]
async fn the_card_switch_turns_every_service_on_and_one_can_be_turned_back_off() {
    let a = logged().await;
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    let all: Vec<Value> = card(&v, "social")["services"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
    a.call(Method::PUT, "/api/categories", Some(json!({"services": all, "enabled": true}))).await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["linkedin"], "enabled": false}))).await;

    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "facebook")["enabled"], true);
    assert_eq!(service(&v, "linkedin")["enabled"], false);
    let engine = a.api.app.engine.load();
    assert!(matches!(engine.decide("www.instagram.com").reason, Reason::Category { .. }));
    assert_eq!(engine.decide("www.linkedin.com").reason, Reason::None);
}

#[tokio::test]
async fn a_release_rule_still_wins_over_a_card() {
    let a = logged().await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["youtube"], "enabled": true}))).await;
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "allow", "domain": "youtube.com"}))).await;
    assert_eq!(a.api.app.engine.load().decide("www.youtube.com").reason, Reason::ManualAllow);
}

#[tokio::test]
async fn unknown_service_is_refused() {
    let a = logged().await;
    let (s, _, _) = a.call(Method::PUT, "/api/categories", Some(json!({"services": ["orkut"], "enabled": true}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn adult_list_service_is_a_real_list_shown_in_listas() {
    let a = logged().await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["nsfw-list"], "enabled": true}))).await;
    let lists = a.api.app.db.lists_all().await.unwrap();
    let nsfw = lists.iter().find(|l| l.url.ends_with("/adblock/nsfw.txt")).expect("lista criada");
    assert!(nsfw.enabled);
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "nsfw-list")["enabled"], true);

    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["nsfw-list"], "enabled": false}))).await;
    let lists = a.api.app.db.lists_all().await.unwrap();
    assert_eq!(lists.iter().filter(|l| l.url.ends_with("/adblock/nsfw.txt")).count(), 1, "não duplica");
    assert!(!lists.iter().find(|l| l.url.ends_with("/adblock/nsfw.txt")).unwrap().enabled);
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "nsfw-list")["enabled"], false);
}

#[tokio::test]
async fn needs_login() {
    let a = api().await;
    let (s, _, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

mod support;

use addns_core::engine::Reason;
use axum::http::{Method, StatusCode};
use serde_json::json;
use support::api::{api, Api};

async fn logged() -> Api {
    let mut a = api().await;
    a.login().await;
    a
}

#[tokio::test]
async fn backup_carries_the_setup_but_never_the_openai_key_or_the_password() {
    let a = logged().await;
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "ads.example.com"}))).await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["tiktok"], "enabled": true}))).await;
    a.call(Method::PUT, "/api/clients/192.168.0.20", Some(json!({"name": "Celular da Ana"}))).await;
    a.call(Method::PUT, "/api/ai", Some(json!({"enabled": true, "model": "gpt-5-nano", "api_key": "sk-secreta-123"}))).await;

    let (s, v, _) = a.call(Method::GET, "/api/backup", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["app"], "hush");
    assert!(v["rules"].as_array().unwrap().iter().any(|r| r["domain"] == "ads.example.com" && r["kind"] == "block"));
    assert_eq!(v["categories"], json!(["tiktok"]));
    assert!(v["clients"].as_array().unwrap().iter().any(|c| c["ip"] == "192.168.0.20" && c["name"] == "Celular da Ana"));
    assert_eq!(v["ai"], json!({"enabled": true, "model": "gpt-5-nano"}));
    let text = v.to_string();
    assert!(!text.contains("sk-secreta"), "a chave nunca sai");
    assert!(!text.contains("pw_hash") && !text.contains("argon"), "nem a senha");
}

#[tokio::test]
async fn restoring_a_backup_on_a_fresh_install_brings_everything_back_and_keeps_the_key() {
    let a = logged().await;
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "ads.example.com"}))).await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["tiktok"], "enabled": true}))).await;
    a.call(Method::PUT, "/api/clients/192.168.0.20", Some(json!({"name": "Celular da Ana"}))).await;
    let (_, backup, _) = a.call(Method::GET, "/api/backup", None).await;

    let b = logged().await;
    b.call(Method::POST, "/api/rules", Some(json!({"kind": "allow", "domain": "old.example.com"}))).await;
    b.call(Method::PUT, "/api/ai", Some(json!({"enabled": false, "model": "gpt-5-mini", "api_key": "sk-da-casa"}))).await;
    let (s, _, _) = b.call(Method::POST, "/api/backup", Some(backup)).await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    let engine = b.api.app.engine.load();
    assert_eq!(engine.decide("ads.example.com").reason, Reason::ManualBlock);
    assert_eq!(engine.decide("www.tiktok.com").reason, Reason::Category { service: "TikTok".into() });
    assert_eq!(engine.decide("old.example.com").reason, Reason::None, "as regras antigas são trocadas");
    let (_, clients, _) = b.call(Method::GET, "/api/clients", None).await;
    assert!(clients.as_array().unwrap().iter().any(|c| c["ip"] == "192.168.0.20" && c["name"] == "Celular da Ana"));
    assert_eq!(b.api.app.ai.settings().api_key, "sk-da-casa", "a chave da casa continua");
}

#[tokio::test]
async fn a_file_that_is_not_a_hush_backup_changes_nothing() {
    let a = logged().await;
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "ads.example.com"}))).await;
    let (s, v, _) = a.call(Method::POST, "/api/backup", Some(json!({"foo": 1}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["error"], "Esse arquivo não é uma configuração do Hush");

    let (_, mut backup, _) = a.call(Method::GET, "/api/backup", None).await;
    backup["upstreams"] = json!([]);
    let (s, _, _) = a.call(Method::POST, "/api/backup", Some(backup)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(a.api.app.engine.load().decide("ads.example.com").reason, Reason::ManualBlock, "nada mudou");
}

mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::api::api;

#[tokio::test]
async fn setup_requires_code() {
    let a = api().await;
    let (_, v, _) = a.call(Method::GET, "/api/auth/status", None).await;
    assert_eq!(v["setup_needed"], true);
    let bad = json!({"code": "000000x", "username": "admin", "password": "senha-forte"});
    assert_eq!(a.call(Method::POST, "/api/auth/setup", Some(bad)).await.0, StatusCode::FORBIDDEN);
    let short = json!({"code": a.api.setup_code().unwrap(), "username": "admin", "password": "123"});
    assert_eq!(a.call(Method::POST, "/api/auth/setup", Some(short)).await.0, StatusCode::BAD_REQUEST);
    let ok = json!({"code": a.api.setup_code().unwrap(), "username": "admin", "password": "senha-forte"});
    assert_eq!(a.call(Method::POST, "/api/auth/setup", Some(ok.clone())).await.0, StatusCode::NO_CONTENT);
    assert_eq!(a.call(Method::POST, "/api/auth/setup", Some(ok)).await.0, StatusCode::CONFLICT);
    let (_, v, _) = a.call(Method::GET, "/api/auth/status", None).await;
    assert_eq!(v["setup_needed"], false);
}

#[tokio::test]
async fn login_sets_cookie_and_protects_api() {
    let mut a = api().await;
    let (s, v, _) = a.call(Method::GET, "/api/auth/me", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert!(v["error"].is_string());
    a.login().await;
    let (s, v, _) = a.call(Method::GET, "/api/auth/me", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["username"], "admin");
    assert_eq!(a.call(Method::POST, "/api/auth/logout", None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(a.call(Method::GET, "/api/auth/me", None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn wrong_password_401() {
    let mut a = api().await;
    a.login().await;
    a.cookie = None;
    let (s, _, _) = a.call(Method::POST, "/api/auth/login", Some(json!({"username": "admin", "password": "errada"}))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn spa_fallback() {
    let a = api().await;
    let (s, v, _) = a.call(Method::GET, "/listas", None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(v.as_str().unwrap().contains("<html"));
    assert_eq!(a.call(Method::GET, "/api/nao-existe", None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn lockout_after_five_failures() {
    let mut a = api().await;
    a.login().await;
    a.cookie = None;
    for _ in 0..5 {
        let (s, _, _) = a.call(Method::POST, "/api/auth/login", Some(json!({"username": "admin", "password": "errada"}))).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
    let (s, _, _) = a.call(Method::POST, "/api/auth/login", Some(json!({"username": "admin", "password": "senha-forte"}))).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

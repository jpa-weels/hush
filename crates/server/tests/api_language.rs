mod support;

use axum::http::{Method, StatusCode};
use serde_json::json;
use support::api::{api, api_unset};

#[tokio::test]
async fn a_new_install_has_no_language_and_answers_in_english() {
    let a = api_unset().await;
    let (_, v, _) = a.call(Method::GET, "/api/auth/status", None).await;
    assert_eq!(v["language"], serde_json::Value::Null);
    let bad = json!({"code": "000000x", "username": "admin", "password": "senha-forte"});
    let (s, v, _) = a.call(Method::POST, "/api/auth/setup", Some(bad)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(v["error"], "Wrong code. Look for the code in the server log");
}

#[tokio::test]
async fn the_first_access_screen_can_choose_the_language() {
    let a = api_unset().await;
    let (s, _, _) = a.call(Method::PUT, "/api/language", Some(json!({"language": "es"}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/auth/status", None).await;
    assert_eq!(v["language"], "es");
}

#[tokio::test]
async fn after_the_first_access_the_language_needs_login() {
    let mut a = api().await;
    a.login().await;
    let cookie = a.cookie.take();
    let (s, _, _) = a.call(Method::PUT, "/api/language", Some(json!({"language": "en"}))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (_, v, _) = a.call(Method::GET, "/api/auth/status", None).await;
    assert_eq!(v["language"], "pt");
    a.cookie = cookie;
    let (s, _, _) = a.call(Method::PUT, "/api/language", Some(json!({"language": "en"}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/auth/status", None).await;
    assert_eq!(v["language"], "en");
}

#[tokio::test]
async fn an_unknown_language_is_refused() {
    let mut a = api().await;
    a.login().await;
    let (s, _, _) = a.call(Method::PUT, "/api/language", Some(json!({"language": "fr"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn errors_follow_the_language() {
    let mut a = api().await;
    a.login().await;
    let wrong = json!({"current": "errada-123", "new": "outra-senha-1"});
    let (_, v, _) = a.call(Method::POST, "/api/auth/password", Some(wrong.clone())).await;
    assert_eq!(v["error"], "A senha atual está errada");
    a.call(Method::PUT, "/api/language", Some(json!({"language": "en"}))).await;
    let (_, v, _) = a.call(Method::POST, "/api/auth/password", Some(wrong.clone())).await;
    assert_eq!(v["error"], "The current password is wrong");
    a.call(Method::PUT, "/api/language", Some(json!({"language": "es"}))).await;
    let (_, v, _) = a.call(Method::POST, "/api/auth/password", Some(wrong)).await;
    assert_eq!(v["error"], "La contraseña actual es incorrecta");
}

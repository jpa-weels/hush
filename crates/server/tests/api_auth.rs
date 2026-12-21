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

#[tokio::test]
async fn parallel_failures_cannot_bypass_lockout() {
    use axum::body::Body;
    use axum::http::{header, Request};
    use tower::ServiceExt;
    let mut a = api().await;
    a.login().await;
    let mut tasks = Vec::new();
    for _ in 0..12 {
        let app = a.app.clone();
        tasks.push(tokio::spawn(async move {
            let body = json!({"username": "admin", "password": "errada"}).to_string();
            let req = Request::builder().method(Method::POST).uri("/api/auth/login").header(header::CONTENT_TYPE, "application/json").body(Body::from(body)).unwrap();
            app.oneshot(req).await.unwrap().status()
        }));
    }
    let mut unauthorized = 0;
    for t in tasks {
        if t.await.unwrap() == StatusCode::UNAUTHORIZED {
            unauthorized += 1;
        }
    }
    assert!(unauthorized <= 5, "{unauthorized} tentativas passaram do limite");
}

#[tokio::test]
async fn setup_code_locks_after_ten_wrong_tries() {
    let a = api().await;
    let code = a.api.setup_code().unwrap();
    assert_eq!(code.len(), 8);
    for _ in 0..10 {
        let bad = json!({"code": "00000000x", "username": "admin", "password": "senha-forte"});
        assert_eq!(a.call(Method::POST, "/api/auth/setup", Some(bad)).await.0, StatusCode::FORBIDDEN);
    }
    let ok = json!({"code": code, "username": "admin", "password": "senha-forte"});
    assert_eq!(a.call(Method::POST, "/api/auth/setup", Some(ok)).await.0, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn change_password() {
    let mut a = api().await;
    a.login().await;
    let mine = a.cookie.clone();
    // a second session (another browser) that must be logged out
    a.cookie = None;
    let (_, _, c) = a.call(Method::POST, "/api/auth/login", Some(json!({"username": "admin", "password": "senha-forte"}))).await;
    let other = Some(c.unwrap().split(';').next().unwrap().to_string());
    a.cookie = mine.clone();

    let wrong = json!({"current": "errada", "new": "nova-senha-123"});
    let (s, v, _) = a.call(Method::POST, "/api/auth/password", Some(wrong)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(v["error"], "A senha atual está errada");
    let short = json!({"current": "senha-forte", "new": "123"});
    assert_eq!(a.call(Method::POST, "/api/auth/password", Some(short)).await.0, StatusCode::BAD_REQUEST);
    let ok = json!({"current": "senha-forte", "new": "nova-senha-123"});
    assert_eq!(a.call(Method::POST, "/api/auth/password", Some(ok)).await.0, StatusCode::NO_CONTENT);

    // this session stays, the other one is gone
    assert_eq!(a.call(Method::GET, "/api/auth/me", None).await.0, StatusCode::OK);
    a.cookie = other;
    assert_eq!(a.call(Method::GET, "/api/auth/me", None).await.0, StatusCode::UNAUTHORIZED);

    a.cookie = None;
    let old = json!({"username": "admin", "password": "senha-forte"});
    assert_eq!(a.call(Method::POST, "/api/auth/login", Some(old)).await.0, StatusCode::UNAUTHORIZED);
    let new = json!({"username": "admin", "password": "nova-senha-123"});
    assert_eq!(a.call(Method::POST, "/api/auth/login", Some(new)).await.0, StatusCode::NO_CONTENT);
    assert_eq!(a.call(Method::POST, "/api/auth/password", Some(json!({"current": "x", "new": "yyyyyyyy"}))).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn reset_access_lets_the_owner_create_a_new_login() {
    let mut a = api().await;
    a.login().await;
    assert!(a.api.setup_code().is_none());

    let code = a.api.reset_access().await.unwrap();
    assert_eq!(code.len(), 8);
    assert_eq!(a.api.setup_code().as_deref(), Some(code.as_str()));
    // The old session no longer opens the panel.
    assert_eq!(a.call(Method::GET, "/api/auth/me", None).await.0, StatusCode::UNAUTHORIZED);
    let (_, v, _) = a.call(Method::GET, "/api/auth/status", None).await;
    assert_eq!(v["setup_needed"], true);

    a.cookie = None;
    let new = json!({"code": code, "username": "admin", "password": "outra-senha"});
    assert_eq!(a.call(Method::POST, "/api/auth/setup", Some(new)).await.0, StatusCode::NO_CONTENT);
    let login = json!({"username": "admin", "password": "outra-senha"});
    assert_eq!(a.call(Method::POST, "/api/auth/login", Some(login)).await.0, StatusCode::NO_CONTENT);
}

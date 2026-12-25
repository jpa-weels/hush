#![allow(dead_code)]
//! Helpers for API tests.

use std::sync::Arc;

use addns::api::{router, ApiState};
use addns::db::querylog::LogWriter;
use addns::db::Db;
use addns::state::{AppState, RuntimeSettings};
use addns::upstream::{Answer, ForwardError, Forwarder};
use async_trait::async_trait;
use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use hickory_proto::rr::{Name, RecordType};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

pub struct NoFwd;
#[async_trait]
impl Forwarder for NoFwd {
    async fn resolve(&self, _: &Name, _: RecordType) -> Result<Answer, ForwardError> {
        Err(ForwardError::AllFailed)
    }
}

pub struct Api {
    pub _dir: tempfile::TempDir,
    pub api: Arc<ApiState>,
    pub app: Router,
    pub cookie: Option<String>,
}

/// A test install in Portuguese, like the installs that already exist.
pub async fn api() -> Api {
    build(true).await
}

/// A brand new install, with no language chosen yet.
pub async fn api_unset() -> Api {
    build(false).await
}

async fn build(portuguese: bool) -> Api {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("t.db")).await.unwrap();
    if portuguese {
        db.setting_set("language", &"pt").await.unwrap();
    }
    let log = LogWriter::spawn(db.clone(), 1000);
    let st = Arc::new(AppState::new(db, Box::new(NoFwd), RuntimeSettings::default(), log, dir.path().to_path_buf()));
    let api = ApiState::new(st).await.unwrap();
    let app = router(api.clone());
    Api { _dir: dir, api, app, cookie: None }
}

impl Api {
    pub async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value, Option<String>) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(c) = &self.cookie {
            req = req.header(header::COOKIE, c);
        }
        let req = match body {
            Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(Body::from(b.to_string())).unwrap(),
            None => req.body(Body::empty()).unwrap(),
        };
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let set_cookie = resp.headers().get(header::SET_COOKIE).map(|v| v.to_str().unwrap().to_string());
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let v = serde_json::from_slice(&bytes).unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()));
        (status, v, set_cookie)
    }

    /// Creates the admin and logs in, keeping the session cookie.
    pub async fn login(&mut self) {
        let code = self.api.setup_code().unwrap();
        let body = serde_json::json!({"code": code, "username": "admin", "password": "senha-forte"});
        let (s, _, _) = self.call(Method::POST, "/api/auth/setup", Some(body)).await;
        assert_eq!(s, StatusCode::NO_CONTENT);
        let (s, _, c) = self.call(Method::POST, "/api/auth/login", Some(serde_json::json!({"username": "admin", "password": "senha-forte"}))).await;
        assert_eq!(s, StatusCode::NO_CONTENT);
        self.cookie = Some(c.unwrap().split(';').next().unwrap().to_string());
    }
}

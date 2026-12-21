mod support;

use std::sync::{Arc, Mutex};

use addns::db::querylog::LogWriter;
use addns::db::repo::RuleKind;
use addns::db::Db;
use addns::state::{AppState, RuntimeSettings};
use addns::updater::{rebuild_engine, update_list};
use addns::upstream::{Answer, ForwardError, Forwarder};
use addns_core::engine::{Action, Reason};
use async_trait::async_trait;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use hickory_proto::rr::{Name, RecordType};

struct NoFwd;
#[async_trait]
impl Forwarder for NoFwd {
    async fn resolve(&self, _: &Name, _: RecordType) -> Result<Answer, ForwardError> {
        Err(ForwardError::AllFailed)
    }
}

type Served = Arc<Mutex<(u16, String)>>;

async fn serve(served: Served) -> String {
    async fn h(State(s): State<Served>) -> (StatusCode, String) {
        let (code, body) = s.lock().unwrap().clone();
        (StatusCode::from_u16(code).unwrap(), body)
    }
    let app = axum::Router::new().route("/list.txt", get(h)).with_state(served);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}/list.txt")
}

async fn state() -> (tempfile::TempDir, Arc<AppState>) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("t.db")).await.unwrap();
    let log = LogWriter::spawn(db.clone(), 100);
    let st = AppState::new(db, Box::new(NoFwd), RuntimeSettings::default(), log, dir.path().to_path_buf());
    (dir, Arc::new(st))
}

#[tokio::test]
async fn good_list_saved_and_applied() {
    let served: Served = Arc::new(Mutex::new((200, "||ads.t.com^\n".into())));
    let url = serve(served).await;
    let (_d, st) = state().await;
    let id = st.db.list_insert("teste", &url).await.unwrap();
    assert_eq!(update_list(&st, id).await.unwrap(), 1);
    rebuild_engine(&st).await.unwrap();
    let d = st.engine.load().decide("ads.t.com");
    assert_eq!((d.action, d.reason), (Action::Block, Reason::List { list: id }));
    let row = st.db.list_get(id).await.unwrap().unwrap();
    assert_eq!(row.rule_count, 1);
    assert!(row.last_error.is_none() && row.last_updated.is_some());
}

#[tokio::test]
async fn html_keeps_previous_copy() {
    let served: Served = Arc::new(Mutex::new((200, "||ads.t.com^\n".into())));
    let url = serve(served.clone()).await;
    let (_d, st) = state().await;
    let id = st.db.list_insert("teste", &url).await.unwrap();
    update_list(&st, id).await.unwrap();
    *served.lock().unwrap() = (200, "<!DOCTYPE html><html><body>erro</body></html>".into());
    assert!(update_list(&st, id).await.is_err());
    let row = st.db.list_get(id).await.unwrap().unwrap();
    assert!(row.last_error.is_some());
    rebuild_engine(&st).await.unwrap();
    assert_eq!(st.engine.load().decide("ads.t.com").action, Action::Block);
}

#[tokio::test]
async fn http_404_is_error() {
    let served: Served = Arc::new(Mutex::new((404, "nope".into())));
    let url = serve(served).await;
    let (_d, st) = state().await;
    let id = st.db.list_insert("teste", &url).await.unwrap();
    let e = update_list(&st, id).await.unwrap_err();
    assert!(e.contains("404"), "{e}");
    assert!(st.db.list_get(id).await.unwrap().unwrap().last_error.is_some());
}

#[tokio::test]
async fn disabled_list_not_applied_and_manual_rules_are() {
    let served: Served = Arc::new(Mutex::new((200, "||x.t.com^\n".into())));
    let url = serve(served).await;
    let (_d, st) = state().await;
    let id = st.db.list_insert("teste", &url).await.unwrap();
    update_list(&st, id).await.unwrap();
    st.db.list_set_enabled(id, false).await.unwrap();
    st.db.rule_add(addns::db::repo::RuleKind::Block, "manual.com").await.unwrap();
    rebuild_engine(&st).await.unwrap();
    let e = st.engine.load();
    assert_eq!(e.decide("x.t.com").action, Action::Allow);
    assert_eq!(e.decide("manual.com").reason, Reason::ManualBlock);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_rebuilds_keep_every_rule() {
    for round in 0..5 {
        let (_d, st) = state().await;
        let mut tasks = Vec::new();
        for n in 0..30 {
            let st = st.clone();
            tasks.push(tokio::spawn(async move {
                st.db.rule_add(RuleKind::Block, &format!("r{n}.x{round}.com")).await.unwrap();
                rebuild_engine(&st).await.unwrap();
            }));
        }
        for t in tasks {
            t.await.unwrap();
        }
        let e = st.engine.load();
        let missing: Vec<_> = (0..30).filter(|n| e.decide(&format!("r{n}.x{round}.com")).action != Action::Block).collect();
        assert!(missing.is_empty(), "rodada {round}: regras perdidas {missing:?}");
    }
}

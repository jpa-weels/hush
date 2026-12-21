mod support;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use addns::db::querylog::LogWriter;
use addns::db::Db;
use addns::dns::{ipv6_unavailable, run_dns};
use addns::state::{AppState, BlockingMode, RuntimeSettings};
use addns::upstream::{Answer, ForwardError, Forwarder};
use addns_core::engine::{Engine, EngineInput};
use addns_core::lists::ParsedList;
use async_trait::async_trait;
use hickory_proto::op::ResponseCode;
use hickory_proto::rr::{Name, RData, Record, RecordType};
use support::*;

struct FakeForwarder {
    calls: Arc<AtomicUsize>,
    records: Vec<Record>,
    fail: bool,
}

#[async_trait]
impl Forwarder for FakeForwarder {
    async fn resolve(&self, _name: &Name, _qtype: RecordType) -> Result<Answer, ForwardError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail {
            tokio::time::sleep(Duration::from_millis(50)).await;
            return Err(ForwardError::AllFailed);
        }
        Ok(Answer { rcode: ResponseCode::NoError, records: self.records.clone(), upstream: "fake".into() })
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    state: Arc<AppState>,
    addr: SocketAddr,
    calls: Arc<AtomicUsize>,
}

async fn setup(records: Vec<Record>, fail: bool, settings: RuntimeSettings, input: EngineInput) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("t.db")).await.unwrap();
    let log = LogWriter::spawn(db.clone(), 10_000);
    let calls = Arc::new(AtomicUsize::new(0));
    let fwd = FakeForwarder { calls: calls.clone(), records, fail };
    let state = Arc::new(AppState::new(db, Box::new(fwd), settings, log, dir.path().to_path_buf()));
    state.engine.store(Arc::new(Engine::build(input)));
    let addrs = run_dns(state.clone(), &["127.0.0.1:0".parse().unwrap()]).await.unwrap();
    Setup { _dir: dir, state, addr: addrs[0], calls }
}

fn blocked_input(domain: &str) -> EngineInput {
    EngineInput { manual_block: vec![domain.into()], ..Default::default() }
}

fn ip_of(r: &Record) -> IpAddr {
    match &r.data {
        RData::A(a) => IpAddr::V4(a.0),
        RData::AAAA(a) => IpAddr::V6(a.0),
        other => panic!("tipo inesperado {other:?}"),
    }
}

#[tokio::test]
async fn blocked_returns_null_ip() {
    let s = setup(vec![], false, RuntimeSettings::default(), blocked_input("ads.x.com")).await;
    let r = query_udp(s.addr, "ads.x.com.", RecordType::A).await;
    assert_eq!(ip_of(&r.answers[0]), IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    assert_eq!(r.answers[0].ttl, 10);
    let r = query_udp(s.addr, "x.ads.x.com.", RecordType::AAAA).await;
    assert_eq!(ip_of(&r.answers[0]), IpAddr::V6(Ipv6Addr::UNSPECIFIED));
    assert_eq!(s.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn nxdomain_mode() {
    let settings = RuntimeSettings { blocking_mode: BlockingMode::Nxdomain, ..Default::default() };
    let s = setup(vec![], false, settings, blocked_input("ads.x.com")).await;
    let r = query_udp(s.addr, "ads.x.com.", RecordType::A).await;
    assert_eq!(r.metadata.response_code, ResponseCode::NXDomain);
}

#[tokio::test]
async fn allowed_is_forwarded_and_cached() {
    let s = setup(vec![a("example.com.", [1, 2, 3, 4], 300)], false, RuntimeSettings::default(), EngineInput::default()).await;
    let mut rx = s.state.log.subscribe();
    let r1 = query_udp(s.addr, "example.com.", RecordType::A).await;
    let r2 = query_udp(s.addr, "example.com.", RecordType::A).await;
    assert_eq!(ip_of(&r1.answers[0]), ip_of(&r2.answers[0]));
    assert_eq!(s.calls.load(Ordering::SeqCst), 1);
    let e1 = rx.recv().await.unwrap();
    let e2 = rx.recv().await.unwrap();
    assert!(!e1.cached && e2.cached);
    assert_eq!(e1.upstream.as_deref(), Some("fake"));
}

#[tokio::test]
async fn cname_to_blocked_is_blocked() {
    let input = EngineInput { lists: vec![(1, ParsedList { block: vec!["tracker.net".into()], allow: vec![], ignored: 0 })], ..Default::default() };
    let recs = vec![cname("www.site.com.", "t.tracker.net.", 300), a("t.tracker.net.", [5, 6, 7, 8], 300)];
    let s = setup(recs, false, RuntimeSettings::default(), input).await;
    let mut rx = s.state.log.subscribe();
    let r = query_udp(s.addr, "www.site.com.", RecordType::A).await;
    assert_eq!(r.answers.len(), 1);
    assert_eq!(ip_of(&r.answers[0]), IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let ev = rx.recv().await.unwrap();
    assert!(matches!(ev.reason, addns_core::engine::Reason::Cname { ref target } if target == "t.tracker.net"));
}

#[tokio::test]
async fn manual_allow_skips_cname_block() {
    let input = EngineInput {
        lists: vec![(1, ParsedList { block: vec!["tracker.net".into()], allow: vec![], ignored: 0 })],
        manual_allow: vec!["www.site.com".into()],
        ..Default::default()
    };
    let recs = vec![cname("www.site.com.", "t.tracker.net.", 300), a("t.tracker.net.", [5, 6, 7, 8], 300)];
    let s = setup(recs, false, RuntimeSettings::default(), input).await;
    let mut rx = s.state.log.subscribe();
    let r = query_udp(s.addr, "www.site.com.", RecordType::A).await;
    assert_eq!(r.answers.len(), 2);
    assert_eq!(ip_of(&r.answers[1]), IpAddr::V4(Ipv4Addr::new(5, 6, 7, 8)));
    let ev = rx.recv().await.unwrap();
    assert_eq!(ev.reason, addns_core::engine::Reason::ManualAllow);
}

#[tokio::test]
async fn paused_blocking_still_resolves() {
    let recs = vec![a("ads.x.com.", [9, 9, 9, 9], 60)];
    let s = setup(recs, false, RuntimeSettings::default(), blocked_input("ads.x.com")).await;
    let mut rx = s.state.log.subscribe();
    s.state.pause_for(None);
    assert!(s.state.paused_until().is_some());
    let r = query_udp(s.addr, "ads.x.com.", RecordType::A).await;
    assert_eq!(ip_of(&r.answers[0]), IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)));
    let ev = rx.recv().await.unwrap();
    assert_eq!((ev.action, ev.reason), (addns_core::engine::Action::Allow, addns_core::engine::Reason::Paused));
    s.state.resume();
    let r = query_udp(s.addr, "ads.x.com.", RecordType::A).await;
    assert_eq!(ip_of(&r.answers[0]), IpAddr::V4(Ipv4Addr::UNSPECIFIED));
}

#[tokio::test]
async fn timed_pause_expires() {
    let s = setup(vec![], false, RuntimeSettings::default(), blocked_input("ads.x.com")).await;
    s.state.pause_for(Some(Duration::from_millis(50)));
    assert!(s.state.paused_until().is_some());
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(s.state.paused_until().is_none());
    let r = query_udp(s.addr, "ads.x.com.", RecordType::A).await;
    assert_eq!(ip_of(&r.answers[0]), IpAddr::V4(Ipv4Addr::UNSPECIFIED));
}

#[test]
fn ipv6_unavailable_is_skipped_but_real_errors_are_not() {
    use std::io::{Error, ErrorKind};
    let v6: SocketAddr = "[::]:53".parse().unwrap();
    let v4: SocketAddr = "0.0.0.0:53".parse().unwrap();
    assert!(ipv6_unavailable(v6, &Error::from_raw_os_error(97)));
    assert!(ipv6_unavailable(v6, &Error::from(ErrorKind::AddrNotAvailable)));
    assert!(!ipv6_unavailable(v6, &Error::from(ErrorKind::AddrInUse)));
    assert!(!ipv6_unavailable(v6, &Error::from(ErrorKind::PermissionDenied)));
    assert!(!ipv6_unavailable(v4, &Error::from_raw_os_error(97)));
}

#[tokio::test]
async fn public_ip_refused() {
    let settings = RuntimeSettings { allowed_nets: vec!["10.0.0.0/8".parse().unwrap()], ..Default::default() };
    let s = setup(vec![], false, settings, EngineInput::default()).await;
    let r = query_udp(s.addr, "example.com.", RecordType::A).await;
    assert_eq!(r.metadata.response_code, ResponseCode::Refused);
}

#[tokio::test]
async fn rate_limit_per_ip() {
    let settings = RuntimeSettings { rate_limit: 5, ..Default::default() };
    let s = setup(vec![a("example.com.", [1, 2, 3, 4], 300)], false, settings, EngineInput::default()).await;
    for _ in 0..5 {
        let r = query_udp(s.addr, "example.com.", RecordType::A).await;
        assert_eq!(r.metadata.response_code, ResponseCode::NoError);
    }
    let r = query_udp(s.addr, "example.com.", RecordType::A).await;
    assert_eq!(r.metadata.response_code, ResponseCode::Refused);
}

#[tokio::test]
async fn upstream_down_servfail_but_blocked_still_fast() {
    let s = setup(vec![], true, RuntimeSettings::default(), blocked_input("ads.x.com")).await;
    let r = query_udp(s.addr, "example.com.", RecordType::A).await;
    assert_eq!(r.metadata.response_code, ResponseCode::ServFail);
    let start = Instant::now();
    let r = query_udp(s.addr, "ads.x.com.", RecordType::A).await;
    assert!(start.elapsed() < Duration::from_millis(5), "{:?}", start.elapsed());
    assert_eq!(r.metadata.response_code, ResponseCode::NoError);
}

#[tokio::test]
async fn log_failure_does_not_block_dns() {
    let s = setup(vec![], false, RuntimeSettings::default(), blocked_input("ads.x.com")).await;
    let raw = s.state.db.raw();
    let _guard = raw.lock().unwrap();
    for _ in 0..50 {
        let r = query_udp(s.addr, "ads.x.com.", RecordType::A).await;
        assert_eq!(r.answers.len(), 1);
    }
}

#[tokio::test]
async fn tcp_works() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let s = setup(vec![], false, RuntimeSettings::default(), blocked_input("ads.x.com")).await;
    let mut m = hickory_proto::op::Message::query();
    m.add_query(hickory_proto::op::Query::query(Name::from_str("ads.x.com.").unwrap(), RecordType::A));
    let bytes = m.to_vec().unwrap();
    let mut c = tokio::net::TcpStream::connect(s.addr).await.unwrap();
    c.write_all(&(bytes.len() as u16).to_be_bytes()).await.unwrap();
    c.write_all(&bytes).await.unwrap();
    let len = c.read_u16().await.unwrap() as usize;
    let mut buf = vec![0; len];
    c.read_exact(&mut buf).await.unwrap();
    let r = hickory_proto::op::Message::from_vec(&buf).unwrap();
    assert_eq!(r.answers.len(), 1);
}

mod support;

use std::str::FromStr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use addns::upstream::{FallbackForwarder, ForwardError, Forwarder, UpstreamConfig, UpstreamKind};
use hickory_proto::op::ResponseCode;
use hickory_proto::rr::{Name, RecordType};
use support::*;

fn udp(name: &str, addr: std::net::SocketAddr) -> UpstreamConfig {
    UpstreamConfig { name: name.into(), kind: UpstreamKind::Udp, addr: addr.to_string() }
}

#[tokio::test]
async fn falls_back_to_second() {
    let (good, _) = spawn_fake_dns(Arc::new(|_q| vec![a("example.com.", [1, 2, 3, 4], 300)])).await;
    let f = FallbackForwarder::new(vec![udp("morto", dead_udp_addr()), udp("bom", good)], Duration::from_millis(300)).unwrap();
    let ans = f.resolve(&Name::from_str("example.com.").unwrap(), RecordType::A).await.unwrap();
    assert_eq!(ans.upstream, "bom");
    assert_eq!(ans.rcode, ResponseCode::NoError);
    assert_eq!(ans.records.len(), 1);
}

#[tokio::test]
async fn all_down_is_bounded() {
    let f = FallbackForwarder::new(vec![udp("a", dead_udp_addr()), udp("b", dead_udp_addr())], Duration::from_millis(200)).unwrap();
    let start = Instant::now();
    let r = f.resolve(&Name::from_str("example.com.").unwrap(), RecordType::A).await;
    assert!(matches!(r, Err(ForwardError::AllFailed)));
    assert!(start.elapsed() < Duration::from_millis(1500), "took {:?}", start.elapsed());
}

#[tokio::test]
async fn keeps_cname_chain() {
    let (srv, _) = spawn_fake_dns(Arc::new(|_q| {
        vec![cname("www.site.com.", "t.tracker.net.", 300), a("t.tracker.net.", [5, 6, 7, 8], 300)]
    }))
    .await;
    let f = FallbackForwarder::new(vec![udp("s", srv)], Duration::from_millis(500)).unwrap();
    let ans = f.resolve(&Name::from_str("www.site.com.").unwrap(), RecordType::A).await.unwrap();
    assert!(ans.records.iter().any(|r| r.record_type() == RecordType::CNAME));
}

#[tokio::test]
async fn nodata_is_an_answer_not_failure() {
    let (srv, _) = spawn_fake_dns(Arc::new(|_q| vec![])).await;
    let f = FallbackForwarder::new(vec![udp("s", srv)], Duration::from_millis(500)).unwrap();
    let ans = f.resolve(&Name::from_str("nothing.com.").unwrap(), RecordType::AAAA).await.unwrap();
    assert!(ans.records.is_empty());
}

#[test]
fn rejects_bad_addresses() {
    let bad = UpstreamConfig { name: "x".into(), kind: UpstreamKind::Dot, addr: "sem-ip".into() };
    assert!(FallbackForwarder::new(vec![bad], Duration::from_secs(1)).is_err());
    assert!(FallbackForwarder::new(vec![], Duration::from_secs(1)).is_err());
}

fn q() -> Name {
    Name::from_str("example.com.").unwrap()
}

fn answers() -> Responder {
    Arc::new(|_q| vec![a("example.com.", [1, 2, 3, 4], 300)])
}

#[tokio::test]
async fn fastest_mode_sends_queries_to_the_faster_upstream() {
    let (slow, slow_hits) = spawn_slow_dns(answers(), Duration::from_millis(150)).await;
    let (fast, _) = spawn_fake_dns(answers()).await;
    let f = FallbackForwarder::new(vec![udp("lento", slow), udp("rápido", fast)], Duration::from_millis(1000)).unwrap();
    f.probe_all().await;
    assert_eq!(slow_hits.load(Ordering::SeqCst), 1, "o teste mede os dois");
    for _ in 0..5 {
        assert_eq!(f.resolve(&q(), RecordType::A).await.unwrap().upstream, "rápido");
    }
    assert_eq!(slow_hits.load(Ordering::SeqCst), 1, "o lento não recebe as consultas");
    let stats = f.stats();
    assert_eq!(stats.iter().map(|s| (s.name.as_str(), s.in_use)).collect::<Vec<_>>(), vec![("lento", false), ("rápido", true)]);
    assert!(stats[0].ms.unwrap() >= 150 && stats[1].ms.unwrap() < 150, "{stats:?}");
}

#[tokio::test]
async fn ordered_mode_keeps_the_first_even_when_slower() {
    let (slow, _) = spawn_slow_dns(answers(), Duration::from_millis(100)).await;
    let (fast, _) = spawn_fake_dns(answers()).await;
    let f = FallbackForwarder::new(vec![udp("lento", slow), udp("rápido", fast)], Duration::from_millis(1000)).unwrap();
    f.set_fastest(false);
    f.probe_all().await;
    assert_eq!(f.resolve(&q(), RecordType::A).await.unwrap().upstream, "lento");
    assert!(f.stats()[0].in_use);
}

#[tokio::test]
async fn before_any_measure_the_list_order_is_used() {
    let (slow, _) = spawn_slow_dns(answers(), Duration::from_millis(100)).await;
    let (fast, _) = spawn_fake_dns(answers()).await;
    let f = FallbackForwarder::new(vec![udp("lento", slow), udp("rápido", fast)], Duration::from_millis(1000)).unwrap();
    assert_eq!(f.resolve(&q(), RecordType::A).await.unwrap().upstream, "lento");
}

#[tokio::test]
async fn a_failed_upstream_goes_to_the_back_without_waiting_again() {
    let (good, _) = spawn_fake_dns(answers()).await;
    let f = FallbackForwarder::new(vec![udp("morto", dead_udp_addr()), udp("bom", good)], Duration::from_millis(300)).unwrap();
    assert_eq!(f.resolve(&q(), RecordType::A).await.unwrap().upstream, "bom");
    let start = Instant::now();
    assert_eq!(f.resolve(&q(), RecordType::A).await.unwrap().upstream, "bom");
    assert!(start.elapsed() < Duration::from_millis(250), "não espera o morto de novo: {:?}", start.elapsed());
    let stats = f.stats();
    assert!(stats[0].down && !stats[0].in_use && stats[1].in_use, "{stats:?}");
}

#[tokio::test]
async fn an_upstream_back_up_counts_its_new_time_at_once() {
    let (slow, _) = spawn_slow_dns(answers(), Duration::from_millis(80)).await;
    let f = FallbackForwarder::new(vec![udp("a", dead_udp_addr()), udp("b", slow)], Duration::from_millis(300)).unwrap();
    f.probe_all().await;
    assert!(f.stats()[0].down);
    assert!(f.stats()[1].ms.unwrap() >= 80);
}

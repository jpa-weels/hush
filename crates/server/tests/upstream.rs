mod support;

use std::str::FromStr;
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

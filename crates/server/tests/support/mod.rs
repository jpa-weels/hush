#![allow(dead_code)]
//! Test helpers: a tiny fake upstream DNS server over UDP.

use std::net::{Ipv4Addr, SocketAddr};
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use hickory_proto::op::{Message, OpCode, Query};
use hickory_proto::rr::rdata::{A, CNAME};
use hickory_proto::rr::{Name, RData, Record};
use tokio::net::UdpSocket;

pub mod api;

pub type Responder = Arc<dyn Fn(&Query) -> Vec<Record> + Send + Sync>;

pub fn a(name: &str, ip: [u8; 4], ttl: u32) -> Record {
    Record::from_rdata(Name::from_str(name).unwrap(), ttl, RData::A(A(Ipv4Addr::from(ip))))
}

pub fn cname(name: &str, target: &str, ttl: u32) -> Record {
    Record::from_rdata(Name::from_str(name).unwrap(), ttl, RData::CNAME(CNAME(Name::from_str(target).unwrap())))
}

/// Starts a fake DNS server; returns its address and a counter of queries served.
pub async fn spawn_fake_dns(responder: Responder) -> (SocketAddr, Arc<AtomicUsize>) {
    spawn_slow_dns(responder, std::time::Duration::ZERO).await
}

/// A fake DNS server that waits `delay` before each answer.
pub async fn spawn_slow_dns(responder: Responder, delay: std::time::Duration) -> (SocketAddr, Arc<AtomicUsize>) {
    let sock = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let addr = sock.local_addr().unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        loop {
            let Ok((n, peer)) = sock.recv_from(&mut buf).await else { return };
            let Ok(req) = Message::from_vec(&buf[..n]) else { continue };
            c.fetch_add(1, Ordering::SeqCst);
            let mut resp = Message::response(req.metadata.id, OpCode::Query);
            resp.metadata.recursion_desired = req.metadata.recursion_desired;
            resp.metadata.recursion_available = true;
            for q in &req.queries {
                resp.add_query(q.clone());
                for r in responder(q) {
                    resp.add_answer(r);
                }
            }
            let bytes = resp.to_vec().unwrap();
            let sock = sock.clone();
            tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                let _ = sock.send_to(&bytes, peer).await;
            });
        }
    });
    (addr, count)
}

/// A UDP port with nothing listening on it.
pub fn dead_udp_addr() -> SocketAddr {
    let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    s.local_addr().unwrap()
}

use hickory_proto::op::{Message as Msg, MessageType};
use hickory_proto::rr::RecordType;

/// Sends one query over UDP and returns the parsed response.
pub async fn query_udp(server: SocketAddr, name: &str, qtype: RecordType) -> Msg {
    let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut m = Msg::new(rand_id(), MessageType::Query, OpCode::Query);
    m.metadata.recursion_desired = true;
    m.add_query(Query::query(Name::from_str(name).unwrap(), qtype));
    sock.send_to(&m.to_vec().unwrap(), server).await.unwrap();
    let mut buf = [0u8; 4096];
    let (n, _) = tokio::time::timeout(std::time::Duration::from_secs(5), sock.recv_from(&mut buf)).await.expect("sem resposta").unwrap();
    Msg::from_vec(&buf[..n]).unwrap()
}

fn rand_id() -> u16 {
    static N: AtomicUsize = AtomicUsize::new(1);
    N.fetch_add(1, Ordering::SeqCst) as u16
}

//! DNS server: UDP + TCP listeners and the query handler.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hickory_proto::op::{Edns, Message, MessageType, OpCode, ResponseCode};
use hickory_proto::rr::rdata::{A, AAAA, CNAME};
use hickory_proto::rr::{DNSClass, Name, RData, Record, RecordType};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

use crate::db::now_ms;
use crate::db::querylog::QueryEvent;
use crate::state::{AppState, BlockingMode, Metrics};
use addns_core::engine::{Action, Decision, Reason};

const BLOCKED_TTL: u32 = 10;

/// Binds UDP and TCP on each address and serves forever in background tasks.
/// Returns the bound addresses (useful with port 0).
pub async fn run_dns(state: Arc<AppState>, addrs: &[SocketAddr]) -> anyhow::Result<Vec<SocketAddr>> {
    let mut bound = Vec::new();
    for addr in addrs {
        let bind_err = |e: std::io::Error| {
            let text = crate::tx!(
                "Não consegui abrir a porta {} em {}. Outro programa está usando ou falta permissão (Linux: rode como root ou dê CAP_NET_BIND_SERVICE). Detalhe: {}",
                "Could not open port {} on {}. Another program is using it or permission is missing (Linux: run as root or grant CAP_NET_BIND_SERVICE). Detail: {}",
                "No pude abrir el puerto {} en {}. Otro programa lo está usando o falta permiso (Linux: ejecuta como root o da CAP_NET_BIND_SERVICE). Detalle: {}",
                addr.port(),
                addr.ip(),
                e
            );
            anyhow::Error::new(crate::i18n::StartError { kind: crate::i18n::StartKind::Dns, text })
        };
        let udp = match bind_udp(*addr) {
            Ok(u) => u,
            Err(e) if ipv6_unavailable(*addr, &e) => {
                tracing::warn!("IPv6 indisponível neste servidor, ignorando {addr}");
                continue;
            }
            Err(e) => return Err(bind_err(e)),
        };
        let local = udp.local_addr()?;
        let tcp = bind_tcp(local).map_err(bind_err)?;
        tokio::spawn(serve_udp(state.clone(), Arc::new(udp)));
        tokio::spawn(serve_tcp(state.clone(), tcp));
        tracing::info!("DNS escutando em {local} (UDP e TCP)");
        bound.push(local);
    }
    if bound.is_empty() {
        let text = crate::i18n::Text::new("Nenhum endereço de DNS pôde ser aberto", "No DNS address could be opened", "No se pudo abrir ninguna dirección de DNS");
        return Err(crate::i18n::StartError { kind: crate::i18n::StartKind::Dns, text }.into());
    }
    Ok(bound)
}

/// True when an IPv6 listener failed only because the host has no IPv6
/// (kernel booted with ipv6.disable=1, or IPv6 off on every interface).
/// Port in use and missing permission are real errors and still stop the boot.
pub fn ipv6_unavailable(addr: SocketAddr, e: &std::io::Error) -> bool {
    const EAFNOSUPPORT: i32 = 97;
    addr.is_ipv6() && (e.raw_os_error() == Some(EAFNOSUPPORT) || e.kind() == std::io::ErrorKind::AddrNotAvailable)
}

fn socket_for(addr: SocketAddr, ty: Type, proto: Protocol) -> std::io::Result<Socket> {
    let s = Socket::new(Domain::for_address(addr), ty, Some(proto))?;
    if addr.is_ipv6() {
        s.set_only_v6(true)?;
    }
    s.set_reuse_address(true)?;
    s.set_nonblocking(true)?;
    s.bind(&addr.into())?;
    Ok(s)
}

fn bind_udp(addr: SocketAddr) -> std::io::Result<UdpSocket> {
    UdpSocket::from_std(socket_for(addr, Type::DGRAM, Protocol::UDP)?.into())
}

fn bind_tcp(addr: SocketAddr) -> std::io::Result<TcpListener> {
    let s = socket_for(addr, Type::STREAM, Protocol::TCP)?;
    s.listen(1024)?;
    TcpListener::from_std(s.into())
}

async fn serve_udp(state: Arc<AppState>, sock: Arc<UdpSocket>) {
    let mut buf = vec![0u8; 4096];
    loop {
        let (n, peer) = match sock.recv_from(&mut buf).await {
            Ok(v) => v,
            Err(e) => {
                tracing::debug!("erro UDP: {e}");
                continue;
            }
        };
        let packet = buf[..n].to_vec();
        let (state, sock) = (state.clone(), sock.clone());
        tokio::spawn(async move {
            let Ok(req) = Message::from_vec(&packet) else { return };
            let limit = req.edns.as_ref().map(|e| e.max_payload().max(512)).unwrap_or(512) as usize;
            let resp = handle(&state, peer.ip(), &req).await;
            let Ok(mut bytes) = resp.to_vec() else { return };
            if bytes.len() > limit {
                let mut t = resp.truncate();
                t.metadata.truncation = true;
                if let Ok(b) = t.to_vec() {
                    bytes = b;
                }
            }
            let _ = sock.send_to(&bytes, peer).await;
        });
    }
}

async fn serve_tcp(state: Arc<AppState>, listener: TcpListener) {
    loop {
        let Ok((stream, peer)) = listener.accept().await else { continue };
        let state = state.clone();
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_secs(30), tcp_conn(state, stream, peer.ip())).await;
        });
    }
}

async fn tcp_conn(state: Arc<AppState>, mut stream: TcpStream, ip: IpAddr) -> std::io::Result<()> {
    loop {
        let len = match stream.read_u16().await {
            Ok(l) => l as usize,
            Err(_) => return Ok(()),
        };
        let mut buf = vec![0u8; len];
        stream.read_exact(&mut buf).await?;
        let Ok(req) = Message::from_vec(&buf) else { return Ok(()) };
        let resp = handle(&state, ip, &req).await;
        let Ok(bytes) = resp.to_vec() else { return Ok(()) };
        stream.write_all(&(bytes.len() as u16).to_be_bytes()).await?;
        stream.write_all(&bytes).await?;
    }
}

fn base_response(req: &Message, rcode: ResponseCode) -> Message {
    let mut m = Message::new(req.metadata.id, MessageType::Response, OpCode::Query);
    m.metadata.recursion_desired = req.metadata.recursion_desired;
    m.metadata.recursion_available = true;
    m.metadata.response_code = rcode;
    for q in &req.queries {
        m.add_query(q.clone());
    }
    if req.edns.is_some() {
        let mut e = Edns::new();
        e.set_max_payload(1232);
        m.set_edns(e);
    }
    m
}

fn domain_of(name: &Name) -> String {
    let s = name.to_ascii().to_ascii_lowercase();
    s.strip_suffix('.').unwrap_or(&s).to_string()
}

fn blocked_response(req: &Message, mode: BlockingMode, name: &Name, qtype: RecordType) -> Message {
    let rdata = match (mode, qtype) {
        (BlockingMode::NullIp, RecordType::A) => Some(RData::A(A(Ipv4Addr::UNSPECIFIED))),
        (BlockingMode::NullIp, RecordType::AAAA) => Some(RData::AAAA(AAAA(Ipv6Addr::UNSPECIFIED))),
        _ => None,
    };
    match rdata {
        Some(r) => {
            let mut m = base_response(req, ResponseCode::NoError);
            m.add_answer(Record::from_rdata(name.clone(), BLOCKED_TTL, r));
            m
        }
        None => base_response(req, ResponseCode::NXDomain),
    }
}

/// Answers one DNS request. Never touches SQLite synchronously.
pub async fn handle(state: &AppState, client: IpAddr, req: &Message) -> Message {
    let client = client.to_canonical();
    let started = Instant::now();
    let settings = state.settings.load();

    if req.metadata.message_type != MessageType::Query || req.metadata.op_code != OpCode::Query {
        return base_response(req, ResponseCode::NotImp);
    }
    if !settings.allowed_nets.iter().any(|n| n.contains(&client)) || state.rate.hit(client, settings.rate_limit) {
        Metrics::inc(&state.metrics.refused);
        return base_response(req, ResponseCode::Refused);
    }
    let Some(q) = req.queries.first() else {
        return base_response(req, ResponseCode::FormErr);
    };
    if q.query_class() != DNSClass::IN {
        return base_response(req, ResponseCode::NotImp);
    }
    let name = q.name().clone();
    let qtype = q.query_type();
    if qtype == RecordType::ANY {
        return base_response(req, ResponseCode::NoError);
    }
    let domain = domain_of(&name);
    Metrics::inc(&state.metrics.total);

    let engine = state.engine.load();
    let client_ip = client.to_string();
    let mut decision = engine.decide_for(&domain, Some(&client_ip));
    // The AI only acts where no rule or list decided: it confirms or undoes the
    // Automático, and blocks what a recording found.
    if matches!(decision.reason, Reason::None | Reason::Auto { .. } | Reason::AutoMarked { .. }) {
        match state.ai.lookup(&domain) {
            Some(true) => decision = Decision { action: Action::Block, reason: Reason::AiBlock },
            Some(false) => decision = Decision { action: Action::Allow, reason: Reason::AiAllow },
            None if decision.reason != Reason::None => state.ai.enqueue(&domain),
            None => {}
        }
    }
    let paused = state.paused_until().is_some();
    if paused && decision.action == Action::Block {
        decision.action = Action::Allow;
        decision.reason = Reason::Paused;
    }
    let mut ev = QueryEvent {
        ts_ms: now_ms(),
        client,
        domain: domain.clone(),
        qtype: u16::from(qtype),
        action: decision.action,
        reason: decision.reason.clone(),
        upstream: None,
        elapsed_us: 0,
        cached: false,
    };

    let resp = if decision.action == Action::Block {
        // Firefox and iCloud Private Relay only stop skipping the network DNS on "does not exist",
        // whatever blocked the signal (the card, a list or a rule).
        let signal = crate::categories::is_signal(&domain);
        blocked_response(req, if signal { BlockingMode::Nxdomain } else { settings.blocking_mode }, &name, qtype)
    } else {
        // Safe search: ask for the safe host and answer the original name as its alias.
        let alias = match &decision.reason {
            Reason::SafeSearch { target } => Name::from_ascii(format!("{target}.")).ok(),
            _ => None,
        };
        let ask = alias.clone().unwrap_or_else(|| name.clone());
        let answer = match state.cache.get(&ask, qtype) {
            Some(a) => {
                ev.cached = true;
                Ok(a)
            }
            None => {
                let t = Instant::now();
                let fwd = state.forwarder.load();
                let r = fwd.resolve(&ask, qtype).await;
                if r.is_ok() {
                    state.metrics.upstream_us_sum.fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
                    Metrics::inc(&state.metrics.upstream_count);
                }
                if let Ok(a) = &r {
                    state.cache.put(&ask, qtype, a);
                }
                r
            }
        };
        match answer {
            Ok(a) => {
                ev.upstream = Some(a.upstream.clone());
                // A domain the user (or a list exception) released stays released,
                // even when its CNAME points at a blocked name.
                let released = paused || matches!(decision.reason, Reason::ManualAllow | Reason::ListException { .. });
                let cname_hit = a.records.iter().find_map(|r| match &r.data {
                    RData::CNAME(c) => {
                        let target = domain_of(&c.0);
                        (!released && engine.blocked_by_rules_for(&target, Some(&client_ip))).then_some(target)
                    }
                    _ => None,
                });
                match cname_hit {
                    Some(target) => {
                        ev.action = Action::Block;
                        ev.reason = Reason::Cname { target };
                        blocked_response(req, settings.blocking_mode, &name, qtype)
                    }
                    None => {
                        let mut m = base_response(req, a.rcode);
                        if let Some(target) = alias {
                            m.add_answer(Record::from_rdata(name.clone(), 300, RData::CNAME(CNAME(target))));
                        }
                        for r in a.records {
                            m.add_answer(r);
                        }
                        m
                    }
                }
            }
            Err(_) => {
                Metrics::inc(&state.metrics.servfail);
                base_response(req, ResponseCode::ServFail)
            }
        }
    };

    if ev.action == Action::Block {
        Metrics::inc(&state.metrics.blocked);
        if matches!(ev.reason, Reason::Auto { .. }) {
            Metrics::inc(&state.metrics.auto_blocked);
        }
    }
    ev.elapsed_us = started.elapsed().as_micros().min(u32::MAX as u128) as u32;
    state.log.send(ev);
    resp
}

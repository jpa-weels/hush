//! Upstream DNS servers.

use crate::i18n::{Msg, Text};
use crate::tx;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpstreamKind {
    Udp,
    Doh,
    Dot,
}

impl UpstreamKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            UpstreamKind::Udp => "udp",
            UpstreamKind::Doh => "doh",
            UpstreamKind::Dot => "dot",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "udp" => Some(Self::Udp),
            "doh" => Some(Self::Doh),
            "dot" => Some(Self::Dot),
            _ => None,
        }
    }
}

/// `addr`: UDP "1.1.1.1:53"; DoH "https://host/path@ip[:port]"; DoT "tls.name@ip[:port]".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamConfig {
    pub name: String,
    pub kind: UpstreamKind,
    pub addr: String,
}

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hickory_resolver::config::{NameServerConfig, ResolveHosts, ResolverConfig, ResolverOpts};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::proto::op::ResponseCode;
use hickory_resolver::proto::rr::{Name, Record, RecordType};
use hickory_resolver::TokioResolver;

#[derive(Debug, Clone)]
pub struct Answer {
    pub rcode: ResponseCode,
    pub records: Vec<Record>,
    pub upstream: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ForwardError {
    #[error("nenhum DNS de saída respondeu")]
    AllFailed,
}

/// How one upstream is doing, for the DNS page.
#[derive(Debug, Clone, Serialize)]
pub struct UpstreamStat {
    pub name: String,
    /// Average answer time, once measured.
    pub ms: Option<u32>,
    /// The last try failed or timed out.
    pub down: bool,
    /// The one the next query goes to.
    pub in_use: bool,
}

#[async_trait]
pub trait Forwarder: Send + Sync {
    async fn resolve(&self, name: &Name, qtype: RecordType) -> Result<Answer, ForwardError>;
    /// Sends a test query to every upstream to measure it.
    async fn probe_all(&self) {}
    fn stats(&self) -> Vec<UpstreamStat> {
        Vec::new()
    }
    /// `true`: each query goes to the fastest upstream; `false`: to the first in the list.
    fn set_fastest(&self, _on: bool) {}
}

/// Recent answer times of one upstream.
#[derive(Debug, Clone, Copy, Default)]
struct Speed {
    /// Moving average in ms; `None` until the first answer.
    ms: Option<f64>,
    down: bool,
}

impl Speed {
    /// Weight of a new answer in the average.
    const NEW: f64 = 0.3;

    fn ok(&mut self, ms: f64) {
        self.ms = Some(match self.ms {
            Some(old) if !self.down => old * (1.0 - Self::NEW) + ms * Self::NEW,
            _ => ms,
        });
        self.down = false;
    }

    /// Sort key: measured ones by time, then the not yet measured, then the failed ones.
    fn rank(&self) -> f64 {
        match (self.down, self.ms) {
            (true, _) => 2e12,
            (false, None) => 1e12,
            (false, Some(ms)) => ms,
        }
    }
}

struct Upstream {
    name: String,
    resolver: TokioResolver,
    speed: std::sync::Mutex<Speed>,
}

/// Sends each query to the fastest upstream (or the first in the list, when set so); an error
/// or timeout moves on to the next. Answer times come from real queries and from `probe_all`.
pub struct FallbackForwarder {
    ups: Vec<Upstream>,
    timeout: Duration,
    fastest: std::sync::atomic::AtomicBool,
}

fn split_ip(s: &str, default_port: u16) -> anyhow::Result<(IpAddr, u16)> {
    if let Ok(sa) = s.parse::<SocketAddr>() {
        return Ok((sa.ip(), sa.port()));
    }
    let ip: IpAddr = s.trim_matches(['[', ']']).parse().map_err(|_| Msg(tx!("IP inválido: {}", "Invalid IP: {}", "IP no válida: {}", s)))?;
    Ok((ip, default_port))
}

/// Builds the name server config for one upstream.
pub fn name_server(cfg: &UpstreamConfig) -> anyhow::Result<NameServerConfig> {
    Ok(match cfg.kind {
        UpstreamKind::Udp => {
            let (ip, port) = split_ip(cfg.addr.trim(), 53)?;
            let mut ns = NameServerConfig::udp_and_tcp(ip);
            ns.connections.iter_mut().for_each(|c| c.port = port);
            ns
        }
        UpstreamKind::Dot => {
            let (host, ip) = cfg.addr.trim().rsplit_once('@').ok_or_else(|| anyhow::anyhow!("use nome@ip, ex: dns.quad9.net@9.9.9.9"))?;
            let (ip, port) = split_ip(ip, 853)?;
            let mut ns = NameServerConfig::tls(ip, Arc::from(host));
            ns.connections.iter_mut().for_each(|c| c.port = port);
            ns
        }
        UpstreamKind::Doh => {
            let (url, ip) = cfg.addr.trim().rsplit_once('@').ok_or_else(|| anyhow::anyhow!("use url@ip, ex: https://cloudflare-dns.com/dns-query@1.1.1.1"))?;
            let rest = url.strip_prefix("https://").ok_or_else(|| anyhow::anyhow!("a URL precisa começar com https://"))?;
            let (host, path) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, "/dns-query"),
            };
            let (ip, port) = split_ip(ip, 443)?;
            let mut ns = NameServerConfig::https(ip, Arc::from(host), Some(Arc::from(path)));
            ns.connections.iter_mut().for_each(|c| c.port = port);
            ns
        }
    })
}

impl FallbackForwarder {
    pub fn new(upstreams: Vec<UpstreamConfig>, timeout: Duration) -> anyhow::Result<Self> {
        if upstreams.is_empty() {
            return Err(Msg(Text::new("Informe pelo menos um DNS de saída", "Enter at least one upstream DNS", "Escribe al menos un DNS de salida")).into());
        }
        let mut ups = Vec::with_capacity(upstreams.len());
        for u in upstreams {
            let ns = name_server(&u).map_err(|e| anyhow::anyhow!("{}: {e}", u.name))?;
            let mut opts = ResolverOpts::default();
            opts.timeout = timeout;
            opts.attempts = 1;
            opts.cache_size = 0;
            opts.ndots = 0;
            opts.preserve_intermediates = true;
            opts.recursion_desired = true;
            opts.use_hosts_file = ResolveHosts::Never;
            opts.num_concurrent_reqs = 1;
            let resolver = TokioResolver::builder_with_config(ResolverConfig::from_name_servers(vec![ns]), TokioRuntimeProvider::default())
                .with_options(opts)
                .build()?;
            ups.push(Upstream { name: u.name, resolver, speed: Default::default() });
        }
        Ok(Self { ups, timeout, fastest: std::sync::atomic::AtomicBool::new(true) })
    }

    fn speed(&self, i: usize) -> Speed {
        *self.ups[i].speed.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_speed(&self, i: usize, f: impl FnOnce(&mut Speed)) {
        f(&mut self.ups[i].speed.lock().unwrap_or_else(|e| e.into_inner()));
    }

    /// Upstream indexes in the order a query tries them.
    fn order(&self) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.ups.len()).collect();
        if self.fastest.load(std::sync::atomic::Ordering::Relaxed) {
            let ranks: Vec<f64> = idx.iter().map(|&i| self.speed(i).rank()).collect();
            idx.sort_by(|&a, &b| ranks[a].total_cmp(&ranks[b]));
        } else {
            // in list order, but one that failed waits behind the ones that answer
            idx.sort_by_key(|&i| self.speed(i).down);
        }
        idx
    }

    /// One try at one upstream, timed. `None` when it failed or took too long.
    async fn ask(&self, i: usize, name: &Name, qtype: RecordType) -> Option<Answer> {
        let up = &self.ups[i];
        let answer = |rcode, records| Answer { rcode, records, upstream: up.name.clone() };
        let start = Instant::now();
        let result = match tokio::time::timeout(self.timeout, up.resolver.lookup(name.clone(), qtype)).await {
            Ok(Ok(lookup)) => Some(answer(ResponseCode::NoError, lookup.answers().to_vec())),
            Ok(Err(e)) if e.is_nx_domain() => Some(answer(ResponseCode::NXDomain, vec![])),
            Ok(Err(e)) if e.is_no_records_found() => Some(answer(ResponseCode::NoError, vec![])),
            Ok(Err(e)) => {
                tracing::debug!("upstream {} falhou: {e}", up.name);
                None
            }
            Err(_) => {
                tracing::debug!("upstream {} passou do tempo", up.name);
                None
            }
        };
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        self.set_speed(i, |s| if result.is_some() { s.ok(ms) } else { s.down = true });
        result
    }
}

#[async_trait]
impl Forwarder for FallbackForwarder {
    async fn resolve(&self, name: &Name, qtype: RecordType) -> Result<Answer, ForwardError> {
        for i in self.order() {
            if let Some(a) = self.ask(i, name, qtype).await {
                return Ok(a);
            }
        }
        Err(ForwardError::AllFailed)
    }

    async fn probe_all(&self) {
        let Ok(name) = Name::from_ascii(PROBE_NAME) else { return };
        futures_util::future::join_all((0..self.ups.len()).map(|i| self.ask(i, &name, RecordType::A))).await;
    }

    fn stats(&self) -> Vec<UpstreamStat> {
        let first = self.order().first().copied();
        (0..self.ups.len())
            .map(|i| {
                let s = self.speed(i);
                UpstreamStat { name: self.ups[i].name.clone(), ms: s.ms.map(|m| m.round() as u32), down: s.down, in_use: Some(i) == first }
            })
            .collect()
    }

    fn set_fastest(&self, on: bool) {
        self.fastest.store(on, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Name every test query asks for.
const PROBE_NAME: &str = "example.com.";

/// Measures one upstream by resolving example.com.
pub async fn probe(cfg: &UpstreamConfig) -> Result<Duration, String> {
    let f = FallbackForwarder::new(vec![cfg.clone()], Duration::from_secs(3)).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let name = Name::from_ascii(PROBE_NAME).map_err(|e| e.to_string())?;
    f.resolve(&name, RecordType::A).await.map_err(|e| e.to_string())?;
    Ok(start.elapsed())
}

/// Setting key: `true` (default) sends each query to the fastest upstream.
pub const FASTEST_KEY: &str = "upstream_fastest";

/// How often every upstream gets a test query.
pub const PROBE_EVERY: Duration = Duration::from_secs(60);

pub async fn fastest_setting(db: &crate::db::Db) -> bool {
    db.setting_get::<bool>(FASTEST_KEY).await.ok().flatten().unwrap_or(true)
}

/// Puts a new set of upstreams in use: applies the saved mode and measures them right away.
pub async fn install(state: &std::sync::Arc<crate::state::AppState>, f: Box<dyn Forwarder>) {
    f.set_fastest(fastest_setting(&state.db).await);
    state.set_forwarder(f);
    let current = state.forwarder.load_full();
    tokio::spawn(async move { current.probe_all().await });
}

/// Measures every upstream once a minute, so the fastest is known even with no traffic.
pub fn spawn_prober(state: std::sync::Arc<crate::state::AppState>) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(PROBE_EVERY).await;
            state.forwarder.load_full().probe_all().await;
        }
    });
}

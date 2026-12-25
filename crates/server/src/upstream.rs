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

#[async_trait]
pub trait Forwarder: Send + Sync {
    async fn resolve(&self, name: &Name, qtype: RecordType) -> Result<Answer, ForwardError>;
}

struct Upstream {
    name: String,
    resolver: TokioResolver,
}

/// Tries each upstream in order; an error or timeout moves on to the next.
pub struct FallbackForwarder {
    ups: Vec<Upstream>,
    timeout: Duration,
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
            ups.push(Upstream { name: u.name, resolver });
        }
        Ok(Self { ups, timeout })
    }
}

#[async_trait]
impl Forwarder for FallbackForwarder {
    async fn resolve(&self, name: &Name, qtype: RecordType) -> Result<Answer, ForwardError> {
        for up in &self.ups {
            let answer = |rcode, records| Answer { rcode, records, upstream: up.name.clone() };
            match tokio::time::timeout(self.timeout, up.resolver.lookup(name.clone(), qtype)).await {
                Ok(Ok(lookup)) => return Ok(answer(ResponseCode::NoError, lookup.answers().to_vec())),
                Ok(Err(e)) if e.is_nx_domain() => return Ok(answer(ResponseCode::NXDomain, vec![])),
                Ok(Err(e)) if e.is_no_records_found() => return Ok(answer(ResponseCode::NoError, vec![])),
                Ok(Err(e)) => tracing::debug!("upstream {} falhou: {e}", up.name),
                Err(_) => tracing::debug!("upstream {} passou do tempo", up.name),
            }
        }
        Err(ForwardError::AllFailed)
    }
}

/// Measures one upstream by resolving example.com.
pub async fn probe(cfg: &UpstreamConfig) -> Result<Duration, String> {
    let f = FallbackForwarder::new(vec![cfg.clone()], Duration::from_secs(3)).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let name = Name::from_ascii("example.com.").map_err(|e| e.to_string())?;
    f.resolve(&name, RecordType::A).await.map_err(|e| e.to_string())?;
    Ok(start.elapsed())
}

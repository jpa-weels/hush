//! Shared runtime state.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwap;
use ipnet::IpNet;
use serde::{Deserialize, Serialize};

use crate::cache::DnsCache;
use crate::db::querylog::LogSender;
use crate::db::Db;
use crate::upstream::Forwarder;
use addns_core::auto::AutoConfig;
use addns_core::engine::Engine;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockingMode {
    NullIp,
    Nxdomain,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuntimeSettings {
    pub blocking_mode: BlockingMode,
    pub allowed_nets: Vec<IpNet>,
    /// Max queries per client IP per 10 s window.
    pub rate_limit: u32,
    pub auto: AutoConfig,
    /// Seconds before and after a site query that count as "used by the site".
    pub sites_window: (u32, u32),
    pub list_interval_h: u32,
    pub retention_days: u32,
    /// Local time offset for Regras > Categorias schedules, in minutes (Brasília = -180).
    pub tz_offset_min: i32,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        let nets = ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "127.0.0.0/8", "169.254.0.0/16", "::1/128", "fc00::/7", "fe80::/10"];
        Self {
            blocking_mode: BlockingMode::NullIp,
            allowed_nets: nets.iter().map(|n| n.parse().unwrap()).collect(),
            rate_limit: 1000,
            auto: AutoConfig::default(),
            sites_window: (5, 30),
            list_interval_h: 24,
            retention_days: 30,
            tz_offset_min: -180,
        }
    }
}

#[derive(Debug, Default)]
pub struct Metrics {
    pub total: AtomicU64,
    pub blocked: AtomicU64,
    pub auto_blocked: AtomicU64,
    pub refused: AtomicU64,
    pub servfail: AtomicU64,
    pub upstream_us_sum: AtomicU64,
    pub upstream_count: AtomicU64,
}

impl Metrics {
    pub fn inc(c: &AtomicU64) {
        c.fetch_add(1, Ordering::Relaxed);
    }

    pub fn upstream_avg_ms(&self) -> f64 {
        let n = self.upstream_count.load(Ordering::Relaxed);
        if n == 0 { 0.0 } else { self.upstream_us_sum.load(Ordering::Relaxed) as f64 / n as f64 / 1000.0 }
    }
}

const RATE_WINDOW: Duration = Duration::from_secs(10);

/// Fixed-window per-IP rate limiter.
#[derive(Default)]
pub struct RateLimiter {
    map: Mutex<HashMap<IpAddr, (Instant, u32)>>,
}

impl RateLimiter {
    /// Counts one query; returns true when the IP is over `limit` in the current window.
    pub fn hit(&self, ip: IpAddr, limit: u32) -> bool {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if map.len() > 10_000 {
            map.retain(|_, (start, _)| now.duration_since(*start) < RATE_WINDOW);
        }
        let e = map.entry(ip).or_insert((now, 0));
        if now.duration_since(e.0) >= RATE_WINDOW {
            *e = (now, 0);
        }
        e.1 += 1;
        e.1 > limit
    }
}

pub struct AppState {
    pub rate: RateLimiter,
    pub db: Db,
    pub engine: ArcSwap<Engine>,
    pub forwarder: ArcSwap<Box<dyn Forwarder>>,
    pub cache: DnsCache,
    pub log: LogSender,
    pub settings: ArcSwap<RuntimeSettings>,
    pub metrics: Metrics,
    pub data_dir: PathBuf,
    /// Serializes engine rebuilds so a slower, older rebuild never overwrites a newer one.
    pub rebuild_lock: tokio::sync::Mutex<()>,
    /// Per list, how many domains it puts in use (Listas page). Set at each rebuild.
    pub list_in_use: ArcSwap<HashMap<addns_core::engine::ListId, usize>>,
    /// OpenAI review of what the Automático flags.
    pub ai: crate::ai::Ai,
    /// Language of the install (Configurações > Geral).
    pub lang: crate::i18n::LangCell,
    paused_until_ms: std::sync::atomic::AtomicI64,
}

impl AppState {
    /// Pauses blocking (DNS keeps resolving). `None` = until resumed.
    /// Kept in memory only: a restart brings blocking back.
    pub fn pause_for(&self, d: Option<std::time::Duration>) {
        let until = d.map(|d| crate::db::now_ms() + d.as_millis() as i64).unwrap_or(i64::MAX);
        self.paused_until_ms.store(until, Ordering::Relaxed);
    }

    pub fn resume(&self) {
        self.paused_until_ms.store(0, Ordering::Relaxed);
    }

    /// End of the current pause (`i64::MAX` when open-ended), or `None` when blocking.
    pub fn paused_until(&self) -> Option<i64> {
        let until = self.paused_until_ms.load(Ordering::Relaxed);
        (until > crate::db::now_ms()).then_some(until)
    }

    pub fn new(db: Db, forwarder: Box<dyn Forwarder>, settings: RuntimeSettings, log: LogSender, data_dir: PathBuf) -> AppState {
        AppState {
            rate: RateLimiter::default(),
            db,
            engine: ArcSwap::from_pointee(Engine::empty()),
            forwarder: ArcSwap::from_pointee(forwarder),
            cache: DnsCache::new(10_000),
            log,
            settings: ArcSwap::from_pointee(settings),
            metrics: Metrics::default(),
            data_dir,
            rebuild_lock: tokio::sync::Mutex::new(()),
            list_in_use: ArcSwap::from_pointee(HashMap::new()),
            ai: crate::ai::Ai::default(),
            lang: crate::i18n::LangCell::default(),
            paused_until_ms: std::sync::atomic::AtomicI64::new(0),
        }
    }

    pub fn set_forwarder(&self, f: Box<dyn Forwarder>) {
        self.forwarder.store(Arc::new(f));
        self.cache.clear();
    }
}

//! DNS answer cache with TTL and LRU eviction.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hickory_resolver::proto::op::ResponseCode;
use hickory_resolver::proto::rr::{Name, RecordType};
use lru::LruCache;

use crate::upstream::Answer;

pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

const MIN_TTL: u32 = 5;
const MAX_TTL: u32 = 3600;
const NEGATIVE_TTL: u32 = 60;

struct Entry {
    answer: Answer,
    stored: Instant,
    expires: Instant,
}

pub struct DnsCache {
    inner: Mutex<LruCache<(Name, RecordType), Entry>>,
    clock: Clock,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl DnsCache {
    pub fn new(max_entries: usize) -> Self {
        Self::with_clock(max_entries, Arc::new(Instant::now))
    }

    pub fn with_clock(max_entries: usize, clock: Clock) -> Self {
        let cap = NonZeroUsize::new(max_entries.max(1)).unwrap();
        Self { inner: Mutex::new(LruCache::new(cap)), clock, hits: AtomicU64::new(0), misses: AtomicU64::new(0) }
    }

    pub fn get(&self, name: &Name, qtype: RecordType) -> Option<Answer> {
        let now = (self.clock)();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = (name.clone(), qtype);
        let hit = match inner.get(&key) {
            Some(e) if e.expires > now => {
                let elapsed = now.duration_since(e.stored).as_secs() as u32;
                let mut a = e.answer.clone();
                for r in &mut a.records {
                    r.ttl = r.ttl.saturating_sub(elapsed).max(1);
                }
                Some(a)
            }
            Some(_) => {
                inner.pop(&key);
                None
            }
            None => None,
        };
        let counter = if hit.is_some() { &self.hits } else { &self.misses };
        counter.fetch_add(1, Ordering::Relaxed);
        hit
    }

    pub fn put(&self, name: &Name, qtype: RecordType, answer: &Answer) {
        let ttl = if answer.rcode == ResponseCode::NXDomain || answer.records.is_empty() {
            NEGATIVE_TTL
        } else {
            answer.records.iter().map(|r| r.ttl).min().unwrap_or(MIN_TTL).clamp(MIN_TTL, MAX_TTL)
        };
        let now = (self.clock)();
        let mut answer = answer.clone();
        for r in &mut answer.records {
            r.ttl = r.ttl.clamp(MIN_TTL, MAX_TTL);
        }
        let entry = Entry { answer, stored: now, expires: now + Duration::from_secs(ttl as u64) };
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).put((name.clone(), qtype), entry);
    }

    pub fn clear(&self) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_resolver::proto::rr::rdata::A;
    use hickory_resolver::proto::rr::{RData, Record};
    use std::str::FromStr;
    use std::sync::Mutex as StdMutex;

    fn answer(ttl: u32) -> Answer {
        let name = Name::from_str("example.com.").unwrap();
        Answer {
            rcode: ResponseCode::NoError,
            records: vec![Record::from_rdata(name, ttl, RData::A(A::new(1, 2, 3, 4)))],
            upstream: "t".into(),
        }
    }

    fn clock() -> (Arc<StdMutex<Instant>>, Clock) {
        let now = Arc::new(StdMutex::new(Instant::now()));
        let n = now.clone();
        (now, Arc::new(move || *n.lock().unwrap()))
    }

    #[test]
    fn cache_ttl_and_hits() {
        let (now, clk) = clock();
        let c = DnsCache::with_clock(100, clk);
        let name = Name::from_str("example.com.").unwrap();
        c.put(&name, RecordType::A, &answer(5));
        assert!(c.get(&name, RecordType::A).is_some());
        assert_eq!(c.hits(), 1);
        *now.lock().unwrap() += Duration::from_secs(6);
        assert!(c.get(&name, RecordType::A).is_none());
        assert_eq!(c.misses(), 1);
    }

    #[test]
    fn remaining_ttl_is_reported() {
        let (now, clk) = clock();
        let c = DnsCache::with_clock(100, clk);
        let name = Name::from_str("example.com.").unwrap();
        c.put(&name, RecordType::A, &answer(300));
        *now.lock().unwrap() += Duration::from_secs(100);
        let got = c.get(&name, RecordType::A).unwrap();
        assert_eq!(got.records[0].ttl, 200);
    }

    #[test]
    fn min_ttl_and_lru() {
        let (_now, clk) = clock();
        let c = DnsCache::with_clock(2, clk);
        let n = |s: &str| Name::from_str(s).unwrap();
        c.put(&n("a.com."), RecordType::A, &answer(0)); // clamped to 5 s, still cached
        assert!(c.get(&n("a.com."), RecordType::A).is_some());
        c.put(&n("b.com."), RecordType::A, &answer(60));
        c.put(&n("c.com."), RecordType::A, &answer(60));
        assert!(c.get(&n("b.com."), RecordType::A).is_some());
        assert!(c.get(&n("a.com."), RecordType::A).is_none()); // evicted
    }

    #[test]
    fn nxdomain_cached_60s() {
        let (now, clk) = clock();
        let c = DnsCache::with_clock(10, clk);
        let name = Name::from_str("nx.com.").unwrap();
        c.put(&name, RecordType::A, &Answer { rcode: ResponseCode::NXDomain, records: vec![], upstream: "t".into() });
        *now.lock().unwrap() += Duration::from_secs(59);
        assert!(c.get(&name, RecordType::A).is_some());
        *now.lock().unwrap() += Duration::from_secs(2);
        assert!(c.get(&name, RecordType::A).is_none());
    }
}

//! Query log: non-blocking writer with batching, hourly aggregates and retention.

use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use rusqlite::params;
use serde::Serialize;
use tokio::sync::{broadcast, mpsc, oneshot};

use super::Db;
use addns_core::engine::{Action, Reason};

const MAX_BATCH: usize = 1000;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Serialize)]
pub struct QueryEvent {
    pub ts_ms: i64,
    pub client: IpAddr,
    pub domain: String,
    pub qtype: u16,
    pub action: Action,
    pub reason: Reason,
    pub upstream: Option<String>,
    pub elapsed_us: u32,
    pub cached: bool,
}

enum Msg {
    Event(QueryEvent),
    Flush(oneshot::Sender<()>),
}

#[derive(Clone)]
pub struct LogSender {
    tx: mpsc::Sender<Msg>,
    live: broadcast::Sender<QueryEvent>,
    dropped: Arc<AtomicU64>,
}

impl LogSender {
    /// Never blocks; drops (and counts) the event when the queue is full.
    pub fn send(&self, ev: QueryEvent) {
        let _ = self.live.send(ev.clone());
        if self.tx.try_send(Msg::Event(ev)).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<QueryEvent> {
        self.live.subscribe()
    }

    /// Waits until everything sent before this call is written.
    pub async fn flush(&self) {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(Msg::Flush(tx)).await.is_ok() {
            let _ = rx.await;
        }
    }
}

pub struct LogWriter;

impl LogWriter {
    pub fn spawn(db: Db, capacity: usize) -> LogSender {
        let (tx, mut rx) = mpsc::channel::<Msg>(capacity.max(1));
        let (live, _) = broadcast::channel(1024);
        tokio::spawn(async move {
            let mut batch = Vec::with_capacity(MAX_BATCH);
            let mut acks = Vec::new();
            while let Some(first) = rx.recv().await {
                let push = |m: Msg, batch: &mut Vec<QueryEvent>, acks: &mut Vec<oneshot::Sender<()>>| match m {
                    Msg::Event(e) => batch.push(e),
                    Msg::Flush(a) => acks.push(a),
                };
                push(first, &mut batch, &mut acks);
                while batch.len() < MAX_BATCH {
                    match rx.try_recv() {
                        Ok(m) => push(m, &mut batch, &mut acks),
                        Err(_) => break,
                    }
                }
                if !batch.is_empty() {
                    let events = std::mem::take(&mut batch);
                    if let Err(e) = db.call(move |c| write_batch(c, &events)).await {
                        tracing::warn!("falha ao gravar log de consultas: {e}");
                    }
                }
                for a in acks.drain(..) {
                    let _ = a.send(());
                }
            }
        });
        LogSender { tx, live, dropped: Arc::new(AtomicU64::new(0)) }
    }
}

fn action_str(a: Action) -> &'static str {
    match a {
        Action::Allow => "allow",
        Action::Block => "block",
    }
}

fn write_batch(c: &mut rusqlite::Connection, events: &[QueryEvent]) -> rusqlite::Result<()> {
    let tx = c.transaction()?;
    {
        let mut ins = tx.prepare_cached(
            "INSERT INTO query_log (ts_ms, client, domain, qtype, action, reason, upstream, elapsed_us, cached)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        let mut hour = tx.prepare_cached(
            "INSERT INTO hourly (hour_ts, client, total, blocked, auto_blocked) VALUES (?1, ?2, 1, ?3, ?4)
             ON CONFLICT(hour_ts, client) DO UPDATE SET total = total + 1,
               blocked = blocked + excluded.blocked, auto_blocked = auto_blocked + excluded.auto_blocked",
        )?;
        for e in events {
            let client = e.client.to_string();
            let reason = serde_json::to_string(&e.reason).unwrap_or_else(|_| "{}".into());
            ins.execute(params![
                e.ts_ms,
                client,
                e.domain,
                e.qtype,
                action_str(e.action),
                reason,
                e.upstream,
                e.elapsed_us,
                e.cached
            ])?;
            let blocked = e.action == Action::Block;
            let auto = blocked && matches!(e.reason, Reason::Auto { .. });
            hour.execute(params![e.ts_ms - e.ts_ms.rem_euclid(HOUR_MS), client, blocked as i64, auto as i64])?;
        }
    }
    tx.commit()
}

/// Deletes query_log older than `retention_days` and hourly older than 365 days. Returns query_log rows deleted.
pub async fn run_retention(db: &Db, retention_days: u32, now_ms: i64) -> anyhow::Result<usize> {
    let cutoff = now_ms - retention_days as i64 * DAY_MS;
    let hourly_cutoff = now_ms - 365 * DAY_MS;
    db.call(move |c| {
        let n = c.execute("DELETE FROM query_log WHERE ts_ms < ?1", [cutoff])?;
        c.execute("DELETE FROM hourly WHERE hour_ts < ?1", [hourly_cutoff])?;
        Ok(n)
    })
    .await
}

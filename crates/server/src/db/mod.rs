//! SQLite storage. One connection behind a mutex; async access via spawn_blocking.

pub mod querylog;
pub mod repo;

use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::Connection;

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE lists (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    rule_count INTEGER NOT NULL DEFAULT 0,
    last_updated INTEGER,
    last_error TEXT
);
CREATE TABLE rules (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('block','allow')),
    domain TEXT NOT NULL,
    created INTEGER NOT NULL,
    UNIQUE (kind, domain)
);
CREATE TABLE upstreams (
    position INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    addr TEXT NOT NULL
);
CREATE TABLE clients (ip TEXT PRIMARY KEY, name TEXT);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE users (username TEXT PRIMARY KEY, pw_hash TEXT NOT NULL);
CREATE TABLE sessions (token TEXT PRIMARY KEY, username TEXT NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE query_log (
    ts_ms INTEGER NOT NULL,
    client TEXT NOT NULL,
    domain TEXT NOT NULL,
    qtype INTEGER NOT NULL,
    action TEXT NOT NULL,
    reason TEXT NOT NULL,
    upstream TEXT,
    elapsed_us INTEGER NOT NULL,
    cached INTEGER NOT NULL
);
CREATE INDEX query_log_ts ON query_log (ts_ms);
CREATE INDEX query_log_client_ts ON query_log (client, ts_ms);
CREATE TABLE hourly (
    hour_ts INTEGER NOT NULL,
    client TEXT NOT NULL,
    total INTEGER NOT NULL DEFAULT 0,
    blocked INTEGER NOT NULL DEFAULT 0,
    auto_blocked INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (hour_ts, client)
);
INSERT INTO upstreams (position, name, kind, addr) VALUES
    (0, 'Cloudflare Malware', 'udp', '1.1.1.2:53'),
    (1, 'Cloudflare Malware', 'udp', '1.0.0.2:53'),
    (2, 'Cloudflare', 'udp', '1.1.1.1:53');
INSERT INTO lists (name, url, enabled) VALUES
    ('AdGuard DNS filter', 'https://adguardteam.github.io/AdGuardSDNSFilter/Filters/filter.txt', 1),
    ('OISD small', 'https://small.oisd.nl/', 1),
    ('StevenBlack hosts', 'https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts', 0);
"#, r#"
-- 2: HaGeZi Pro, HaGeZi Pop-up Ads and ph00lt0 join the defaults (skipped if already added).
INSERT INTO lists (name, url, enabled)
SELECT v.name, v.url, 1 FROM (
    SELECT 'HaGeZi Pro' AS name, 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.txt' AS url
    UNION ALL SELECT 'HaGeZi Pop-up Ads', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/popupads.txt'
    UNION ALL SELECT 'ph00lt0 blocklist', 'https://raw.githubusercontent.com/ph00lt0/blocklist/master/blocklist.txt'
) AS v
WHERE NOT EXISTS (SELECT 1 FROM lists l WHERE l.url = v.url);
"#, r#"
-- 3: reserved. The Tor branch (2026-12-21-tor-dhcp) created its tables here; kept so a
-- database that went through it and one that did not end up at the same version.
"#, r#"
-- 4: devices removed from the Aparelhos list; they come back once they use DNS in a later hour.
CREATE TABLE IF NOT EXISTS client_hidden (ip TEXT PRIMARY KEY, since_ms INTEGER NOT NULL);
"#, r#"
-- 5: default upstreams go from plain UDP to DoH, so the ISP no longer sees the DNS queries.
-- Only when they are still exactly the old defaults: a list the user chose is kept.
UPDATE upstreams SET
    kind = 'doh',
    name = CASE addr WHEN '1.1.1.1:53' THEN 'Cloudflare (DoH)' ELSE 'Cloudflare Malware (DoH)' END,
    addr = CASE addr
        WHEN '1.1.1.2:53' THEN 'https://security.cloudflare-dns.com/dns-query@1.1.1.2'
        WHEN '1.0.0.2:53' THEN 'https://security.cloudflare-dns.com/dns-query@1.0.0.2'
        ELSE 'https://cloudflare-dns.com/dns-query@1.1.1.1' END
WHERE (SELECT group_concat(kind || ' ' || addr, ',') FROM (SELECT kind, addr FROM upstreams ORDER BY position))
    = 'udp 1.1.1.2:53,udp 1.0.0.2:53,udp 1.1.1.1:53';
"#, r#"
-- 6: OpenAI verdicts (block or release), one per domain, kept until cleared.
CREATE TABLE IF NOT EXISTS ai_verdicts (
    domain TEXT PRIMARY KEY,
    block INTEGER NOT NULL,
    category TEXT NOT NULL,
    reason TEXT NOT NULL,
    source TEXT NOT NULL,
    model TEXT NOT NULL,
    ts_ms INTEGER NOT NULL
);
"#, r#"
-- 7: the default list keeps only the two Cloudflare Malware servers; plain Cloudflare (1.1.1.1)
-- does not filter malware. Only when the list is still exactly the default: a list the user made is kept.
DELETE FROM upstreams WHERE addr = 'https://cloudflare-dns.com/dns-query@1.1.1.1'
AND (SELECT group_concat(kind || ' ' || addr, ',') FROM (SELECT kind, addr FROM upstreams ORDER BY position))
    = 'doh https://security.cloudflare-dns.com/dns-query@1.1.1.2,doh https://security.cloudflare-dns.com/dns-query@1.0.0.2,doh https://cloudflare-dns.com/dns-query@1.1.1.1';
"#, r#"
-- 8: devices by MAC. `key` is where the device's name and rules live: its IP, or "mac:<mac>" while away.
CREATE TABLE IF NOT EXISTS client_macs (mac TEXT PRIMARY KEY, key TEXT NOT NULL, hostname TEXT, tried_ms INTEGER NOT NULL DEFAULT 0);
"#, r#"
-- 9: new default lists, in a fixed order. OISD small and StevenBlack leave; the others get the new
-- names; the bypass, native-tracker and NSFW lists join (only bypass starts on). A list already
-- there keeps its on/off; lists the user added go after the defaults, in the order they were added.
-- The table is rebuilt (same ids, so the downloaded files still match) to add `position`
-- in a way that can run again on a database that already has it.
CREATE TABLE lists_v9 (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    rule_count INTEGER NOT NULL DEFAULT 0,
    last_updated INTEGER,
    last_error TEXT,
    position INTEGER NOT NULL DEFAULT 1000
);
INSERT INTO lists_v9 (id, name, url, enabled, rule_count, last_updated, last_error)
    SELECT id, name, url, enabled, rule_count, last_updated, last_error FROM lists;
DROP TABLE lists;
ALTER TABLE lists_v9 RENAME TO lists;
DELETE FROM lists WHERE url IN ('https://small.oisd.nl/', 'https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts');
CREATE TEMP TABLE new_defaults (position INTEGER, name TEXT, url TEXT, enabled INTEGER);
INSERT INTO new_defaults VALUES
    (1, 'AdGuard DNS filter', 'https://adguardteam.github.io/AdGuardSDNSFilter/Filters/filter.txt', 1),
    (2, 'HaGeZi Pro', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.txt', 1),
    (3, 'HaGeZi Blocklist', 'https://raw.githubusercontent.com/ph00lt0/blocklist/master/blocklist.txt', 1),
    (4, 'HaGeZi Popupads', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/popupads.txt', 1),
    (5, 'HaGeZi Bypass (Impede que burlem DNS!)', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/doh-vpn-proxy-bypass.txt', 1),
    (6, 'HaGeZi Rastreadores Windows', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/native.winoffice.txt', 0),
    (7, 'HaGeZi Rastreadores Amazon', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/native.amazon.txt', 0),
    (8, 'HaGeZi Rastreadores Apple', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/native.apple.txt', 0),
    (9, 'HaGeZi NSFW (Conteúdo Adulto)', 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/nsfw.txt', 0);
UPDATE lists SET
    name = (SELECT d.name FROM new_defaults d WHERE d.url = lists.url),
    position = (SELECT d.position FROM new_defaults d WHERE d.url = lists.url)
WHERE url IN (SELECT url FROM new_defaults);
INSERT INTO lists (name, url, enabled, position)
SELECT d.name, d.url, d.enabled, d.position FROM new_defaults d
WHERE NOT EXISTS (SELECT 1 FROM lists l WHERE l.url = d.url)
ORDER BY d.position;
DROP TABLE new_defaults;
"#, r#"
-- 10: the ph00lt0 list keeps its author's name and moves above HaGeZi Pro.
UPDATE lists SET name = 'ph00lt0 Blocklist', position = 2
WHERE url = 'https://raw.githubusercontent.com/ph00lt0/blocklist/master/blocklist.txt';
UPDATE lists SET position = 3
WHERE url = 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.txt';
"#, r#"
-- 11: tokens each request to the AI used, to show what it cost.
CREATE TABLE IF NOT EXISTS ai_usage (
    id INTEGER PRIMARY KEY,
    ts_ms INTEGER NOT NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER NOT NULL,
    cached_tokens INTEGER NOT NULL,
    output_tokens INTEGER NOT NULL
);
"#, r#"
-- 12: installs that already exist stay in Portuguese; new ones choose on the first access
INSERT INTO settings (key, value)
SELECT 'language', '"pt"'
WHERE EXISTS (SELECT 1 FROM users) AND NOT EXISTS (SELECT 1 FROM settings WHERE key = 'language');
"#, r#"
-- 13: lists count their domains in the order they were turned on (Listas page, "em uso").
-- HaGeZi Pro goes to the top. A new install (no account yet) starts with only HaGeZi Pro on;
-- an install that exists keeps its lists as they are, already on in the order of the table.
CREATE TABLE IF NOT EXISTS list_enabled_at (id INTEGER PRIMARY KEY, ts INTEGER NOT NULL);
UPDATE lists SET position = 0 WHERE url = 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.txt';
UPDATE lists SET enabled = (url = 'https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.txt')
WHERE NOT EXISTS (SELECT 1 FROM users);
INSERT OR IGNORE INTO list_enabled_at (id, ts) SELECT id, position FROM lists WHERE enabled = 1;
"#];

impl Db {
    pub async fn open(path: &Path) -> anyhow::Result<Db> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(Db { conn: Arc::new(Mutex::new(conn)) })
    }

    /// Run a closure on the connection in a blocking thread.
    pub async fn call<F, R>(&self, f: F) -> anyhow::Result<R>
    where
        F: FnOnce(&mut Connection) -> rusqlite::Result<R> + Send + 'static,
        R: Send + 'static,
    {
        let conn = self.conn.clone();
        let r = tokio::task::spawn_blocking(move || {
            let mut c = conn.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut c)
        })
        .await??;
        Ok(r)
    }

    /// Raw handle (tests and maintenance only).
    pub fn raw(&self) -> Arc<Mutex<Connection>> {
        self.conn.clone()
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

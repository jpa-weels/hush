use std::net::IpAddr;
use std::time::{Duration, Instant};

use addns::config::Config;
use addns::db::querylog::{run_retention, LogWriter, QueryEvent};
use addns::db::repo::{RepoError, RuleKind};
use addns::db::Db;
use addns_core::engine::{Action, Reason};

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn ev(ts_ms: i64, blocked: bool) -> QueryEvent {
    QueryEvent {
        ts_ms,
        client: "192.168.0.10".parse::<IpAddr>().unwrap(),
        domain: "example.com".into(),
        qtype: 1,
        action: if blocked { Action::Block } else { Action::Allow },
        reason: if blocked { Reason::ManualBlock } else { Reason::None },
        upstream: None,
        elapsed_us: 10,
        cached: false,
    }
}

async fn open() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("addns.db")).await.unwrap();
    (dir, db)
}

#[test]
fn config_defaults_when_missing() {
    let c = Config::load(std::path::Path::new("does-not-exist.toml")).unwrap();
    assert_eq!(c.http_listen.to_string(), "0.0.0.0:3000");
    assert_eq!(c.dns_listen.len(), 2);
    assert_eq!(c.dns_listen[0].port(), 53);
}

#[tokio::test]
async fn migrations_and_seed() {
    let (_d, db) = open().await;
    let ups: Vec<_> = db.upstreams_all().await.unwrap().into_iter().map(|u| (u.name, u.kind, u.addr)).collect();
    assert_eq!(ups, doh_defaults());
    let lists: Vec<_> = db.lists_all().await.unwrap().into_iter().map(|l| (l.name, l.url, l.enabled)).collect();
    let want: Vec<(String, String, bool)> = DEFAULT_LISTS.iter().map(|(n, u, e)| (n.to_string(), u.to_string(), *e)).collect();
    assert_eq!(lists, want);
}

const HZ: &str = "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/";
const DEFAULT_LISTS: &[(&str, &str, bool)] = &[
    ("HaGeZi Pro", PRO, true),
    ("AdGuard DNS filter", "https://adguardteam.github.io/AdGuardSDNSFilter/Filters/filter.txt", false),
    ("ph00lt0 Blocklist", PH00LT0, false),
    ("HaGeZi Popupads", POPUP, false),
    ("HaGeZi Bypass (Impede que burlem DNS!)", "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/doh-vpn-proxy-bypass.txt", false),
    ("HaGeZi Rastreadores Windows", "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/native.winoffice.txt", false),
    ("HaGeZi Rastreadores Amazon", "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/native.amazon.txt", false),
    ("HaGeZi Rastreadores Apple", "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/native.apple.txt", false),
    ("HaGeZi NSFW (Conteúdo Adulto)", "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/nsfw.txt", false),
];

#[tokio::test]
async fn existing_install_gets_new_default_lists_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("addns.db");
    {
        // A version-8 database: the old six defaults, Pop-up Ads turned off by the user,
        // a list the user added, and the NSFW list already turned on from Categorias.
        let db = Db::open(&p).await.unwrap();
        let raw = db.raw();
        let c = raw.lock().unwrap();
        c.execute_batch(&format!(
            "DROP TABLE lists;
             CREATE TABLE lists (id INTEGER PRIMARY KEY, name TEXT NOT NULL, url TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1,
                 rule_count INTEGER NOT NULL DEFAULT 0, last_updated INTEGER, last_error TEXT);
             INSERT INTO lists (name, url, enabled) VALUES
                 ('AdGuard DNS filter', 'https://adguardteam.github.io/AdGuardSDNSFilter/Filters/filter.txt', 1),
                 ('OISD small', 'https://small.oisd.nl/', 1),
                 ('StevenBlack hosts', 'https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts', 0),
                 ('Minha lista', 'http://example.com/minha.txt', 1),
                 ('HaGeZi Pro', '{PRO}', 1),
                 ('HaGeZi Pop-up Ads', '{POPUP}', 0),
                 ('ph00lt0 blocklist', '{PH00LT0}', 1),
                 ('HaGeZi NSFW (conteúdo adulto)', '{HZ}nsfw.txt', 1);
             INSERT INTO users (username, pw_hash) VALUES ('admin', 'x');
             PRAGMA user_version = 8;"
        ))
        .unwrap();
    }
    let db = Db::open(&p).await.unwrap();
    let lists: Vec<_> = db.lists_all().await.unwrap().into_iter().map(|l| (l.name, l.url, l.enabled)).collect();
    let mut want: Vec<(String, String, bool)> = DEFAULT_LISTS.iter().map(|(n, u, e)| (n.to_string(), u.to_string(), *e)).collect();
    // a list the user already had keeps its on/off; a default that joins comes as it did then
    for (i, on) in [true, true, true, false, true, false, false, false, true].into_iter().enumerate() {
        want[i].2 = on;
    }
    want.push(("Minha lista".into(), "http://example.com/minha.txt".into(), true));
    assert_eq!(lists, want, "OISD e StevenBlack saem, as novas entram na ordem e a do usuário vai para o fim");

    // a list added later goes after everything
    db.list_insert("Outra", "http://example.com/outra.txt").await.unwrap();
    assert_eq!(db.lists_all().await.unwrap().last().unwrap().name, "Outra");
}

const PRO: &str = "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/pro.txt";
const POPUP: &str = "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/popupads.txt";
const PH00LT0: &str = "https://raw.githubusercontent.com/ph00lt0/blocklist/master/blocklist.txt";

#[tokio::test]
async fn existing_install_gets_new_lists_once() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("addns.db");
    {
        // Simulate a database from the first version that already added HaGeZi Pro by hand.
        let db = Db::open(&p).await.unwrap();
        let raw = db.raw();
        let c = raw.lock().unwrap();
        c.execute_batch("DELETE FROM lists WHERE id > 3; INSERT INTO users (username, pw_hash) VALUES ('admin', 'x'); PRAGMA user_version = 1;").unwrap();
        c.execute("INSERT INTO lists (name, url, enabled) VALUES ('minha', ?1, 0)", [PRO]).unwrap();
    }
    let db = Db::open(&p).await.unwrap();
    let lists = db.lists_all().await.unwrap();
    assert_eq!(lists.len(), 9);
    let pro: Vec<_> = lists.iter().filter(|l| l.url == PRO).collect();
    assert_eq!(pro.len(), 1);
    assert!(!pro[0].enabled, "não mexe numa lista que o usuário já tinha");
    assert!(lists.iter().any(|l| l.url == POPUP && l.enabled));
}

#[tokio::test]
async fn reopen_does_not_reseed() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("addns.db");
    drop(Db::open(&p).await.unwrap());
    let db = Db::open(&p).await.unwrap();
    assert_eq!(db.lists_all().await.unwrap().len(), DEFAULT_LISTS.len());
}

#[tokio::test]
async fn duplicate_rule_rejected() {
    let (_d, db) = open().await;
    db.rule_add(RuleKind::Block, "ads.x.com").await.unwrap();
    let e = db.rule_add(RuleKind::Block, "ads.x.com").await.unwrap_err();
    assert!(matches!(e, RepoError::Duplicate));
    assert_eq!(db.rules_all().await.unwrap().len(), 1);
}

#[tokio::test]
async fn log_batches_and_hourly() {
    let (_d, db) = open().await;
    let log = LogWriter::spawn(db.clone(), 50_000);
    let t = now_ms();
    for i in 0..2500 {
        log.send(ev(t, i < 2));
    }
    log.flush().await;
    let (total, hourly_total, hourly_blocked) = db
        .call(|c| {
            let total: i64 = c.query_row("SELECT COUNT(*) FROM query_log", [], |r| r.get(0))?;
            let (ht, hb): (i64, i64) = c.query_row("SELECT SUM(total), SUM(blocked) FROM hourly", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok((total, ht, hb))
        })
        .await
        .unwrap();
    assert_eq!((total, hourly_total, hourly_blocked), (2500, 2500, 2));
}

#[tokio::test]
async fn full_channel_drops_not_blocks() {
    let (_d, db) = open().await;
    let raw = db.raw();
    let guard = raw.lock().unwrap(); // writer cannot reach SQLite
    let log = LogWriter::spawn(db.clone(), 10);
    let start = Instant::now();
    for _ in 0..100 {
        log.send(ev(now_ms(), false));
    }
    assert!(start.elapsed() < Duration::from_millis(50));
    assert!(log.dropped() >= 80, "dropped {}", log.dropped());
    drop(guard);
}

#[tokio::test]
async fn retention_deletes_old() {
    let (_d, db) = open().await;
    let log = LogWriter::spawn(db.clone(), 100);
    let now = now_ms();
    log.send(ev(now - 31 * 86_400_000, false));
    log.send(ev(now, false));
    log.flush().await;
    let deleted = run_retention(&db, 30, now).await.unwrap();
    assert_eq!(deleted, 1);
}

#[tokio::test]
async fn subscribers_get_events() {
    let (_d, db) = open().await;
    let log = LogWriter::spawn(db.clone(), 100);
    let mut rx = log.subscribe();
    log.send(ev(now_ms(), true));
    let got = tokio::time::timeout(Duration::from_secs(1), rx.recv()).await.unwrap().unwrap();
    assert_eq!(got.action, Action::Block);
}

/// A database that went through the Tor branch stopped at version 3 (its Tor tables) or 4.
/// Opening it here must still end with the client_hidden table, and keep working.
#[tokio::test]
async fn database_from_tor_branch_still_gets_client_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("addns.db");
    drop(Db::open(&path).await.unwrap());
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "DROP TABLE client_hidden;
             CREATE TABLE dhcp_leases (mac TEXT PRIMARY KEY, ip TEXT NOT NULL UNIQUE, hostname TEXT, expires INTEGER NOT NULL);
             CREATE TABLE tor_devices (mac TEXT PRIMARY KEY);
             PRAGMA user_version = 3;",
        )
        .unwrap();
    }
    let db = Db::open(&path).await.unwrap();
    db.client_hide("192.168.0.6").await.unwrap();
    let v: i64 = db.call(|c| c.query_row("PRAGMA user_version", [], |r| r.get(0))).await.unwrap();
    assert_eq!(v, 13, "chega à última versão");
}

fn doh_defaults() -> Vec<(String, addns::upstream::UpstreamKind, String)> {
    use addns::upstream::UpstreamKind::Doh;
    vec![
        ("Cloudflare Malware (DoH)".to_string(), Doh, "https://security.cloudflare-dns.com/dns-query@1.1.1.2".to_string()),
        ("Cloudflare Malware (DoH)".to_string(), Doh, "https://security.cloudflare-dns.com/dns-query@1.0.0.2".to_string()),
    ]
}

fn cfg(name: &str, kind: addns::upstream::UpstreamKind, addr: &str) -> addns::upstream::UpstreamConfig {
    addns::upstream::UpstreamConfig { name: name.into(), kind, addr: addr.into() }
}

/// Reopens a database as if it were at `version`, to run the later migrations again.
async fn reopen_at(dir: &tempfile::TempDir, db: Db, version: i64) -> Db {
    db.call(move |c| c.pragma_update(None, "user_version", version)).await.unwrap();
    drop(db);
    Db::open(&dir.path().join("addns.db")).await.unwrap()
}

#[tokio::test]
async fn old_udp_defaults_become_doh() {
    use addns::upstream::UpstreamKind::Udp;
    let (dir, db) = open().await;
    db.upstreams_replace(vec![
        cfg("Cloudflare Malware", Udp, "1.1.1.2:53"),
        cfg("Cloudflare Malware", Udp, "1.0.0.2:53"),
        cfg("Cloudflare", Udp, "1.1.1.1:53"),
    ])
    .await
    .unwrap();
    let db = reopen_at(&dir, db, 4).await;
    let ups: Vec<_> = db.upstreams_all().await.unwrap().into_iter().map(|u| (u.name, u.kind, u.addr)).collect();
    assert_eq!(ups, doh_defaults());
}

#[tokio::test]
async fn upstreams_chosen_by_the_user_are_kept() {
    use addns::upstream::UpstreamKind::Udp;
    let (dir, db) = open().await;
    db.upstreams_replace(vec![cfg("Cloudflare Malware", Udp, "1.1.1.2:53"), cfg("Quad9", Udp, "9.9.9.9:53")]).await.unwrap();
    let db = reopen_at(&dir, db, 4).await;
    let ups: Vec<_> = db.upstreams_all().await.unwrap().into_iter().map(|u| u.addr).collect();
    assert_eq!(ups, vec!["1.1.1.2:53", "9.9.9.9:53"]);
}

#[tokio::test]
async fn plain_cloudflare_leaves_the_default_list_but_stays_in_a_list_the_user_made() {
    use addns::upstream::UpstreamKind::Doh;
    let (dir, db) = open().await;
    db.upstreams_replace(vec![
        cfg("Cloudflare Malware (DoH)", Doh, "https://security.cloudflare-dns.com/dns-query@1.1.1.2"),
        cfg("Cloudflare Malware (DoH)", Doh, "https://security.cloudflare-dns.com/dns-query@1.0.0.2"),
        cfg("Cloudflare (DoH)", Doh, "https://cloudflare-dns.com/dns-query@1.1.1.1"),
    ])
    .await
    .unwrap();
    let db = reopen_at(&dir, db, 6).await;
    let ups: Vec<_> = db.upstreams_all().await.unwrap().into_iter().map(|u| (u.name, u.kind, u.addr)).collect();
    assert_eq!(ups, doh_defaults());

    db.upstreams_replace(vec![cfg("Quad9 (DoH)", Doh, "https://dns.quad9.net/dns-query@9.9.9.9"), cfg("Cloudflare (DoH)", Doh, "https://cloudflare-dns.com/dns-query@1.1.1.1")]).await.unwrap();
    let db = reopen_at(&dir, db, 6).await;
    assert_eq!(db.upstreams_all().await.unwrap().len(), 2, "uma lista montada pelo usuário fica como está");
}

#[tokio::test]
async fn an_existing_install_stays_in_portuguese() {
    let (dir, db) = open().await;
    db.call(|c| c.execute("INSERT INTO users (username, pw_hash) VALUES ('admin', 'x')", [])).await.unwrap();
    db.call(|c| c.execute("DELETE FROM settings WHERE key = 'language'", [])).await.unwrap();
    let db = reopen_at(&dir, db, 11).await;
    assert_eq!(db.setting_get::<String>("language").await.unwrap().as_deref(), Some("pt"));
}

#[tokio::test]
async fn a_new_install_gets_no_language() {
    let (_dir, db) = open().await;
    assert_eq!(db.setting_get::<String>("language").await.unwrap(), None);
}

#[tokio::test]
async fn an_existing_install_keeps_its_lists_on_and_gets_pro_first() {
    let (dir, db) = open().await;
    db.call(|c| c.execute_batch("INSERT INTO users (username, pw_hash) VALUES ('admin', 'x'); UPDATE lists SET enabled = 1 WHERE url NOT LIKE '%nsfw%' AND url NOT LIKE '%native.%';")).await.unwrap();
    let db = reopen_at(&dir, db, 12).await;
    let lists = db.lists_all().await.unwrap();
    assert_eq!(lists[0].url, PRO, "o HaGeZi Pro vai para o topo");
    let on: Vec<_> = lists.iter().filter(|l| l.enabled).map(|l| l.url.as_str()).collect();
    assert_eq!(on.len(), 5, "nenhuma lista ligada é desligada");
    let order = db.lists_enabled_order().await.unwrap();
    assert_eq!(order.first(), Some(&lists[0].id), "o Pro conta primeiro");
    assert_eq!(order, lists.iter().filter(|l| l.enabled).map(|l| l.id).collect::<Vec<_>>(), "as já ligadas seguem a ordem da tabela");
}

#[tokio::test]
async fn lists_count_in_the_order_they_were_turned_on() {
    let (_d, db) = open().await;
    let lists = db.lists_all().await.unwrap();
    let (pro, adguard, ph) = (lists[0].id, lists[1].id, lists[2].id);
    db.list_set_enabled(ph, true).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    db.list_set_enabled(adguard, true).await.unwrap();
    assert_eq!(db.lists_enabled_order().await.unwrap(), vec![pro, ph, adguard]);
    // turning on again what is already on keeps its place (backup restore does this)
    db.list_set_enabled(ph, true).await.unwrap();
    assert_eq!(db.lists_enabled_order().await.unwrap(), vec![pro, ph, adguard]);
    // off and on again goes to the end
    db.list_set_enabled(pro, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    db.list_set_enabled(pro, true).await.unwrap();
    assert_eq!(db.lists_enabled_order().await.unwrap(), vec![ph, adguard, pro]);
    let added = db.list_insert("Minha", "http://example.com/m.txt").await.unwrap();
    assert_eq!(db.lists_enabled_order().await.unwrap().last(), Some(&added), "lista nova entra ligada, por último");
}

//! Aparelhos pelo MAC. A tabela ARP do servidor diz qual MAC está em cada IP; quando
//! um aparelho conhecido aparece com outro IP, o nome, os perfis e os horários vão
//! junto. Um aparelho fora da rede cujo IP foi dado a outro fica guardado como
//! "mac:<mac>" até voltar. Também tenta descobrir o nome do aparelho na rede.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use hickory_proto::op::{Message, Query};
use hickory_proto::rr::{Name, RData, RecordType};
use rusqlite::{params, OptionalExtension, Transaction};

use crate::categories::{Group, Schedule, GROUP_PREFIX};
use crate::db::now_ms;
use crate::state::AppState;

pub const MAC_PREFIX: &str = "mac:";
const SCAN_EVERY: Duration = Duration::from_secs(60);
const ACTIVE_MS: i64 = 86_400_000;
const NAME_RETRY_MS: i64 = 6 * 3_600_000;
const NAMES_PER_SCAN: usize = 8;
const ASK_TIMEOUT: Duration = Duration::from_millis(800);

/// "AA-BB-CC-1-2-3" or "aa:bb:cc:01:02:03" -> "aa:bb:cc:01:02:03". Empty, broadcast and multicast are refused.
pub fn normalize_mac(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.trim().split([':', '-']).collect();
    if parts.len() != 6 {
        return None;
    }
    let mut b = [0u8; 6];
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || p.len() > 2 {
            return None;
        }
        b[i] = u8::from_str_radix(p, 16).ok()?;
    }
    if b == [0; 6] || b[0] & 1 == 1 {
        return None;
    }
    Some(b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(":"))
}

/// A device reference: an IP, or "mac:<mac>" for a device that is away.
pub fn valid_key(k: &str) -> bool {
    k.parse::<IpAddr>().is_ok() || k.strip_prefix(MAC_PREFIX).is_some_and(|m| normalize_mac(m).as_deref() == Some(m))
}

/// Linux /proc/net/arp; only complete entries (flag 0x2).
pub fn parse_proc_arp(text: &str) -> Vec<(IpAddr, String)> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let flags = u32::from_str_radix(f.get(2)?.trim_start_matches("0x"), 16).ok()?;
            if flags & 0x2 == 0 {
                return None;
            }
            Some((f.first()?.parse().ok()?, normalize_mac(f.get(3)?)?))
        })
        .collect()
}

/// Windows `arp -a`: lines that start with an IP followed by a MAC.
pub fn parse_arp_a(text: &str) -> Vec<(IpAddr, String)> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let ip = f.next()?.parse().ok()?;
            Some((ip, normalize_mac(f.next()?)?))
        })
        .collect()
}

/// Drops a MAC seen on several IPs (a router in between) and an IP seen with several MACs.
pub fn unambiguous(snap: Vec<(IpAddr, String)>) -> Vec<(IpAddr, String)> {
    let mut snap = snap;
    snap.sort();
    snap.dedup();
    let mut macs: HashMap<String, usize> = HashMap::new();
    let mut ips: HashMap<IpAddr, usize> = HashMap::new();
    for (ip, mac) in &snap {
        *macs.entry(mac.clone()).or_default() += 1;
        *ips.entry(*ip).or_default() += 1;
    }
    snap.into_iter().filter(|(ip, mac)| macs[mac] == 1 && ips[ip] == 1).collect()
}

/// What changes after a look at the network.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Old reference -> new one. None: what was there belongs to nobody we know and is dropped.
    pub moves: HashMap<String, Option<String>>,
    /// MAC -> where its name, profiles and schedules live now.
    pub bindings: HashMap<String, String>,
}

/// `bindings`: MAC -> current reference. `has_data`: references that carry a name, profile or schedule.
pub fn plan(bindings: &HashMap<String, String>, snap: &[(IpAddr, String)], has_data: &HashSet<String>) -> Plan {
    let mut out = Plan { moves: HashMap::new(), bindings: bindings.clone() };
    let owner: HashMap<&str, &str> = bindings.iter().map(|(m, k)| (k.as_str(), m.as_str())).collect();
    let present: HashSet<&str> = snap.iter().map(|(_, m)| m.as_str()).collect();
    for (ip, mac) in snap {
        let ip = ip.to_string();
        let old = bindings.get(mac);
        if old == Some(&ip) {
            continue;
        }
        if let Some(old) = old {
            out.moves.insert(old.clone(), Some(ip.clone()));
        }
        out.bindings.insert(mac.clone(), ip.clone());
        match owner.get(ip.as_str()) {
            // The IP belonged to another device. If it is on the network it moves on its own;
            // if not, its things wait under its MAC.
            Some(&other) if other != mac => {
                if !present.contains(other) {
                    let parked = format!("{MAC_PREFIX}{other}");
                    out.moves.insert(ip.clone(), Some(parked.clone()));
                    out.bindings.insert(other.to_string(), parked);
                }
            }
            Some(_) => {}
            // Nobody known had it. A device seen for the first time keeps what is on its IP
            // (it was named before the MAC was known); one that brings its own things replaces it.
            None => {
                if old.is_some() && has_data.contains(&ip) {
                    out.moves.insert(ip.clone(), None);
                }
            }
        }
    }
    out
}

fn moved(k: &str, moves: &HashMap<String, Option<String>>) -> Option<String> {
    match moves.get(k) {
        Some(n) => n.clone(),
        None => Some(k.to_string()),
    }
}

fn json_err(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

fn setting<T: serde::de::DeserializeOwned + Default>(tx: &Transaction, key: &str) -> rusqlite::Result<T> {
    let raw: Option<String> = tx.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?;
    raw.map(|s| serde_json::from_str(&s).map_err(json_err)).transpose().map(Option::unwrap_or_default)
}

fn set_setting<T: serde::Serialize>(tx: &Transaction, key: &str, v: &T) -> rusqlite::Result<()> {
    let s = serde_json::to_string(v).map_err(json_err)?;
    tx.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, s])?;
    Ok(())
}

fn rewrite_table(tx: &Transaction, table: &str, col: &str, moves: &HashMap<String, Option<String>>) -> rusqlite::Result<()> {
    let rows: Vec<(String, rusqlite::types::Value)> = {
        let mut st = tx.prepare(&format!("SELECT ip, {col} FROM {table}"))?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    tx.execute(&format!("DELETE FROM {table}"), [])?;
    for (k, v) in rows {
        if let Some(k) = moved(&k, moves) {
            tx.execute(&format!("INSERT OR REPLACE INTO {table} (ip, {col}) VALUES (?1, ?2)"), params![k, v])?;
        }
    }
    Ok(())
}

fn rewrite_devices(devices: &[String], moves: &HashMap<String, Option<String>>) -> Vec<String> {
    let mut out: Vec<String> = devices.iter().filter_map(|d| if d.starts_with(GROUP_PREFIX) { Some(d.clone()) } else { moved(d, moves) }).collect();
    out.sort();
    out.dedup();
    out
}

/// References that carry something: a name, a hidden mark, a profile or a schedule.
async fn references(state: &AppState) -> anyhow::Result<HashSet<String>> {
    let mut keys: HashSet<String> = state
        .db
        .call(|c| {
            let mut st = c.prepare("SELECT ip FROM clients UNION SELECT ip FROM client_hidden")?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect()
        })
        .await?;
    for g in crate::categories::groups(state).await? {
        keys.extend(g.devices);
    }
    for s in crate::categories::schedules(state).await? {
        keys.extend(s.devices.into_iter().filter(|d| !d.starts_with(GROUP_PREFIX)));
    }
    Ok(keys)
}

pub async fn bindings(state: &AppState) -> anyhow::Result<HashMap<String, String>> {
    state
        .db
        .call(|c| {
            let mut st = c.prepare("SELECT mac, key FROM client_macs")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        })
        .await
}

/// Applies one look at the network (IP, MAC). Returns whether names or rules moved.
pub async fn sync_with(state: &AppState, snap: Vec<(IpAddr, String)>) -> anyhow::Result<bool> {
    let snap = unambiguous(snap);
    let before = bindings(state).await?;
    let p = plan(&before, &snap, &references(state).await?);
    if p.moves.is_empty() && p.bindings == before {
        return Ok(false);
    }
    let moved_any = !p.moves.is_empty();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            if !p.moves.is_empty() {
                rewrite_table(&tx, "clients", "name", &p.moves)?;
                rewrite_table(&tx, "client_hidden", "since_ms", &p.moves)?;
                let groups: Vec<Group> = setting(&tx, "groups")?;
                let groups: Vec<Group> = groups.into_iter().map(|g| Group { devices: rewrite_devices(&g.devices, &p.moves), ..g }).collect();
                set_setting(&tx, "groups", &groups)?;
                let schedules: Vec<Schedule> = setting(&tx, "schedules")?;
                let schedules: Vec<Schedule> = schedules
                    .into_iter()
                    .filter_map(|s| {
                        let named = !s.devices.is_empty();
                        let devices = rewrite_devices(&s.devices, &p.moves);
                        // A rule for devices that are all gone must not turn into a rule for everyone.
                        (!(named && devices.is_empty())).then_some(Schedule { devices, ..s })
                    })
                    .collect();
                set_setting(&tx, "schedules", &schedules)?;
            }
            for (mac, key) in &p.bindings {
                tx.execute(
                    "INSERT INTO client_macs (mac, key) VALUES (?1, ?2) ON CONFLICT(mac) DO UPDATE SET key = excluded.key",
                    params![mac, key],
                )?;
            }
            tx.commit()
        })
        .await?;
    if moved_any {
        crate::updater::rebuild_engine(state).await?;
    }
    Ok(moved_any)
}

/// Stores the name found for a device. It fills an empty name; a name you gave stays.
pub async fn found_name(state: &AppState, mac: &str, name: Option<String>) -> anyhow::Result<()> {
    let mac = mac.to_string();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            tx.execute("UPDATE client_macs SET hostname = ?2, tried_ms = ?3 WHERE mac = ?1", params![mac, name, now_ms()])?;
            let key: Option<String> = tx.query_row("SELECT key FROM client_macs WHERE mac = ?1", [&mac], |r| r.get(0)).optional()?;
            if let (Some(key), Some(name)) = (key, name) {
                tx.execute(
                    "INSERT INTO clients (ip, name) VALUES (?1, ?2) ON CONFLICT(ip) DO UPDATE SET name = COALESCE(clients.name, excluded.name)",
                    params![key, name],
                )?;
            }
            tx.commit()
        })
        .await
}

/// A name as the network gives it ("Anas-iPhone.local.") -> "Anas-iPhone".
pub fn clean_name(raw: &str) -> Option<String> {
    let first = raw.trim().trim_end_matches('.').split('.').next()?.trim();
    let ok = !first.is_empty()
        && first.len() <= 63
        && first.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ')
        && !first.chars().all(|c| c.is_ascii_digit() || c == '-');
    ok.then(|| first.to_string())
}

pub fn ptr_query(ip: IpAddr) -> Vec<u8> {
    let mut m = Message::query();
    m.metadata.id = 0x4855;
    m.metadata.recursion_desired = true;
    m.add_query(Query::query(Name::from(ip), RecordType::PTR));
    m.to_vec().unwrap_or_default()
}

pub fn ptr_answer(bytes: &[u8]) -> Option<String> {
    let m = Message::from_vec(bytes).ok()?;
    m.answers.iter().find_map(|r| match &r.data {
        RData::PTR(p) => clean_name(&p.0.to_ascii()),
        _ => None,
    })
}

/// NetBIOS node status request for "*" (Windows answers with the computer name).
pub fn netbios_query() -> Vec<u8> {
    let mut p = vec![0x48, 0x55, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0x20];
    let mut name = [0u8; 16];
    name[0] = b'*';
    for b in name {
        p.push(b'A' + (b >> 4));
        p.push(b'A' + (b & 0x0f));
    }
    p.push(0);
    p.extend_from_slice(&[0, 0x21, 0, 1]);
    p
}

/// The first unique (not group) name with suffix 0x00 in a node status answer.
pub fn netbios_answer(r: &[u8]) -> Option<String> {
    let name_len = if *r.get(12)? & 0xc0 == 0xc0 { 2 } else { 34 };
    let start = 12 + name_len + 10;
    let n = *r.get(start)? as usize;
    (0..n).find_map(|i| {
        let e = r.get(start + 1 + i * 18..start + 1 + (i + 1) * 18)?;
        let unique = u16::from_be_bytes([e[16], e[17]]) & 0x8000 == 0;
        (e[15] == 0 && unique).then(|| clean_name(&String::from_utf8_lossy(&e[..15]))).flatten()
    })
}

/// Linux /proc/net/route: the default gateway.
pub fn parse_route(text: &str) -> Option<Ipv4Addr> {
    text.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.get(1) != Some(&"00000000") {
            return None;
        }
        let g = u32::from_str_radix(f.get(2)?, 16).ok()?;
        (g != 0).then(|| Ipv4Addr::from(g.to_le_bytes()))
    })
}

async fn ask(to: SocketAddr, packet: &[u8]) -> Option<Vec<u8>> {
    let sock = tokio::net::UdpSocket::bind(if to.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).await.ok()?;
    sock.send_to(packet, to).await.ok()?;
    let mut buf = vec![0u8; 1500];
    let (n, from) = tokio::time::timeout(ASK_TIMEOUT, sock.recv_from(&mut buf)).await.ok()?.ok()?;
    (from.ip() == to.ip()).then(|| {
        buf.truncate(n);
        buf
    })
}

fn gateway(dev: IpAddr) -> Option<IpAddr> {
    let IpAddr::V4(v4) = dev else { return None };
    #[cfg(target_os = "linux")]
    if let Some(g) = std::fs::read_to_string("/proc/net/route").ok().and_then(|t| parse_route(&t)) {
        return Some(IpAddr::V4(g));
    }
    let o = v4.octets();
    Some(IpAddr::V4(Ipv4Addr::new(o[0], o[1], o[2], 1)))
}

/// Asks the device itself (mDNS, then NetBIOS) and then the router for the device's name.
pub async fn lookup_name(ip: IpAddr) -> Option<String> {
    if let Some(n) = ask(SocketAddr::new(ip, 5353), &ptr_query(ip)).await.and_then(|r| ptr_answer(&r)) {
        return Some(n);
    }
    if let Some(n) = ask(SocketAddr::new(ip, 137), &netbios_query()).await.and_then(|r| netbios_answer(&r)) {
        return Some(n);
    }
    let gw = gateway(ip)?;
    ask(SocketAddr::new(gw, 53), &ptr_query(ip)).await.and_then(|r| ptr_answer(&r))
}

fn read_arp() -> Vec<(IpAddr, String)> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/net/arp").map(|t| parse_proc_arp(&t)).unwrap_or_default()
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("arp")
            .arg("-a")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| parse_arp_a(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Vec::new()
    }
}

async fn scan(state: &AppState) -> anyhow::Result<()> {
    let since = now_ms() - ACTIVE_MS;
    let active: HashSet<String> = state
        .db
        .call(move |c| {
            let mut st = c.prepare("SELECT DISTINCT client FROM hourly WHERE hour_ts >= ?1")?;
            let rows = st.query_map([since], |r| r.get::<_, String>(0))?;
            rows.collect()
        })
        .await?;
    let table = tokio::task::spawn_blocking(read_arp).await?;
    let snap: Vec<_> = table.into_iter().filter(|(ip, _)| active.contains(&ip.to_string())).collect();
    sync_with(state, snap).await?;

    let retry = now_ms() - NAME_RETRY_MS;
    let todo: Vec<(String, String)> = state
        .db
        .call(move |c| {
            let mut st = c.prepare("SELECT mac, key FROM client_macs WHERE hostname IS NULL AND tried_ms < ?1 AND key NOT LIKE 'mac:%' LIMIT ?2")?;
            let rows = st.query_map(params![retry, NAMES_PER_SCAN as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        })
        .await?;
    for (mac, key) in todo {
        let Ok(ip) = key.parse::<IpAddr>() else { continue };
        let name = lookup_name(ip).await;
        found_name(state, &mac, name).await?;
    }
    Ok(())
}

/// Looks at the network every minute.
pub fn spawn(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(SCAN_EVERY);
        loop {
            tick.tick().await;
            if let Err(e) = scan(&state).await {
                tracing::warn!("aparelhos: não consegui ler a rede: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn macs_are_normalized_and_broadcast_is_refused() {
        assert_eq!(normalize_mac("C0-25-E9-1-2-3").as_deref(), Some("c0:25:e9:01:02:03"));
        assert_eq!(normalize_mac("c0:25:e9:01:02:03").as_deref(), Some("c0:25:e9:01:02:03"));
        assert_eq!(normalize_mac("ff-ff-ff-ff-ff-ff"), None);
        assert_eq!(normalize_mac("01-00-5e-00-00-fb"), None, "multicast");
        assert_eq!(normalize_mac("00:00:00:00:00:00"), None);
        assert_eq!(normalize_mac("c0:25:e9:01:02"), None);
        assert!(valid_key("192.168.0.10"));
        assert!(valid_key("mac:c0:25:e9:01:02:03"));
        assert!(!valid_key("mac:C0-25-E9-01-02-03"));
        assert!(!valid_key("tablet"));
    }

    #[test]
    fn linux_arp_table_keeps_only_complete_entries() {
        let t = "IP address       HW type     Flags       HW address            Mask     Device\n\
                 192.168.0.10     0x1         0x2         c0:25:e9:01:02:03     *        eth0\n\
                 192.168.0.11     0x1         0x0         00:00:00:00:00:00     *        eth0\n\
                 192.168.0.12     0x1         0x6         c0:25:e9:01:02:04     *        eth0\n";
        assert_eq!(parse_proc_arp(t), vec![(ip("192.168.0.10"), "c0:25:e9:01:02:03".into()), (ip("192.168.0.12"), "c0:25:e9:01:02:04".into())]);
    }

    #[test]
    fn windows_arp_output_in_portuguese() {
        let t = "\r\nInterface: 192.168.0.5 --- 0x7\r\n  Endereço IP           Endereço físico       Tipo\r\n  192.168.0.1           c0-25-e9-11-22-33     dinâmico  \r\n  192.168.0.255         ff-ff-ff-ff-ff-ff     estático  \r\n  224.0.0.22            01-00-5e-00-00-16     estático  \r\n";
        assert_eq!(parse_arp_a(t), vec![(ip("192.168.0.1"), "c0:25:e9:11:22:33".into())]);
    }

    #[test]
    fn a_mac_on_two_ips_is_ignored() {
        let snap = vec![(ip("192.168.0.10"), "aa:00:00:00:00:01".to_string()), (ip("192.168.0.11"), "aa:00:00:00:00:01".to_string()), (ip("192.168.0.12"), "aa:00:00:00:00:02".to_string())];
        assert_eq!(unambiguous(snap), vec![(ip("192.168.0.12"), "aa:00:00:00:00:02".to_string())]);
    }

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn a_moved_device_moves_and_an_unknown_leftover_on_the_new_ip_is_dropped() {
        let b = map(&[("m1", "192.168.0.10")]);
        let data: HashSet<String> = ["192.168.0.10".to_string(), "192.168.0.20".to_string()].into();
        let p = plan(&b, &[(ip("192.168.0.20"), "m1".into())], &data);
        assert_eq!(p.moves.get("192.168.0.10"), Some(&Some("192.168.0.20".to_string())));
        assert_eq!(p.moves.get("192.168.0.20"), Some(&None));
        assert_eq!(p.bindings, map(&[("m1", "192.168.0.20")]));
    }

    #[test]
    fn nothing_moves_when_the_ip_is_the_same() {
        let b = map(&[("m1", "192.168.0.10")]);
        let p = plan(&b, &[(ip("192.168.0.10"), "m1".into())], &HashSet::new());
        assert!(p.moves.is_empty());
        assert_eq!(p.bindings, b);
    }

    #[test]
    fn names_from_the_network_are_cleaned() {
        assert_eq!(clean_name("Anas-iPhone.local.").as_deref(), Some("Anas-iPhone"));
        assert_eq!(clean_name("DESKTOP-7K2      ").as_deref(), Some("DESKTOP-7K2"));
        assert_eq!(clean_name("192-168-0-10.lan."), None);
        assert_eq!(clean_name(""), None);
    }

    #[test]
    fn netbios_status_answer_gives_the_computer_name() {
        let mut r = vec![0x48, 0x55, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        r.extend(&netbios_query()[12..12 + 34]);
        r.extend_from_slice(&[0, 0x21, 0, 1, 0, 0, 0, 0, 0, 0]);
        r.push(2);
        let entry = |n: &str, suffix: u8, flags: u16| {
            let mut e = format!("{n:<15}").into_bytes();
            e.push(suffix);
            e.extend_from_slice(&flags.to_be_bytes());
            e
        };
        r.extend(entry("WORKGROUP", 0, 0x8400));
        r.extend(entry("SALA-PC", 0, 0x0400));
        assert_eq!(netbios_answer(&r).as_deref(), Some("SALA-PC"));
    }

    #[test]
    fn default_gateway_from_linux_route_table() {
        let t = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
                 eth0\t0000A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\n\
                 eth0\t00000000\t0100A8C0\t0003\t0\t0\t0\t00000000\n";
        assert_eq!(parse_route(t), Some(Ipv4Addr::new(192, 168, 0, 1)));
    }
}

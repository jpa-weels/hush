//! Boot configuration (config.toml). Everything else lives in SQLite.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dns_listen: Vec<SocketAddr>,
    pub http_listen: SocketAddr,
    pub data_dir: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            dns_listen: vec!["0.0.0.0:53".parse().unwrap(), "[::]:53".parse().unwrap()],
            http_listen: "0.0.0.0:3000".parse().unwrap(),
            data_dir: PathBuf::from("data"),
        }
    }
}

impl Config {
    /// Missing file means defaults.
    pub fn load(path: &Path) -> anyhow::Result<Config> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(toml::from_str(&text)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(e.into()),
        }
    }
}

/// Address to show for the panel. A wildcard listen (0.0.0.0 or ::) is not
/// something a browser can open, so it shows the LAN IP instead, or this
/// machine when there is no network.
pub fn panel_url(listen: SocketAddr, lan: Option<IpAddr>) -> String {
    let host = if listen.ip().is_unspecified() {
        lan.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
    } else {
        listen.ip()
    };
    format!("http://{}", SocketAddr::new(host, listen.port()))
}

/// This machine's IP on the local network: the source address the OS would
/// use to reach the internet. Nothing is sent (UDP connect only picks a route).
pub fn lan_ip() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:53").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// Opens the panel on `want`, or on one of the next `tries` ports when that one is taken
/// (another program on 3000 is common on a desktop). Returns the listener and where it is.
/// Fails with the error of the port asked for when none is free.
pub async fn bind_panel(want: SocketAddr, tries: u16) -> std::io::Result<(tokio::net::TcpListener, SocketAddr)> {
    let first = match tokio::net::TcpListener::bind(want).await {
        Ok(l) => return Ok((l, want)),
        Err(e) => e,
    };
    if !port_unavailable(&first) {
        return Err(first);
    }
    for port in (want.port().saturating_add(1)..=want.port().saturating_add(tries)).filter(|p| *p != want.port()) {
        let addr = SocketAddr::new(want.ip(), port);
        if let Ok(l) = tokio::net::TcpListener::bind(addr).await {
            return Ok((l, addr));
        }
    }
    Err(first)
}

/// In use, or reserved (Windows answers "access denied" for ports Hyper-V keeps).
fn port_unavailable(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied)
}

/// Writes the panel address into config.toml so the same port is used next time.
/// Replaces the `http_listen` line and keeps everything else; creates the file if missing.
pub fn save_http_listen(path: &Path, addr: SocketAddr) -> std::io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let line = format!("http_listen = \"{addr}\"");
    let mut found = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|l| {
            let key = l.trim_start();
            if !found && key.starts_with("http_listen") && key["http_listen".len()..].trim_start().starts_with('=') {
                found = true;
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        out.push(line);
    }
    let mut new = out.join("\n");
    new.push('\n');
    std::fs::write(path, new)
}

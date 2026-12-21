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

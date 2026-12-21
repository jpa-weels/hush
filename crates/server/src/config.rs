//! Boot configuration (config.toml). Everything else lives in SQLite.

use std::net::SocketAddr;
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

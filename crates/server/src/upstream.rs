//! Upstream DNS servers.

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

/// `addr`: UDP "1.1.1.1:53"; DoH full URL; DoT "tls.name@ip:port".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamConfig {
    pub name: String,
    pub kind: UpstreamKind,
    pub addr: String,
}

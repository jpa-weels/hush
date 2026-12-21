//! Heuristic ad/tracker detection by domain name.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoMode {
    Off,
    MarkOnly,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoConfig {
    pub mode: AutoMode,
    pub threshold: u32,
}

impl Default for AutoConfig {
    fn default() -> Self {
        Self { mode: AutoMode::Block, threshold: 60 }
    }
}

const WHOLE: &[&str] = &[
    "ads", "ad", "adserver", "adservice", "adsystem", "adnxs", "doubleclick", "track", "tracker",
    "tracking", "telemetry", "analytics", "metrics", "pixel", "beacon", "stats", "banner", "promo",
];
const INSIDE: &[&str] = &["ads", "track", "telemetry", "analytics"];

/// Score 0..=100; higher means more likely an ad/tracker domain.
pub fn score(domain: &str, blocked_neighbors: usize) -> u32 {
    let mut total: u32 = 0;
    let mut whole_hits = 0;
    let mut inside_hit = false;
    for token in domain.split(['.', '-']) {
        if WHOLE.contains(&token) {
            total += if whole_hits == 0 { 60 } else { 20 };
            whole_hits += 1;
        } else if !inside_hit && INSIDE.iter().any(|p| token.contains(p)) {
            total += 25;
            inside_hit = true;
        }
    }
    total += match blocked_neighbors {
        n if n >= 10 => 40,
        n if n >= 3 => 20,
        _ => 0,
    };
    total.min(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_label_scores_high() { assert!(score("ads.example.com", 0) >= 60); }
    #[test]
    fn hyphen_label() { assert!(score("ad-server.foo.net", 0) >= 60); }
    #[test]
    fn not_inside_words() {
        assert!(score("uploads.example.com", 0) < 60);
        assert!(score("adsl.provider.com", 0) < 60);
        assert!(score("roadmap.dev", 0) < 60);
        assert!(score("www.youtube.com", 0) < 60);
    }
    #[test]
    fn neighbors_push_over() { assert!(score("adsrv.shady.com", 10) >= 60); }
    #[test]
    fn capped_at_100() { assert!(score("ads.tracking.analytics.pixel.x.com", 50) <= 100); }
    #[test]
    fn default_config() {
        let c = AutoConfig::default();
        assert!(matches!(c.mode, AutoMode::Block));
        assert_eq!(c.threshold, 60);
    }
}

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
/// One word alone stays below the default threshold (60): blocking needs a
/// second signal (another word, or blocked neighbors). The public suffix
/// (`.ad`, `.com.br`) is never scored.
pub fn score(domain: &str, blocked_neighbors: usize) -> u32 {
    let labels = match psl::suffix_str(domain) {
        Some(sfx) if sfx.len() < domain.len() => &domain[..domain.len() - sfx.len() - 1],
        Some(_) => "",
        None => domain,
    };
    let mut total: u32 = 0;
    let mut whole_hits = 0;
    let mut inside_hit = false;
    for token in labels.split(['.', '-']) {
        if WHOLE.contains(&token) {
            total += if whole_hits == 0 { 45 } else { 20 };
            whole_hits += 1;
        } else if !inside_hit && INSIDE.iter().any(|p| token.contains(p)) {
            total += 25;
            inside_hit = true;
        }
    }
    // Blocked neighbors only reinforce a name that already looks suspicious:
    // alone they would flag google.com, whose ad subdomains are in the lists.
    if total > 0 {
        total += match blocked_neighbors {
            n if n >= 10 => 40,
            n if n >= 3 => 20,
            _ => 0,
        };
    }
    total.min(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_word_is_only_suspicious() {
        assert!((40..60).contains(&score("ads.example.com", 0)));
        assert!((40..60).contains(&score("ad-server.foo.net", 0)));
        assert!(score("stats.nba.com", 0) < 60);
        assert!(score("track.aftership.com", 0) < 60);
        assert!(score("analytics.google.com", 0) < 60);
    }
    #[test]
    fn two_signals_block() {
        assert!(score("ads.tracking.example.com", 0) >= 60);
        assert!(score("pixel-ads.foo.net", 0) >= 60);
        assert!(score("ads.shady.com", 3) >= 60);
    }
    #[test]
    fn public_suffix_not_scored() {
        assert_eq!(score("govern.ad", 0), 0);
        assert_eq!(score("www.govern.ad", 0), 0);
    }
    #[test]
    fn not_inside_words() {
        assert!(score("uploads.example.com", 0) < 60);
        assert!(score("adsl.provider.com", 0) < 60);
        assert!(score("roadmap.dev", 0) < 60);
        assert!(score("www.youtube.com", 0) < 60);
    }
    #[test]
    fn neighbors_alone_never_flag_a_clean_name() {
        // google.com has dozens of blocked subdomains in the lists; that
        // must not make google.com itself (or www) suspicious.
        assert_eq!(score("google.com", 50), 0);
        assert_eq!(score("www.google.com", 50), 0);
        assert_eq!(score("mail.google.com", 10), 0);
    }
    #[test]
    fn real_false_positives_from_the_nas_stay_clean() {
        // Blocked on the user's network by neighbors alone (score 40, Rigoroso):
        // push, login, maps and certificate services of Apple, Google, Microsoft.
        for d in [
            "clients4.google.com", "iphone-ld.apple.com", "mobile.events.data.microsoft.com",
            "ocsp2.apple.com", "push.apple.com", "init.sandbox.push.apple.com",
            "clients2.google.com", "mtalk.google.com", "gspe79-ssl.ls.apple.com",
            "feed32-normal-sg.capcutapi.com", "gsp-ssl.ls.apple.com", "login.live.com",
            "gdmf.apple.com", "iosapps.itunes.apple.com", "gsp64-ssl.ls.apple.com",
            "pancake.apple.com", "configuration.apple.com", "cl4.apple.com",
            "sandbox.push.apple.com", "configuration.ls.apple.com", "v10.events.data.microsoft.com",
            "northamerica-1.object-storage.apple.com", "api-mifit-us3.zepp.com", "inbox.google.com",
            "pds-init.ess.apple.com",
        ] {
            assert_eq!(score(d, 50), 0, "{d}");
        }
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

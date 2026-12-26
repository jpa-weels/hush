//! Blocklist parser (hosts, plain domains, DNS subset of adblock syntax).

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

use crate::engine::ListId;

use crate::domain::normalize;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ParsedList {
    pub block: Vec<String>,
    pub allow: Vec<String>,
    pub ignored: usize,
}

const HOSTS_SPECIAL: &[&str] = &["localhost", "localhost.localdomain", "broadcasthost", "local", "0.0.0.0", "ip6-localhost", "ip6-loopback"];

pub fn parse_list(text: &str) -> ParsedList {
    let mut out = ParsedList::default();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('!') || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        if ["##", "#@#", "#?#", "#$#", "#%#"].iter().any(|m| line.contains(m)) {
            out.ignored += 1;
            continue;
        }
        if line.len() > 1 && line.starts_with('/') && line.ends_with('/') {
            out.ignored += 1;
            continue;
        }
        if let Some(rest) = line.strip_prefix("@@") {
            match parse_adblock(rest) {
                Some(d) => out.allow.push(d),
                None => out.ignored += 1,
            }
            continue;
        }
        if line.starts_with("||") {
            match parse_adblock(line) {
                Some(d) => out.block.push(d),
                None => out.ignored += 1,
            }
            continue;
        }
        // strip inline comment
        let line = line.split('#').next().unwrap_or("").trim();
        let mut tokens = line.split_whitespace();
        let Some(first) = tokens.next() else { continue };
        if first.parse::<IpAddr>().is_ok() {
            for t in tokens {
                if HOSTS_SPECIAL.contains(&t) {
                    continue;
                }
                match normalize(t) {
                    Some(d) => out.block.push(d),
                    None => out.ignored += 1,
                }
            }
            continue;
        }
        if tokens.next().is_some() {
            out.ignored += 1;
            continue;
        }
        if HOSTS_SPECIAL.contains(&first) {
            continue;
        }
        match plain_domain(first) {
            Some(d) => out.block.push(d),
            None => out.ignored += 1,
        }
    }
    out
}

/// Plain domain line: reject anything that looks like a URL/path pattern.
fn plain_domain(s: &str) -> Option<String> {
    let s = s.strip_prefix("*.").unwrap_or(s);
    if s.contains(['/', '*', '^', '$', '|', ':', '<', '>']) {
        return None;
    }
    normalize(s)
}

/// `||domain^` with optional `$important`.
fn parse_adblock(s: &str) -> Option<String> {
    let s = s.strip_prefix("||")?;
    let (domain, rest) = match s.find('^') {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (s, ""),
    };
    if !(rest.is_empty() || rest == "$important") {
        return None;
    }
    plain_domain(domain)
}

/// Per list, how many blocked domains it puts in use. `enabled` comes in the order the
/// lists were turned on: each domain counts for the first list that has it, so the first
/// list gets everything it has and each later one only what it adds. A disabled list
/// counts what it would add if turned on now. Repeats inside one list count once.
pub fn in_use(enabled: &[(ListId, &ParsedList)], disabled: &[(ListId, &ParsedList)]) -> HashMap<ListId, usize> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut counts: HashMap<ListId, usize> = HashMap::new();
    for (id, list) in enabled {
        let added = list.block.iter().filter(|d| seen.insert(d.as_str())).count();
        *counts.entry(*id).or_default() += added;
    }
    for (id, list) in disabled {
        let new: HashSet<&str> = list.block.iter().map(|d| d.as_str()).filter(|d| !seen.contains(d)).collect();
        counts.insert(*id, new.len());
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_plain_lines() {
        let p = parse_list("*.doubleclick.net\n*.a.b.com\n");
        assert_eq!(p.block, vec!["doubleclick.net", "a.b.com"]);
        assert_eq!(p.ignored, 0);
    }

    #[test]
    fn parses_formats() {
        let t = "! c\n# c\n0.0.0.0 ads.a.com b.com # x\n127.0.0.1 localhost\nplain.com\n||tracker.net^\n||x.com^$important\n||y.com^$third-party\n@@||ok.tracker.net^\nexample.com##.banner\n/ads[0-9]/\n";
        let p = parse_list(t);
        assert_eq!(p.block, vec!["ads.a.com", "b.com", "plain.com", "tracker.net", "x.com"]);
        assert_eq!(p.allow, vec!["ok.tracker.net"]);
        assert_eq!(p.ignored, 3);
    }

    #[test]
    fn html_yields_nothing() {
        let p = parse_list("<!DOCTYPE html><html><body>404</body></html>");
        assert!(p.block.is_empty() && p.allow.is_empty());
    }

    #[test]
    fn crlf_and_ipv6_hosts() {
        let p = parse_list(":: v6.ads.com\r\n0.0.0.0 0.0.0.0\r\n");
        assert_eq!(p.block, vec!["v6.ads.com"]);
        assert_eq!(p.ignored, 0);
    }

    fn blocks(domains: &[&str]) -> ParsedList {
        ParsedList { block: domains.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn in_use_gives_each_domain_to_the_first_list_turned_on() {
        let pro = blocks(&["a.com", "shared.com", "a2.com", "a.com"]);
        let adguard = blocks(&["b.com", "shared.com", "a.com"]);
        let off = blocks(&["shared.com", "b.com", "new.com", "new2.com", "new.com"]);
        let counts = in_use(&[(1, &pro), (2, &adguard)], &[(3, &off)]);
        assert_eq!(counts.get(&1), Some(&3), "a primeira fica com tudo o que tem; repetido na mesma lista conta uma vez");
        assert_eq!(counts.get(&2), Some(&1), "a segunda só com o que trouxe de novo: b.com");
        assert_eq!(counts.get(&3), Some(&2), "desligada: new.com e new2.com, o que ela acrescentaria");
    }

    #[test]
    fn in_use_follows_the_order_given() {
        let big = blocks(&["x.com", "y.com"]);
        let small = blocks(&["x.com"]);
        let first_big = in_use(&[(1, &big), (2, &small)], &[]);
        assert_eq!((first_big[&1], first_big[&2]), (2, 0));
        let first_small = in_use(&[(2, &small), (1, &big)], &[]);
        assert_eq!((first_small[&1], first_small[&2]), (1, 1));
    }
}

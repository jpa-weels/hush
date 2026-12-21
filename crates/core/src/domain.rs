//! Domain normalization and suffix-matching map.

use std::collections::HashMap;
use std::net::IpAddr;

/// Normalizes user/list input into a lowercase ASCII domain, or None if invalid.
pub fn normalize(input: &str) -> Option<String> {
    let mut s = input.trim();
    if let Some(i) = s.find("://") {
        s = &s[i + 3..];
    }
    // strip path/query/fragment
    if let Some(i) = s.find(['/', '?', '#']) {
        s = &s[..i];
    }
    // strip userinfo
    if let Some(i) = s.rfind('@') {
        s = &s[i + 1..];
    }
    // strip port
    if let Some(i) = s.rfind(':') {
        if s[i + 1..].chars().all(|c| c.is_ascii_digit()) {
            s = &s[..i];
        }
    }
    let s = s.strip_prefix("*.").unwrap_or(s);
    let s = s.strip_suffix('.').unwrap_or(s);
    if s.is_empty() || s.parse::<IpAddr>().is_ok() {
        return None;
    }
    let ascii = if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        idna::domain_to_ascii(s).ok()?
    };
    if ascii.len() > 253 || !ascii.contains('.') {
        return None;
    }
    for label in ascii.split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        if !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return None;
        }
    }
    Some(ascii)
}

/// eTLD+1 of a domain using the Public Suffix List.
pub fn registrable(domain: &str) -> Option<String> {
    psl::domain_str(domain).map(str::to_string)
}

/// Map from domain to value where a lookup matches the domain or any parent suffix.
#[derive(Debug, Clone, Default)]
pub struct DomainMap<V: Copy> {
    inner: HashMap<Box<str>, V>,
}

impl<V: Copy> DomainMap<V> {
    pub fn new() -> Self {
        Self { inner: HashMap::new() }
    }

    pub fn insert(&mut self, domain: &str, v: V) {
        self.inner.insert(domain.into(), v);
    }

    /// Most specific match wins.
    pub fn lookup(&self, domain: &str) -> Option<V> {
        let mut d = domain;
        loop {
            if let Some(v) = self.inner.get(d) {
                return Some(*v);
            }
            match d.find('.') {
                Some(i) => d = &d[i + 1..],
                None => return None,
            }
        }
    }

    pub fn contains_exact(&self, domain: &str) -> bool {
        self.inner.contains_key(domain)
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_variants() {
        assert_eq!(normalize("  Ads.Example.COM. ").as_deref(), Some("ads.example.com"));
        assert_eq!(normalize("*.doubleclick.net").as_deref(), Some("doubleclick.net"));
        assert_eq!(normalize("https://track.x.com:443/a?b").as_deref(), Some("track.x.com"));
        assert_eq!(normalize("localhost"), None);
        assert_eq!(normalize("1.2.3.4"), None);
        assert_eq!(normalize("bad_domain!.com"), None);
        assert_eq!(normalize("münchen.de").as_deref(), Some("xn--mnchen-3ya.de"));
    }

    #[test]
    fn normalize_rejects_long_labels() {
        let long = format!("{}.com", "a".repeat(64));
        assert_eq!(normalize(&long), None);
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("a..com"), None);
    }

    #[test]
    fn map_suffix_match() {
        let mut m = DomainMap::new();
        m.insert("ads.example.com", 1u32);
        m.insert("example.com", 2);
        assert_eq!(m.lookup("x.ads.example.com"), Some(1));
        assert_eq!(m.lookup("www.example.com"), Some(2));
        assert_eq!(m.lookup("notexample.com"), None);
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn registrable_psl() {
        assert_eq!(registrable("a.b.youtube.com.br").as_deref(), Some("youtube.com.br"));
        assert_eq!(registrable("www.youtube.com").as_deref(), Some("youtube.com"));
    }
}

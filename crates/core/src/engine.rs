//! Blocking decision engine.

use std::collections::HashMap;

use serde::Serialize;

use crate::auto::{score, AutoConfig, AutoMode};
use crate::domain::{registrable, DomainMap};
use crate::lists::ParsedList;

pub type ListId = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Allow,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reason {
    None,
    ManualAllow,
    ManualBlock,
    /// A service turned on in Regras > Categorias (TikTok, Shopee...). Carries its name.
    Category { service: String },
    /// Safe search forced: answered as an alias (CNAME) of `target`.
    SafeSearch { target: String },
    ListException { list: ListId },
    List { list: ListId },
    Auto { score: u32 },
    AutoMarked { score: u32 },
    Cname { target: String },
    /// The AI reviewed this domain and blocked it (Automático or a recording).
    AiBlock,
    /// The AI reviewed this domain and released it.
    AiAllow,
    /// Blocking paused from the panel: would be blocked, was answered normally.
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub action: Action,
    pub reason: Reason,
}

#[derive(Debug, Clone, Default)]
pub struct EngineInput {
    pub lists: Vec<(ListId, ParsedList)>,
    pub manual_block: Vec<String>,
    pub manual_allow: Vec<String>,
    pub auto: AutoConfig,
    /// (service name, domain) for every service turned on in Categorias.
    pub category_block: Vec<(String, String)>,
    /// Devices (IP) with their own category list, replacing `category_block` for them.
    pub category_by_client: Vec<(String, Vec<(String, String)>)>,
    /// (exact host, target) safe search aliases, e.g. www.google.com -> forcesafesearch.google.com.
    pub rewrite: Vec<(String, String)>,
    /// Devices with their own alias list, replacing `rewrite` for them.
    pub rewrite_by_client: Vec<(String, Vec<(String, String)>)>,
    /// Domains taken off the Automático by the user: the name heuristic leaves them alone.
    pub auto_ignore: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Engine {
    manual_allow: DomainMap<()>,
    manual_block: DomainMap<()>,
    /// Domain -> index into `category_names`.
    category_block: DomainMap<usize>,
    category_names: Vec<String>,
    category_client: HashMap<String, DomainMap<usize>>,
    rewrite: HashMap<String, String>,
    rewrite_client: HashMap<String, HashMap<String, String>>,
    list_allow: DomainMap<ListId>,
    list_block: DomainMap<ListId>,
    neighbors: HashMap<String, usize>,
    auto: AutoConfig,
    auto_ignore: std::collections::HashSet<String>,
}

impl Engine {
    pub fn empty() -> Engine {
        Engine::build(EngineInput::default())
    }

    pub fn build(input: EngineInput) -> Engine {
        let mut e = Engine { auto: input.auto, auto_ignore: input.auto_ignore.iter().cloned().collect(), ..Default::default() };
        for d in &input.manual_allow {
            e.manual_allow.insert(d, ());
        }
        for d in &input.manual_block {
            e.manual_block.insert(d, ());
        }
        let name_index = |names: &mut Vec<String>, service: &String| match names.iter().position(|n| n == service) {
            Some(i) => i,
            None => {
                names.push(service.clone());
                names.len() - 1
            }
        };
        for (service, d) in &input.category_block {
            let i = name_index(&mut e.category_names, service);
            e.category_block.insert(d, i);
        }
        for (client, pairs) in &input.category_by_client {
            let mut map = DomainMap::default();
            for (service, d) in pairs {
                map.insert(d, name_index(&mut e.category_names, service));
            }
            e.category_client.insert(client.clone(), map);
        }
        e.rewrite = input.rewrite.iter().cloned().collect();
        e.rewrite_client = input.rewrite_by_client.iter().map(|(c, pairs)| (c.clone(), pairs.iter().cloned().collect())).collect();
        for (id, list) in &input.lists {
            for d in &list.allow {
                e.list_allow.insert(d, *id);
            }
            for d in &list.block {
                // The first list with a domain keeps it, as on the Listas page ("em uso").
                if !e.list_block.contains_exact(d) {
                    if let Some(r) = registrable(d) {
                        *e.neighbors.entry(r).or_default() += 1;
                    }
                    e.list_block.insert(d, *id);
                }
            }
        }
        e
    }

    /// Decision for the whole network (no device).
    pub fn decide(&self, domain: &str) -> Decision {
        self.decide_for(domain, None)
    }

    fn categories_for(&self, client: Option<&str>) -> &DomainMap<usize> {
        client.and_then(|c| self.category_client.get(c)).unwrap_or(&self.category_block)
    }

    /// Decision for one device: categories may differ per device (Regras > Categorias).
    pub fn decide_for(&self, domain: &str, client: Option<&str>) -> Decision {
        let d = |action, reason| Decision { action, reason };
        if self.manual_allow.lookup(domain).is_some() {
            return d(Action::Allow, Reason::ManualAllow);
        }
        if self.manual_block.lookup(domain).is_some() {
            return d(Action::Block, Reason::ManualBlock);
        }
        if let Some(i) = self.categories_for(client).lookup(domain) {
            return d(Action::Block, Reason::Category { service: self.category_names[i].clone() });
        }
        let aliases = client.and_then(|c| self.rewrite_client.get(c)).unwrap_or(&self.rewrite);
        if let Some(target) = aliases.get(domain) {
            return d(Action::Allow, Reason::SafeSearch { target: target.clone() });
        }
        if let Some(list) = self.list_allow.lookup(domain) {
            return d(Action::Allow, Reason::ListException { list });
        }
        if let Some(list) = self.list_block.lookup(domain) {
            return d(Action::Block, Reason::List { list });
        }
        if self.auto.mode != AutoMode::Off && !self.auto_ignore.contains(domain) {
            let neighbors = registrable(domain).and_then(|r| self.neighbors.get(&r).copied()).unwrap_or(0);
            let s = score(domain, neighbors);
            if s >= self.auto.threshold {
                return match self.auto.mode {
                    AutoMode::Block => d(Action::Block, Reason::Auto { score: s }),
                    _ => d(Action::Allow, Reason::AutoMarked { score: s }),
                };
            }
        }
        d(Action::Allow, Reason::None)
    }

    /// Blocked by manual rules or lists (ignores auto detection); used for CNAME checks.
    pub fn blocked_by_rules(&self, domain: &str) -> bool {
        self.blocked_by_rules_for(domain, None)
    }

    pub fn blocked_by_rules_for(&self, domain: &str, client: Option<&str>) -> bool {
        matches!(self.decide_rules(domain, client), Some(Action::Block))
    }

    fn decide_rules(&self, domain: &str, client: Option<&str>) -> Option<Action> {
        if self.manual_allow.lookup(domain).is_some() {
            return Some(Action::Allow);
        }
        if self.manual_block.lookup(domain).is_some() {
            return Some(Action::Block);
        }
        if self.categories_for(client).lookup(domain).is_some() {
            return Some(Action::Block);
        }
        if self.list_allow.lookup(domain).is_some() {
            return Some(Action::Allow);
        }
        self.list_block.lookup(domain).map(|_| Action::Block)
    }

    /// Blocked by a list (shown as "known ad").
    pub fn is_known_ad(&self, domain: &str) -> bool {
        self.list_block.lookup(domain).is_some() && self.list_allow.lookup(domain).is_none()
    }

    pub fn rule_count(&self) -> usize {
        self.manual_allow.len() + self.manual_block.len() + self.list_allow.len() + self.list_block.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto::{AutoConfig, AutoMode};
    use crate::lists::ParsedList;

    fn list(block: &[&str], allow: &[&str]) -> ParsedList {
        ParsedList {
            block: block.iter().map(|s| s.to_string()).collect(),
            allow: allow.iter().map(|s| s.to_string()).collect(),
            ignored: 0,
        }
    }

    fn input() -> EngineInput {
        EngineInput { lists: vec![], manual_block: vec![], manual_allow: vec![], auto: AutoConfig::default(), category_block: vec![], category_by_client: vec![], ..Default::default() }
    }

    #[test]
    fn safe_search_rewrites_only_the_exact_search_hosts() {
        let mut i = input();
        i.rewrite.push(("www.google.com".into(), "forcesafesearch.google.com".into()));
        i.rewrite_by_client.push(("192.168.0.157".into(), vec![]));
        let e = Engine::build(i);
        let safe = Reason::SafeSearch { target: "forcesafesearch.google.com".into() };
        assert_eq!(e.decide_for("www.google.com", Some("192.168.0.20")), Decision { action: Action::Allow, reason: safe });
        assert_eq!(e.decide_for("mail.google.com", Some("192.168.0.20")).reason, Reason::None, "o Gmail não muda");
        assert_eq!(e.decide_for("www.google.com", Some("192.168.0.157")).reason, Reason::None, "aparelho sem busca segura");
    }

    #[test]
    fn a_block_or_a_release_rule_beats_safe_search() {
        let mut i = input();
        i.rewrite.push(("www.youtube.com".into(), "restrict.youtube.com".into()));
        i.rewrite.push(("www.bing.com".into(), "strict.bing.com".into()));
        i.category_block.push(("YouTube".into(), "youtube.com".into()));
        i.manual_allow.push("bing.com".into());
        let e = Engine::build(i);
        assert_eq!(e.decide("www.youtube.com").reason, Reason::Category { service: "YouTube".into() });
        assert_eq!(e.decide("www.bing.com").reason, Reason::ManualAllow);
    }

    #[test]
    fn a_device_with_its_own_category_list_uses_it_instead_of_the_network_one() {
        let mut i = input();
        i.category_block.push(("Instagram".into(), "instagram.com".into()));
        // The kid's phone: TikTok too. Jean's PC: nothing.
        i.category_by_client.push(("192.168.0.20".into(), vec![("Instagram".into(), "instagram.com".into()), ("TikTok".into(), "tiktok.com".into())]));
        i.category_by_client.push(("192.168.0.157".into(), vec![]));
        let e = Engine::build(i);
        assert_eq!(e.decide_for("tiktok.com", Some("192.168.0.20")).reason, Reason::Category { service: "TikTok".into() });
        assert_eq!(e.decide_for("tiktok.com", Some("192.168.0.30")).reason, Reason::None, "outros aparelhos seguem a rede");
        assert_eq!(e.decide_for("www.instagram.com", Some("192.168.0.30")).reason, Reason::Category { service: "Instagram".into() });
        assert_eq!(e.decide_for("www.instagram.com", Some("192.168.0.157")).reason, Reason::None, "o PC do Jean está liberado");
        assert_eq!(e.decide("www.instagram.com").reason, Reason::Category { service: "Instagram".into() }, "sem aparelho vale a rede");
        assert!(e.blocked_by_rules_for("v16.tiktok.com", Some("192.168.0.20")));
        assert!(!e.blocked_by_rules_for("v16.tiktok.com", Some("192.168.0.30")));
    }

    #[test]
    fn category_blocks_its_domains_and_subdomains_over_list_exceptions() {
        let mut i = input();
        i.category_block.push(("TikTok".into(), "tiktok.com".into()));
        i.lists.push((1, list(&[], &["tiktok.com"])));
        let e = Engine::build(i);
        let d = e.decide("www.tiktok.com");
        assert_eq!((d.action, d.reason), (Action::Block, Reason::Category { service: "TikTok".into() }));
        assert!(e.blocked_by_rules("v16.tiktok.com"), "vale também para CNAME");
        assert_eq!(e.decide("youtube.com").reason, Reason::None);
    }

    #[test]
    fn manual_rules_beat_a_category() {
        let mut i = input();
        i.category_block.push(("YouTube".into(), "youtube.com".into()));
        i.category_block.push(("TikTok".into(), "tiktok.com".into()));
        i.manual_allow.push("youtube.com".into());
        i.manual_block.push("tiktok.com".into());
        let e = Engine::build(i);
        assert_eq!(e.decide("youtube.com").reason, Reason::ManualAllow);
        assert_eq!(e.decide("tiktok.com").reason, Reason::ManualBlock);
    }

    #[test]
    fn manual_allow_beats_everything() {
        let mut i = input();
        i.lists.push((1, list(&["x.com"], &[])));
        i.manual_block.push("x.com".into());
        i.manual_allow.push("x.com".into());
        let d = Engine::build(i).decide("x.com");
        assert_eq!((d.action, d.reason), (Action::Allow, Reason::ManualAllow));
    }

    #[test]
    fn manual_block_beats_list_exception() {
        let mut i = input();
        i.lists.push((1, list(&[], &["x.com"])));
        i.manual_block.push("x.com".into());
        let d = Engine::build(i).decide("a.x.com");
        assert_eq!((d.action, d.reason), (Action::Block, Reason::ManualBlock));
    }

    #[test]
    fn a_domain_in_two_lists_is_credited_to_the_first_one() {
        let mut i = input();
        i.lists = vec![(7, list(&["ads.com"], &[])), (3, list(&["ads.com"], &[]))];
        let e = Engine::build(i);
        assert_eq!(e.decide("ads.com").reason, Reason::List { list: 7 }, "o motivo é a lista que conta o domínio em uso");
    }

    #[test]
    fn list_exception_beats_list() {
        let mut i = input();
        i.lists.push((1, list(&["t.net"], &[])));
        i.lists.push((2, list(&[], &["ok.t.net"])));
        let e = Engine::build(i);
        let d = e.decide("ok.t.net");
        assert_eq!((d.action, d.reason), (Action::Allow, Reason::ListException { list: 2 }));
        let d = e.decide("a.t.net");
        assert_eq!((d.action, d.reason), (Action::Block, Reason::List { list: 1 }));
        assert!(e.is_known_ad("a.t.net"));
        assert_eq!(e.rule_count(), 2);
    }

    #[test]
    fn auto_block_and_mark() {
        let mut i = input();
        let d = Engine::build(i.clone()).decide("ads.tracking.foo.com");
        assert_eq!(d.action, Action::Block);
        assert!(matches!(d.reason, Reason::Auto { .. }));

        i.auto = AutoConfig { mode: AutoMode::MarkOnly, threshold: 60 };
        let d = Engine::build(i.clone()).decide("ads.tracking.foo.com");
        assert_eq!(d.action, Action::Allow);
        assert!(matches!(d.reason, Reason::AutoMarked { .. }));

        i.auto = AutoConfig { mode: AutoMode::Off, threshold: 60 };
        let d = Engine::build(i).decide("ads.tracking.foo.com");
        assert_eq!((d.action, d.reason), (Action::Allow, Reason::None));
    }

    #[test]
    fn neighbors_feed_auto() {
        let mut i = input();
        let many: Vec<String> = (0..10).map(|n| format!("s{n}.shady.com")).collect();
        i.lists.push((1, ParsedList { block: many, allow: vec![], ignored: 0 }));
        let d = Engine::build(i).decide("adsrv.shady.com");
        assert!(matches!(d.reason, Reason::Auto { .. }));
    }

    #[test]
    fn cname_check_ignores_auto() {
        let e = Engine::build(input());
        assert!(!e.blocked_by_rules("ads.foo.com"));
        let mut i = input();
        i.manual_block.push("tracker.net".into());
        assert!(Engine::build(i).blocked_by_rules("t.tracker.net"));
    }

    #[test]
    fn empty_engine_allows() {
        let d = Engine::empty().decide("example.com");
        assert_eq!(d.action, Action::Allow);
    }
}

//! Regras > Categorias: ready-made cards (social networks, shopping, adult...)
//! with a switch per service. The services turned on are saved in the setting
//! "categories" and become a block layer in the engine, below the manual rules.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::state::AppState;

pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub domains: &'static [&'static str],
    /// A block list (Listas page) instead of fixed domains: turning the service
    /// on creates or enables the list.
    pub list: Option<(&'static str, &'static str)>,
}

pub struct Card {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub services: &'static [Service],
}

const fn s(id: &'static str, name: &'static str, domains: &'static [&'static str]) -> Service {
    Service { id, name, domains, list: None }
}

pub const NSFW_LIST: (&str, &str) =
    ("HaGeZi NSFW (conteúdo adulto)", "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/nsfw.txt");

// fbcdn.net, amazon.com and alicdn.com stay out on purpose: they also serve
// Instagram/WhatsApp, Alexa/Kindle/Prime Video and other Alibaba services.
pub const CATALOG: &[Card] = &[
    Card {
        id: "social",
        name: "Redes sociais",
        about: "Feeds, fotos e vídeos curtos.",
        services: &[
            s("facebook", "Facebook", &["facebook.com", "fb.com", "facebook.net", "fbsbx.com"]),
            s("instagram", "Instagram", &["instagram.com", "cdninstagram.com", "ig.me"]),
            s("tiktok", "TikTok", &["tiktok.com", "tiktokv.com", "tiktokcdn.com", "tiktokcdn-us.com", "byteoversea.com", "ibytedtos.com", "musical.ly"]),
            s("x", "X (Twitter)", &["x.com", "twitter.com", "twimg.com", "t.co"]),
            s("kwai", "Kwai", &["kwai.com", "kwai.net"]),
            s("threads", "Threads", &["threads.net", "threads.com"]),
            s("snapchat", "Snapchat", &["snapchat.com", "sc-cdn.net", "sc-static.net"]),
            s("pinterest", "Pinterest", &["pinterest.com", "pinimg.com", "pin.it"]),
            s("reddit", "Reddit", &["reddit.com", "redd.it", "redditmedia.com", "redditstatic.com"]),
            s("linkedin", "LinkedIn", &["linkedin.com", "licdn.com", "lnkd.in"]),
            s("discord", "Discord", &["discord.com", "discord.gg", "discordapp.com", "discordapp.net", "discord.media"]),
        ],
    },
    Card {
        id: "messages",
        name: "Mensagens",
        about: "Aplicativos de conversa.",
        services: &[
            s("whatsapp", "WhatsApp", &["whatsapp.com", "whatsapp.net", "wa.me"]),
            s("telegram", "Telegram", &["telegram.org", "t.me", "telegram.me"]),
        ],
    },
    Card {
        id: "video",
        name: "Vídeo e streaming",
        about: "Filmes, séries e transmissões ao vivo.",
        services: &[
            s("youtube", "YouTube", &["youtube.com", "youtu.be", "ytimg.com", "googlevideo.com", "youtube-nocookie.com", "youtubei.googleapis.com"]),
            s("netflix", "Netflix", &["netflix.com", "nflxvideo.net", "nflximg.net", "nflxext.com", "nflxso.net"]),
            s("twitch", "Twitch", &["twitch.tv", "ttvnw.net", "jtvnw.net"]),
            s("disney", "Disney+", &["disneyplus.com", "disney-plus.net", "bamgrid.com", "dssott.com"]),
            s("primevideo", "Prime Video", &["primevideo.com", "aiv-cdn.net", "aiv-delivery.net"]),
            s("max", "Max", &["max.com", "hbomax.com"]),
            s("globoplay", "Globoplay", &["globoplay.globo.com"]),
        ],
    },
    Card {
        id: "shopping",
        name: "Compras online",
        about: "Lojas e marketplaces.",
        services: &[
            s("mercadolivre", "Mercado Livre", &["mercadolivre.com.br", "mercadolibre.com", "mlstatic.com"]),
            s("shopee", "Shopee", &["shopee.com.br", "shopee.com", "susercontent.com"]),
            s("amazon", "Amazon", &["amazon.com.br", "media-amazon.com", "ssl-images-amazon.com"]),
            s("aliexpress", "AliExpress", &["aliexpress.com", "aliexpress.us"]),
            s("shein", "Shein", &["shein.com", "ltwebstatic.com"]),
            s("temu", "Temu", &["temu.com", "kwcdn.com"]),
            s("magalu", "Magalu", &["magazineluiza.com.br", "magalu.com"]),
            s("americanas", "Americanas", &["americanas.com.br"]),
            s("casasbahia", "Casas Bahia", &["casasbahia.com.br"]),
            s("olx", "OLX", &["olx.com.br"]),
        ],
    },
    Card {
        id: "bets",
        name: "Apostas",
        about: "Bets e cassinos online.",
        services: &[
            s("bets-br", "Bets legalizadas no Brasil (.bet.br)", &["bet.br"]),
            s("bets-other", "Outras bets", &["bet365.com", "betano.com", "blaze.com", "stake.com", "pixbet.com", "betnacional.com", "esportesdasorte.com"]),
        ],
    },
    Card {
        id: "games",
        name: "Jogos",
        about: "Jogos online e lojas de jogos.",
        services: &[
            s("roblox", "Roblox", &["roblox.com", "rbxcdn.com"]),
            s("epic", "Fortnite / Epic Games", &["epicgames.com", "fortnite.com"]),
            s("freefire", "Free Fire", &["garena.com"]),
            s("steam", "Steam", &["steampowered.com", "steamcommunity.com", "steamstatic.com"]),
        ],
    },
    Card {
        id: "adult",
        name: "Conteúdo adulto",
        about: "Sites pornográficos.",
        services: &[
            s("adult-sites", "Principais sites", &["pornhub.com", "xvideos.com", "xnxx.com", "xhamster.com", "redtube.com", "youporn.com", "onlyfans.com", "chaturbate.com", "stripchat.com"]),
            Service { id: "nsfw-list", name: "Lista NSFW (milhares de sites)", domains: &[], list: Some(NSFW_LIST) },
        ],
    },
];

pub fn find(id: &str) -> Option<&'static Service> {
    CATALOG.iter().flat_map(|c| c.services).find(|s| s.id == id)
}

/// Ids of the fixed-domain services turned on.
pub async fn enabled(state: &AppState) -> anyhow::Result<BTreeSet<String>> {
    Ok(state.db.setting_get::<BTreeSet<String>>("categories").await?.unwrap_or_default())
}

/// (service name, domain) pairs for the engine.
pub fn engine_input(on: &BTreeSet<String>) -> Vec<(String, String)> {
    CATALOG
        .iter()
        .flat_map(|c| c.services)
        .filter(|s| on.contains(s.id))
        .flat_map(|s| s.domains.iter().map(move |d| (s.name.to_string(), d.to_string())))
        .collect()
}

// ---- schedules ----

/// A time window that releases or blocks a card or one service. Outside every
/// window the card/service switch decides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Schedule {
    /// Card id (applies to all its services) or service id.
    pub target: String,
    /// 1 = Monday ... 7 = Sunday. A window that crosses midnight belongs to the day it starts.
    pub days: Vec<u8>,
    pub from: String,
    pub to: String,
    pub action: SchedAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchedAction {
    Allow,
    Block,
}

/// Local day of week (1 = Monday) and minute of the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Moment {
    pub weekday: u8,
    pub minute: u16,
}

impl Moment {
    fn next(self) -> Moment {
        if self.minute == 24 * 60 - 1 {
            Moment { weekday: self.weekday % 7 + 1, minute: 0 }
        } else {
            Moment { minute: self.minute + 1, ..self }
        }
    }
    pub fn hhmm(self) -> String {
        format!("{:02}:{:02}", self.minute / 60, self.minute % 60)
    }
}

pub fn parse_hhmm(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Local time for a UTC instant and an offset in minutes (Brasília = -180).
pub fn moment(utc_ms: i64, offset_min: i32) -> Moment {
    let min = utc_ms.div_euclid(60_000) + offset_min as i64;
    let day = min.div_euclid(24 * 60);
    // 1970-01-01 was a Thursday (4).
    Moment { weekday: ((day + 3).rem_euclid(7) + 1) as u8, minute: min.rem_euclid(24 * 60) as u16 }
}

fn card_of(service: &str) -> Option<&'static Card> {
    CATALOG.iter().find(|c| c.services.iter().any(|s| s.id == service))
}

pub fn validate(s: &Schedule) -> Result<(), &'static str> {
    let card = CATALOG.iter().any(|c| c.id == s.target);
    match find(&s.target) {
        Some(svc) if svc.list.is_some() => return Err("A lista NSFW não tem horário: ela segue o botão"),
        None if !card => return Err("Cartão ou serviço desconhecido"),
        _ => {}
    }
    if s.days.is_empty() || s.days.iter().any(|d| !(1..=7).contains(d)) {
        return Err("Escolha pelo menos um dia da semana");
    }
    let (from, to) = match (parse_hhmm(&s.from), parse_hhmm(&s.to)) {
        (Some(f), Some(t)) => (f, t),
        _ => return Err("Horário inválido. Use HH:MM"),
    };
    if from == to {
        return Err("O início e o fim não podem ser iguais");
    }
    Ok(())
}

fn active(s: &Schedule, m: Moment) -> bool {
    let (Some(from), Some(to)) = (parse_hhmm(&s.from), parse_hhmm(&s.to)) else { return false };
    let today = s.days.contains(&m.weekday);
    if from < to {
        today && from <= m.minute && m.minute < to
    } else {
        let yesterday = s.days.contains(&((m.weekday + 5) % 7 + 1));
        (today && m.minute >= from) || (yesterday && m.minute < to)
    }
}

/// What the active windows of one target say right now: Block wins over Allow.
fn verdict(schedules: &[Schedule], target: &str, m: Moment) -> Option<bool> {
    let mut out = None;
    for s in schedules.iter().filter(|s| s.target == target && active(s, m)) {
        out = Some(out.unwrap_or(false) || s.action == SchedAction::Block);
    }
    out
}

/// Whether a fixed-domain service is blocked at `m`: its own window, then its
/// card's window, then the switch.
pub fn blocked_at(on: &BTreeSet<String>, schedules: &[Schedule], service: &str, m: Moment) -> bool {
    verdict(schedules, service, m)
        .or_else(|| card_of(service).and_then(|c| verdict(schedules, c.id, m)))
        .unwrap_or_else(|| on.contains(service))
}

/// Ids of the fixed-domain services blocked at `m`.
pub fn effective(on: &BTreeSet<String>, schedules: &[Schedule], m: Moment) -> BTreeSet<String> {
    CATALOG
        .iter()
        .flat_map(|c| c.services)
        .filter(|s| s.list.is_none() && blocked_at(on, schedules, s.id, m))
        .map(|s| s.id.to_string())
        .collect()
}

/// When a service changes state on its own (within a week), if it ever does.
pub fn next_change(on: &BTreeSet<String>, schedules: &[Schedule], service: &str, from: Moment) -> Option<Moment> {
    let now = blocked_at(on, schedules, service, from);
    let mut m = from;
    for _ in 0..7 * 24 * 60 {
        m = m.next();
        if blocked_at(on, schedules, service, m) != now {
            return Some(m);
        }
    }
    None
}

static TEST_CLOCK: AtomicI64 = AtomicI64::new(0);

/// Pins the clock (UTC ms) for tests; `None` goes back to the real time.
pub fn set_clock(ms: Option<i64>) {
    TEST_CLOCK.store(ms.unwrap_or(0), Ordering::Relaxed);
}

pub fn now_ms() -> i64 {
    match TEST_CLOCK.load(Ordering::Relaxed) {
        0 => SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0),
        ms => ms,
    }
}

pub async fn schedules(state: &AppState) -> anyhow::Result<Vec<Schedule>> {
    Ok(state.db.setting_get::<Vec<Schedule>>("schedules").await?.unwrap_or_default())
}

pub fn now_moment(state: &AppState) -> Moment {
    moment(now_ms(), state.settings.load().tz_offset_min)
}

/// Services blocked right now, switches and schedules together.
pub async fn blocked_now(state: &AppState) -> anyhow::Result<BTreeSet<String>> {
    Ok(effective(&enabled(state).await?, &schedules(state).await?, now_moment(state)))
}

/// Rebuilds the engine whenever a window opens or closes.
pub fn spawn_ticker(state: std::sync::Arc<AppState>) {
    tokio::spawn(async move {
        let mut last = blocked_now(&state).await.ok();
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(20));
        loop {
            tick.tick().await;
            let Ok(now) = blocked_now(&state).await else { continue };
            if last.as_ref() != Some(&now) {
                if let Err(e) = crate::updater::rebuild_engine(&state).await {
                    tracing::warn!("horários: não consegui aplicar: {e}");
                    continue;
                }
                last = Some(now);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sched(target: &str, days: &[u8], from: &str, to: &str, action: SchedAction) -> Schedule {
        Schedule { target: target.into(), days: days.to_vec(), from: from.into(), to: to.into(), action }
    }
    fn at(weekday: u8, hhmm: &str) -> Moment {
        Moment { weekday, minute: parse_hhmm(hhmm).unwrap() }
    }
    fn on(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }
    const WEEKDAYS: &[u8] = &[1, 2, 3, 4, 5];
    const ALL: &[u8] = &[1, 2, 3, 4, 5, 6, 7];

    #[test]
    fn local_moment_uses_the_offset() {
        // 2026-12-21 15:00 UTC is Monday 12:00 in Brasília (UTC-3).
        let ms = 1_797_865_200_000;
        assert_eq!(moment(ms, -180), at(1, "12:00"));
        assert_eq!(moment(ms, 0), at(1, "15:00"));
        // 02:00 UTC on Monday is still Sunday 23:00 in Brasília.
        assert_eq!(moment(ms - 13 * 3_600_000, -180), at(7, "23:00"));
    }

    #[test]
    fn lunch_break_releases_the_card_on_weekdays_only() {
        let social = social_ids();
        let s = [sched("social", WEEKDAYS, "12:00", "13:30", SchedAction::Allow)];
        let blocked = |m| effective(&social, &s, m).contains("instagram");
        assert!(blocked(at(1, "11:59")));
        assert!(!blocked(at(1, "12:00")));
        assert!(!blocked(at(5, "13:29")));
        assert!(blocked(at(1, "13:30")), "o fim não entra");
        assert!(blocked(at(6, "12:30")), "sábado não está na regra");
    }

    #[test]
    fn night_window_crosses_midnight_and_counts_from_the_start_day() {
        let s = [sched("games", &[1], "22:00", "07:00", SchedAction::Block)];
        let blocked = |m| effective(&on(&[]), &s, m).contains("roblox");
        assert!(!blocked(at(1, "21:59")));
        assert!(blocked(at(1, "23:00")));
        assert!(blocked(at(2, "06:59")), "terça cedo ainda é a noite de segunda");
        assert!(!blocked(at(2, "07:00")));
        assert!(!blocked(at(2, "23:00")), "terça não está na regra");
    }

    #[test]
    fn a_service_schedule_beats_the_card_schedule() {
        let social = social_ids();
        let s = [
            sched("social", ALL, "12:00", "13:30", SchedAction::Allow),
            sched("tiktok", ALL, "12:00", "13:30", SchedAction::Block),
        ];
        let now = effective(&social, &s, at(3, "12:30"));
        assert!(now.contains("tiktok"));
        assert!(!now.contains("instagram"));
    }

    #[test]
    fn when_two_rules_of_the_same_level_overlap_block_wins() {
        let s = [
            sched("youtube", ALL, "08:00", "18:00", SchedAction::Allow),
            sched("youtube", ALL, "09:00", "10:00", SchedAction::Block),
        ];
        assert!(effective(&on(&[]), &s, at(2, "09:30")).contains("youtube"));
        assert!(!effective(&on(&["youtube"]), &s, at(2, "08:30")).contains("youtube"));
    }

    #[test]
    fn next_change_points_to_the_end_of_the_window() {
        let social = social_ids();
        let s = [sched("social", WEEKDAYS, "12:00", "13:30", SchedAction::Allow)];
        assert_eq!(next_change(&social, &s, "instagram", at(1, "12:10")), Some(at(1, "13:30")));
        assert_eq!(next_change(&social, &s, "instagram", at(5, "14:00")), Some(at(1, "12:00")), "sexta à tarde: só na segunda");
        assert_eq!(next_change(&social, &[], "instagram", at(1, "12:10")), None, "sem horário não muda sozinho");
    }

    #[test]
    fn invalid_schedules_are_refused() {
        let ok = sched("social", WEEKDAYS, "12:00", "13:30", SchedAction::Allow);
        assert!(validate(&ok).is_ok());
        assert!(validate(&Schedule { from: "12:00".into(), to: "12:00".into(), ..ok.clone() }).is_err());
        assert!(validate(&Schedule { from: "25:00".into(), ..ok.clone() }).is_err());
        assert!(validate(&Schedule { days: vec![], ..ok.clone() }).is_err());
        assert!(validate(&Schedule { days: vec![8], ..ok.clone() }).is_err());
        assert!(validate(&Schedule { target: "orkut".into(), ..ok.clone() }).is_err());
        assert!(validate(&Schedule { target: "nsfw-list".into(), ..ok }).is_err(), "a lista não tem horário");
    }

    fn social_ids() -> BTreeSet<String> {
        CATALOG.iter().find(|c| c.id == "social").unwrap().services.iter().map(|s| s.id.to_string()).collect()
    }
}

//! Regras > Categorias: ready-made cards (social networks, shopping, adult...)
//! with a switch per service. The services turned on are saved in the setting
//! "categories" and become a block layer in the engine, below the manual rules.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::i18n::{Lang, Text};
use crate::state::AppState;

pub struct Service {
    pub id: &'static str,
    pub name: Text,
    pub domains: &'static [&'static str],
    /// A block list (Listas page) instead of fixed domains: turning the service
    /// on creates or enables the list.
    pub list: Option<(&'static str, &'static str)>,
    /// Safe search: the hosts in `domains` (exact) are answered as an alias of this name.
    pub rewrite: Option<&'static str>,
}

pub struct Card {
    pub id: &'static str,
    pub name: Text,
    pub about: Text,
    pub services: &'static [Service],
}

/// A service named after its brand (the same name in every language).
const fn s(id: &'static str, name: &'static str, domains: &'static [&'static str]) -> Service {
    Service { id, name: Text::new(name, name, name), domains, list: None, rewrite: None }
}

/// A service whose name is a phrase, in the three languages.
const fn st(id: &'static str, name: Text, domains: &'static [&'static str]) -> Service {
    Service { id, name, domains, list: None, rewrite: None }
}

/// Google search hosts for the countries a Brazilian home most likely ends up on.
const GOOGLE_HOSTS: &[&str] = &["www.google.com", "google.com", "www.google.com.br", "google.com.br", "www.google.pt", "google.pt", "www.google.com.ar", "google.com.ar", "www.google.com.mx", "google.com.mx", "www.google.es", "google.es", "www.google.co.uk", "google.co.uk", "www.google.ca", "google.ca", "www.google.de", "google.de", "www.google.fr", "google.fr", "www.google.it", "google.it", "www.google.cl", "google.cl", "www.google.com.co", "google.com.co", "www.google.com.pe", "google.com.pe", "www.google.com.py", "google.com.py", "www.google.com.uy", "google.com.uy"];

const fn safe(id: &'static str, name: Text, hosts: &'static [&'static str], target: &'static str) -> Service {
    Service { id, name, domains: hosts, list: None, rewrite: Some(target) }
}

const YOUTUBE_HOSTS: &[&str] = &["www.youtube.com", "m.youtube.com", "youtubei.googleapis.com", "youtube.googleapis.com", "www.youtube-nocookie.com"];

pub const NSFW_LIST: (&str, &str) =
    ("HaGeZi NSFW (Conteúdo Adulto)", "https://cdn.jsdelivr.net/gh/hagezi/dns-blocklists@latest/adblock/nsfw.txt");

// fbcdn.net, amazon.com and alicdn.com stay out on purpose: they also serve
// Instagram/WhatsApp, Alexa/Kindle/Prime Video and other Alibaba services.
pub const CATALOG: &[Card] = &[
    Card {
        id: "social",
        name: Text::new("Redes sociais", "Social networks", "Redes sociales"),
        about: Text::new("Feeds, fotos e vídeos curtos.", "Feeds, photos and short videos.", "Feeds, fotos y videos cortos."),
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
        name: Text::new("Mensagens", "Messaging", "Mensajería"),
        about: Text::new("Aplicativos de conversa.", "Chat apps.", "Aplicaciones de chat."),
        services: &[
            s("whatsapp", "WhatsApp", &["whatsapp.com", "whatsapp.net", "wa.me"]),
            s("telegram", "Telegram", &["telegram.org", "t.me", "telegram.me"]),
        ],
    },
    Card {
        id: "video",
        name: Text::new("Vídeo e streaming", "Video and streaming", "Video y streaming"),
        about: Text::new("Filmes, séries e transmissões ao vivo.", "Movies, series and live streams.", "Películas, series y transmisiones en vivo."),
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
        name: Text::new("Compras online", "Online shopping", "Compras en línea"),
        about: Text::new("Lojas e marketplaces.", "Stores and marketplaces.", "Tiendas y marketplaces."),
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
        name: Text::new("Apostas", "Betting", "Apuestas"),
        about: Text::new("Bets e cassinos online.", "Betting sites and online casinos.", "Casas de apuestas y casinos en línea."),
        services: &[
            st("bets-br", Text::new("Bets legalizadas no Brasil (.bet.br)", "Licensed betting in Brazil (.bet.br)", "Apuestas legales en Brasil (.bet.br)"), &["bet.br"]),
            st("bets-other", Text::new("Outras bets", "Other betting sites", "Otras casas de apuestas"), &["bet365.com", "betano.com", "blaze.com", "stake.com", "pixbet.com", "betnacional.com", "esportesdasorte.com"]),
        ],
    },
    Card {
        id: "games",
        name: Text::new("Jogos", "Games", "Juegos"),
        about: Text::new("Jogos online e lojas de jogos.", "Online games and game stores.", "Juegos en línea y tiendas de juegos."),
        services: &[
            s("roblox", "Roblox", &["roblox.com", "rbxcdn.com"]),
            s("epic", "Fortnite / Epic Games", &["epicgames.com", "fortnite.com"]),
            s("freefire", "Free Fire", &["garena.com"]),
            s("steam", "Steam", &["steampowered.com", "steamcommunity.com", "steamstatic.com"]),
        ],
    },
    Card {
        id: "adult",
        name: Text::new("Conteúdo adulto", "Adult content", "Contenido para adultos"),
        about: Text::new("Sites pornográficos.", "Porn sites.", "Sitios pornográficos."),
        services: &[
            s("adult-sites", "Principais sites", &["pornhub.com", "xvideos.com", "xnxx.com", "xhamster.com", "redtube.com", "youporn.com", "onlyfans.com", "chaturbate.com", "stripchat.com"]),
            s("unfiltered-search", "Buscadores sem filtro", &["yandex.com", "yandex.ru", "ya.ru", "yandex.com.br", "search.brave.com", "search.yahoo.com", "ecosia.org", "startpage.com"]),
            Service { id: "nsfw-list", name: Text::new("Lista NSFW (milhares de sites)", "NSFW list (thousands of sites)", "Lista NSFW (miles de sitios)"), domains: &[], list: Some(NSFW_LIST), rewrite: None },
        ],
    },
    Card {
        id: "safesearch",
        name: Text::new("Busca segura", "Safe search", "Búsqueda segura"),
        about: Text::new("Liga a Busca Segura e o Modo restrito sem bloquear os sites.", "Turns on SafeSearch and Restricted Mode without blocking the sites.", "Activa la Búsqueda segura y el Modo restringido sin bloquear los sitios."),
        services: &[
            safe("google-safe", Text::new("Google (Busca Segura)", "Google (SafeSearch)", "Google (Búsqueda segura)"), GOOGLE_HOSTS, "forcesafesearch.google.com"),
            safe("youtube-moderate", Text::new("YouTube restrito (moderado)", "YouTube restricted (moderate)", "YouTube restringido (moderado)"), YOUTUBE_HOSTS, "restrictmoderate.youtube.com"),
            safe("youtube-strict", Text::new("YouTube restrito (rigoroso)", "YouTube restricted (strict)", "YouTube restringido (estricto)"), YOUTUBE_HOSTS, "restrict.youtube.com"),
            safe("bing-safe", Text::new("Bing (SafeSearch)", "Bing (SafeSearch)", "Bing (SafeSearch)"), &["www.bing.com", "bing.com"], "strict.bing.com"),
            safe("ddg-safe", Text::new("DuckDuckGo (Safe Search)", "DuckDuckGo (Safe Search)", "DuckDuckGo (Safe Search)"), &["duckduckgo.com", "www.duckduckgo.com", "start.duckduckgo.com"], "safe.duckduckgo.com"),
        ],
    },
    Card {
        id: "bypass",
        name: Text::new("Burlar o bloqueio", "Getting around the block", "Saltarse el bloqueo"),
        about: Text::new("A lista HaGeZi Bypass já barra DNS por fora e VPNs para todos. Use aqui para barrar só em alguns aparelhos ou horários. Uma VPN já instalada que conecta direto por IP o DNS não consegue barrar.", "The HaGeZi Bypass list already blocks outside DNS and VPNs for everyone. Use this to block them only on some devices or at some hours. DNS cannot block a VPN that is already installed and connects straight to an IP.", "La lista HaGeZi Bypass ya bloquea DNS externos y VPN para todos. Úsala aquí para bloquearlos solo en algunos dispositivos u horarios. El DNS no puede bloquear una VPN ya instalada que se conecta directo por IP."),
        services: &[
            st("doh", Text::new("DNS seguro (navegadores e Android)", "Secure DNS (browsers and Android)", "DNS seguro (navegadores y Android)"), &[
                "use-application-dns.net", "dns.google", "dns.google.com", "cloudflare-dns.com", "one.one.one.one", "quad9.net",
                "adguard-dns.com", "dns.adguard.com", "nextdns.io", "doh.opendns.com", "doh.cleanbrowsing.org", "dns.mullvad.net",
                "doh.dns.sb", "dns.controld.com", "freedns.controld.com",
            ]),
            st("private-relay", Text::new("Retransmissão Privada do iCloud", "iCloud Private Relay", "Relay privado de iCloud"), &["mask.icloud.com", "mask-h2.icloud.com"]),
            st("vpn", Text::new("Apps de VPN e Tor", "VPN and Tor apps", "Apps de VPN y Tor"), &[
                "nordvpn.com", "expressvpn.com", "surfshark.com", "protonvpn.com", "windscribe.com", "tunnelbear.com",
                "hotspotshield.com", "psiphon.ca", "cloudflareclient.com", "cyberghostvpn.com", "privateinternetaccess.com",
                "ipvanish.com", "hide.me", "urban-vpn.com", "torproject.org",
            ]),
        ],
    },
];

/// (exact host, alias target) pairs for the safe search services turned on.
/// With both YouTube levels on, the strict one wins (it comes later).
pub fn rewrite_input(on: &BTreeSet<String>) -> Vec<(String, String)> {
    CATALOG
        .iter()
        .flat_map(|c| c.services)
        .filter(|s| on.contains(s.id))
        .filter_map(|s| s.rewrite.map(|t| (s, t)))
        .flat_map(|(s, t)| s.domains.iter().map(move |d| (d.to_string(), t.to_string())))
        .collect()
}

/// Domains that browsers and phones query to decide whether to skip the
/// network DNS. Blocked, they must answer "does not exist" (NXDOMAIN), not
/// 0.0.0.0: Firefox (use-application-dns.net) and iCloud Private Relay
/// (mask.icloud.com) only back off on a negative answer.
pub const SIGNALS: &[&str] = &["use-application-dns.net", "mask.icloud.com", "mask-h2.icloud.com"];

pub fn is_signal(domain: &str) -> bool {
    SIGNALS.iter().any(|s| domain == *s || domain.ends_with(&format!(".{s}")))
}

pub fn find(id: &str) -> Option<&'static Service> {
    CATALOG.iter().flat_map(|c| c.services).find(|s| s.id == id)
}

/// Ids of the fixed-domain services turned on.
pub async fn enabled(state: &AppState) -> anyhow::Result<BTreeSet<String>> {
    Ok(state.db.setting_get::<BTreeSet<String>>("categories").await?.unwrap_or_default())
}

/// (service name, domain) pairs for the engine's block layer.
pub fn engine_input(on: &BTreeSet<String>, lang: Lang) -> Vec<(String, String)> {
    CATALOG
        .iter()
        .flat_map(|c| c.services)
        .filter(|s| on.contains(s.id) && s.rewrite.is_none())
        .flat_map(move |s| s.domains.iter().map(move |d| (s.name.get(lang).to_string(), d.to_string())))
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
    /// Device IPs the rule applies to; empty = every device.
    #[serde(default)]
    pub devices: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchedAction {
    Allow,
    Block,
}

/// A named set of devices ("Crianças"). Rules name it as "group:<id>".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub devices: Vec<String>,
}

pub const GROUP_PREFIX: &str = "group:";

/// Replaces profile references by the devices in them. A rule that named
/// devices but ends up with none (empty or deleted profile) is dropped: it
/// must never turn into a rule for everyone.
pub fn expand(schedules: &[Schedule], groups: &[Group]) -> Vec<Schedule> {
    schedules
        .iter()
        .filter_map(|s| {
            if s.devices.is_empty() {
                return Some(s.clone());
            }
            let mut ips: Vec<String> = Vec::new();
            for d in &s.devices {
                match d.strip_prefix(GROUP_PREFIX) {
                    Some(id) => ips.extend(groups.iter().filter(|g| g.id == id).flat_map(|g| g.devices.iter().filter(|d| d.parse::<std::net::IpAddr>().is_ok()).cloned())),
                    // a device that is away ("mac:...") has no IP to apply to
                    None if d.parse::<std::net::IpAddr>().is_ok() => ips.push(d.clone()),
                    None => {}
                }
            }
            ips.sort();
            ips.dedup();
            (!ips.is_empty()).then(|| Schedule { devices: ips, ..s.clone() })
        })
        .collect()
}

pub async fn groups(state: &AppState) -> anyhow::Result<Vec<Group>> {
    Ok(state.db.setting_get::<Vec<Group>>("groups").await?.unwrap_or_default())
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

/// Minutes of the day. "24:00" is accepted (1440): the end of a whole-day rule.
pub fn parse_hhmm(s: &str) -> Option<u16> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    ((h < 24 && m < 60) || (h, m) == (24, 0)).then_some(h * 60 + m)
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

pub fn validate_with(s: &Schedule, groups: &[Group]) -> Result<(), Text> {
    let card = CATALOG.iter().any(|c| c.id == s.target);
    match find(&s.target) {
        Some(svc) if svc.list.is_some() => return Err(Text::new("A lista NSFW não tem horário: ela segue o botão", "The NSFW list has no schedule: it follows the switch", "La lista NSFW no tiene horario: sigue el interruptor")),
        None if !card => return Err(Text::new("Cartão ou serviço desconhecido", "Unknown card or service", "Tarjeta o servicio desconocido")),
        _ => {}
    }
    if s.days.is_empty() || s.days.iter().any(|d| !(1..=7).contains(d)) {
        return Err(Text::new("Escolha pelo menos um dia da semana", "Choose at least one day of the week", "Elige al menos un día de la semana"));
    }
    let (from, to) = match (parse_hhmm(&s.from), parse_hhmm(&s.to)) {
        (Some(f), Some(t)) => (f, t),
        _ => return Err(Text::new("Horário inválido. Use HH:MM", "Invalid time. Use HH:MM", "Hora no válida. Usa HH:MM")),
    };
    if from == 24 * 60 {
        return Err(Text::new("O início não pode ser 24:00", "The start cannot be 24:00", "El inicio no puede ser 24:00"));
    }
    if from == to {
        return Err(Text::new("O início e o fim não podem ser iguais", "The start and the end cannot be the same", "El inicio y el fin no pueden ser iguales"));
    }
    for d in &s.devices {
        match d.strip_prefix(GROUP_PREFIX) {
            Some(id) if !groups.iter().any(|g| g.id == id) => return Err(Text::new("Esse perfil não existe mais", "This profile no longer exists", "Ese perfil ya no existe")),
            Some(_) => {}
            None if !crate::devices::valid_key(d) => return Err(Text::new("Aparelho inválido", "Invalid device", "Dispositivo no válido")),
            None => {}
        }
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
/// `device`: Some(ip) looks only at rules naming that device; None at rules for everyone.
fn verdict(schedules: &[Schedule], target: &str, m: Moment, device: Option<&str>) -> Option<bool> {
    let mut out = None;
    let fits = |s: &Schedule| match device {
        Some(ip) => s.devices.iter().any(|d| d == ip),
        None => s.devices.is_empty(),
    };
    for s in schedules.iter().filter(|s| s.target == target && fits(s) && active(s, m)) {
        out = Some(out.unwrap_or(false) || s.action == SchedAction::Block);
    }
    out
}

/// Whether a fixed-domain service is blocked at `m` for a device (None = the
/// network as a whole). Order: service rule for the device, service rule for
/// everyone, card rule for the device, card rule for everyone, the switch.
pub fn blocked_at(on: &BTreeSet<String>, schedules: &[Schedule], service: &str, m: Moment, client: Option<&str>) -> bool {
    let card = card_of(service).map(|c| c.id);
    let mut tiers: Vec<(&str, Option<&str>)> = Vec::new();
    for target in std::iter::once(service).chain(card) {
        if client.is_some() {
            tiers.push((target, client));
        }
        tiers.push((target, None));
    }
    tiers
        .into_iter()
        .find_map(|(target, device)| verdict(schedules, target, m, device))
        .unwrap_or_else(|| on.contains(service))
}

/// Ids of the fixed-domain services blocked at `m` for a device (None = network).
pub fn effective(on: &BTreeSet<String>, schedules: &[Schedule], m: Moment, client: Option<&str>) -> BTreeSet<String> {
    CATALOG
        .iter()
        .flat_map(|c| c.services)
        .filter(|s| s.list.is_none() && blocked_at(on, schedules, s.id, m, client))
        .map(|s| s.id.to_string())
        .collect()
}

/// Devices named in any rule, sorted, once each.
pub fn devices(schedules: &[Schedule]) -> Vec<String> {
    let set: BTreeSet<String> = schedules.iter().flat_map(|s| s.devices.iter().cloned()).collect();
    set.into_iter().collect()
}

/// When a service changes state on its own (within a week), if it ever does.
pub fn next_change(on: &BTreeSet<String>, schedules: &[Schedule], service: &str, from: Moment, client: Option<&str>) -> Option<Moment> {
    let now = blocked_at(on, schedules, service, from, client);
    let mut m = from;
    for _ in 0..7 * 24 * 60 {
        m = m.next();
        if blocked_at(on, schedules, service, m, client) != now {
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

/// Services blocked right now for the network, and for each device named in a rule.
#[derive(Debug, PartialEq)]
pub struct BlockedNow {
    pub network: BTreeSet<String>,
    pub devices: Vec<(String, BTreeSet<String>)>,
}

pub async fn blocked_now(state: &AppState) -> anyhow::Result<BlockedNow> {
    let (on, m) = (enabled(state).await?, now_moment(state));
    let schedules = expand(&schedules(state).await?, &groups(state).await?);
    Ok(BlockedNow {
        network: effective(&on, &schedules, m, None),
        devices: devices(&schedules).into_iter().map(|ip| { let set = effective(&on, &schedules, m, Some(&ip)); (ip, set) }).collect(),
    })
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
        Schedule { target: target.into(), days: days.to_vec(), from: from.into(), to: to.into(), action, devices: vec![] }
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
        let blocked = |m| effective(&social, &s, m, None).contains("instagram");
        assert!(blocked(at(1, "11:59")));
        assert!(!blocked(at(1, "12:00")));
        assert!(!blocked(at(5, "13:29")));
        assert!(blocked(at(1, "13:30")), "o fim não entra");
        assert!(blocked(at(6, "12:30")), "sábado não está na regra");
    }

    #[test]
    fn night_window_crosses_midnight_and_counts_from_the_start_day() {
        let s = [sched("games", &[1], "22:00", "07:00", SchedAction::Block)];
        let blocked = |m| effective(&on(&[]), &s, m, None).contains("roblox");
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
        let now = effective(&social, &s, at(3, "12:30"), None);
        assert!(now.contains("tiktok"));
        assert!(!now.contains("instagram"));
    }

    #[test]
    fn when_two_rules_of_the_same_level_overlap_block_wins() {
        let s = [
            sched("youtube", ALL, "08:00", "18:00", SchedAction::Allow),
            sched("youtube", ALL, "09:00", "10:00", SchedAction::Block),
        ];
        assert!(effective(&on(&[]), &s, at(2, "09:30"), None).contains("youtube"));
        assert!(!effective(&on(&["youtube"]), &s, at(2, "08:30"), None).contains("youtube"));
    }

    #[test]
    fn next_change_points_to_the_end_of_the_window() {
        let social = social_ids();
        let s = [sched("social", WEEKDAYS, "12:00", "13:30", SchedAction::Allow)];
        assert_eq!(next_change(&social, &s, "instagram", at(1, "12:10"), None), Some(at(1, "13:30")));
        assert_eq!(next_change(&social, &s, "instagram", at(5, "14:00"), None), Some(at(1, "12:00")), "sexta à tarde: só na segunda");
        assert_eq!(next_change(&social, &[], "instagram", at(1, "12:10"), None), None, "sem horário não muda sozinho");
    }

    #[test]
    fn invalid_schedules_are_refused() {
        let ok = sched("social", WEEKDAYS, "12:00", "13:30", SchedAction::Allow);
        assert!(validate_with(&ok, &[]).is_ok());
        assert!(validate_with(&Schedule { from: "12:00".into(), to: "12:00".into(), ..ok.clone() }, &[]).is_err());
        assert!(validate_with(&Schedule { from: "25:00".into(), ..ok.clone() }, &[]).is_err());
        assert!(validate_with(&Schedule { days: vec![], ..ok.clone() }, &[]).is_err());
        assert!(validate_with(&Schedule { days: vec![8], ..ok.clone() }, &[]).is_err());
        assert!(validate_with(&Schedule { target: "orkut".into(), ..ok.clone() }, &[]).is_err());
        assert!(validate_with(&Schedule { target: "nsfw-list".into(), ..ok }, &[]).is_err(), "a lista não tem horário");
    }

    fn for_devices(mut s: Schedule, devices: &[&str]) -> Schedule {
        s.devices = devices.iter().map(|d| d.to_string()).collect();
        s
    }
    const KID: Option<&str> = Some("192.168.0.20");
    const PC: Option<&str> = Some("192.168.0.157");
    const OTHER: Option<&str> = Some("192.168.0.30");

    #[test]
    fn a_rule_for_one_device_leaves_the_others_alone() {
        let s = [for_devices(sched("social", ALL, "00:00", "24:00", SchedAction::Block), &["192.168.0.20"])];
        assert!(effective(&on(&[]), &s, at(3, "15:00"), KID).contains("instagram"));
        assert!(!effective(&on(&[]), &s, at(3, "15:00"), OTHER).contains("instagram"));
        assert!(!effective(&on(&[]), &s, at(3, "15:00"), None).contains("instagram"), "a rede segue o botão");
    }

    #[test]
    fn a_device_rule_beats_a_rule_for_everyone_on_the_same_card() {
        let s = [
            sched("social", ALL, "00:00", "24:00", SchedAction::Block),
            for_devices(sched("social", ALL, "00:00", "24:00", SchedAction::Allow), &["192.168.0.157"]),
        ];
        assert!(!effective(&on(&[]), &s, at(1, "10:00"), PC).contains("instagram"), "o PC do Jean é a exceção");
        assert!(effective(&on(&[]), &s, at(1, "10:00"), OTHER).contains("instagram"));
    }

    #[test]
    fn a_service_rule_for_everyone_still_beats_a_card_rule_for_the_device() {
        let s = [
            for_devices(sched("social", ALL, "00:00", "24:00", SchedAction::Allow), &["192.168.0.157"]),
            sched("tiktok", ALL, "00:00", "24:00", SchedAction::Block),
        ];
        assert!(effective(&on(&[]), &s, at(1, "10:00"), PC).contains("tiktok"));
    }

    #[test]
    fn whole_day_runs_from_midnight_to_midnight() {
        let s = [sched("games", &[6, 7], "00:00", "24:00", SchedAction::Block)];
        assert!(effective(&on(&[]), &s, at(6, "00:00"), None).contains("roblox"));
        assert!(effective(&on(&[]), &s, at(7, "23:59"), None).contains("roblox"));
        assert!(!effective(&on(&[]), &s, at(1, "00:00"), None).contains("roblox"));
        assert!(validate_with(&s[0], &[]).is_ok());
        assert!(validate_with(&sched("games", ALL, "24:00", "08:00", SchedAction::Block), &[]).is_err(), "24:00 só vale como fim");
    }

    #[test]
    fn devices_must_be_ip_addresses() {
        let ok = for_devices(sched("social", ALL, "12:00", "13:00", SchedAction::Allow), &["192.168.0.20", "fe80::1"]);
        assert!(validate_with(&ok, &[]).is_ok());
        assert!(validate_with(&for_devices(ok, &["celular do joão"]), &[]).is_err());
    }

    #[test]
    fn devices_named_in_rules_are_listed_once() {
        let s = [
            for_devices(sched("social", ALL, "12:00", "13:00", SchedAction::Allow), &["192.168.0.20", "192.168.0.157"]),
            for_devices(sched("games", ALL, "12:00", "13:00", SchedAction::Allow), &["192.168.0.20"]),
        ];
        assert_eq!(devices(&s), vec!["192.168.0.157".to_string(), "192.168.0.20".to_string()]);
    }

    fn kids() -> Vec<Group> {
        vec![Group { id: "kids".into(), name: "Crianças".into(), devices: vec!["192.168.0.20".into(), "192.168.0.21".into()] }]
    }

    #[test]
    fn a_profile_in_a_rule_means_every_device_in_it() {
        let s = expand(&[for_devices(sched("social", ALL, "00:00", "24:00", SchedAction::Block), &["group:kids"])], &kids());
        assert!(effective(&on(&[]), &s, at(2, "10:00"), Some("192.168.0.21")).contains("instagram"));
        assert!(!effective(&on(&[]), &s, at(2, "10:00"), PC).contains("instagram"));
        assert_eq!(devices(&s), vec!["192.168.0.20".to_string(), "192.168.0.21".to_string()]);
    }

    #[test]
    fn a_rule_whose_profile_is_empty_applies_to_nobody() {
        let empty = vec![Group { id: "kids".into(), name: "Crianças".into(), devices: vec![] }];
        let s = expand(&[for_devices(sched("social", ALL, "00:00", "24:00", SchedAction::Block), &["group:kids"])], &empty);
        assert!(!effective(&on(&[]), &s, at(2, "10:00"), None).contains("instagram"), "nunca vira regra para todos");
        assert!(!effective(&on(&[]), &s, at(2, "10:00"), OTHER).contains("instagram"));
    }

    #[test]
    fn rules_may_name_only_existing_profiles() {
        let r = for_devices(sched("social", ALL, "12:00", "13:00", SchedAction::Allow), &["group:kids"]);
        assert!(validate_with(&r, &kids()).is_ok());
        assert!(validate_with(&r, &[]).is_err());
    }

    fn social_ids() -> BTreeSet<String> {
        CATALOG.iter().find(|c| c.id == "social").unwrap().services.iter().map(|s| s.id.to_string()).collect()
    }
}

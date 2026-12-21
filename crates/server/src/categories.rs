//! Regras > Categorias: ready-made cards (social networks, shopping, adult...)
//! with a switch per service. The services turned on are saved in the setting
//! "categories" and become a block layer in the engine, below the manual rules.

use std::collections::BTreeSet;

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

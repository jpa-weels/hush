//! Second opinion from OpenAI on domains the Automático flags, and on what a
//! recording captured. One verdict per domain, saved for good: a domain with a
//! verdict, a rule of the user or a list entry is never sent again.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use addns_core::engine::Reason;
use arc_swap::ArcSwap;
use async_trait::async_trait;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::now_ms;
use crate::i18n::{Lang, Msg, Text};
use crate::tx;
use crate::state::AppState;

pub const DEFAULT_MODEL: &str = "gpt-6-luna";
const ENDPOINT: &str = "https://api.openai.com/v1";
const BATCH: usize = 50;
const MAX_PENDING: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub enabled: bool,
    pub api_key: String,
    pub model: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self { enabled: false, api_key: String::new(), model: DEFAULT_MODEL.into() }
    }
}

impl AiSettings {
    /// On, with a key: ready to send domains.
    pub fn ready(&self) -> bool {
        self.enabled && !self.api_key.trim().is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Ad,
    Tracker,
    Malware,
    Normal,
    Unsure,
}

impl Category {
    fn as_str(self) -> &'static str {
        match self {
            Category::Ad => "ad",
            Category::Tracker => "tracker",
            Category::Malware => "malware",
            Category::Normal => "normal",
            Category::Unsure => "unsure",
        }
    }
    fn parse(s: &str) -> Category {
        match s {
            "ad" => Category::Ad,
            "tracker" => Category::Tracker,
            "malware" => Category::Malware,
            "normal" => Category::Normal,
            _ => Category::Unsure,
        }
    }
}

/// Where the domain came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Flagged by the Automático (name heuristic).
    Auto,
    /// Captured by a recording in Sites.
    Recording,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Auto => "auto",
            Source::Recording => "recording",
        }
    }
}

/// What the model said about one domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classified {
    pub domain: String,
    pub category: Category,
    pub reason: String,
}

/// A saved decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Verdict {
    pub domain: String,
    pub block: bool,
    pub category: Category,
    pub reason: String,
    pub source: Source,
    pub model: String,
    pub ts_ms: i64,
}

/// Ads, trackers and malware are blocked. When the model is unsure, what the
/// Automático already blocked stays blocked, and a recording blocks nothing.
pub fn blocks(category: Category, source: Source) -> bool {
    match category {
        Category::Ad | Category::Tracker | Category::Malware => true,
        Category::Normal => false,
        Category::Unsure => source == Source::Auto,
    }
}

/// Tokens one request used, as the OpenAI reports them. `cached` is part of `input`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input: u64,
    pub cached: u64,
    pub output: u64,
}

/// What one request to the model brought back.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub verdicts: Vec<Classified>,
    pub usage: Usage,
}

#[async_trait]
pub trait Classifier: Send + Sync {
    async fn classify(&self, model: &str, key: &str, domains: &[String], lang: Lang) -> anyhow::Result<Reply>;
}

/// US$ per million tokens: input, cached input, output (Standard tier, short context).
/// From developers.openai.com/api/docs/pricing, December 2026.
const PRICES: &[(&str, f64, f64, f64)] = &[
    ("gpt-6-luna", 0.10, 0.01, 0.50),
    ("gpt-6-sol", 2.00, 0.20, 10.00),
    ("gpt-6-astra", 10.00, 1.00, 50.00),
    ("gpt-6.1-terra", 1.00, 0.05, 5.00),
    ("gpt-6.1-sol", 2.00, 0.10, 10.00),
    ("gpt-6.2-sol", 2.00, 0.10, 10.00),
    ("gpt-6.2-astra", 8.00, 0.40, 40.00),
    ("gpt-6.3-astra", 8.00, 0.40, 40.00),
    ("gpt-5.6-luna", 0.20, 0.02, 1.20),
    ("gpt-5.6-terra", 2.00, 0.20, 12.00),
    ("gpt-5.6-sol", 5.00, 0.50, 30.00),
    ("gpt-5.5", 5.00, 0.50, 30.00),
    ("gpt-5.4", 2.50, 0.25, 15.00),
    ("gpt-5.4-mini", 0.75, 0.075, 4.50),
    ("gpt-5.4-nano", 0.20, 0.02, 1.25),
    ("gpt-5.2", 1.75, 0.175, 14.00),
    ("gpt-5.1", 1.25, 0.125, 10.00),
    ("gpt-4.1", 2.00, 0.50, 8.00),
    ("gpt-4.1-mini", 0.40, 0.10, 1.60),
    ("gpt-4o", 2.50, 1.25, 10.00),
    ("gpt-4o-mini", 0.15, 0.075, 0.60),
];

/// Price of a model, also for dated versions ("gpt-6-luna-2026-12-01").
fn price(model: &str) -> Option<(f64, f64, f64)> {
    let m = model.trim().to_ascii_lowercase();
    PRICES
        .iter()
        .filter(|(name, ..)| m == *name || m.strip_prefix(name).is_some_and(|rest| rest.starts_with('-') && rest[1..].starts_with(|c: char| c.is_ascii_digit())))
        .max_by_key(|(name, ..)| name.len())
        .map(|&(_, i, c, o)| (i, c, o))
}

/// What the tokens cost in US$, or None when the model's price is unknown.
pub fn cost_usd(model: &str, u: &Usage) -> Option<f64> {
    let (i, c, o) = price(model)?;
    let fresh = u.input.saturating_sub(u.cached) as f64;
    Some((fresh * i + u.cached as f64 * c + u.output as f64 * o) / 1_000_000.0)
}

const INSTRUCTIONS: &str = "Você classifica nomes de domínio vistos no DNS de uma casa, para um bloqueador de anúncios. \
Para cada domínio, escolha uma categoria: \
ad (serve anúncios), tracker (rastreamento, telemetria, analytics, pixels de marketing), \
malware (golpe, phishing, malware, mineração), \
normal (serviço que sites e apps precisam para funcionar), \
unsure (não dá para saber pelo nome e pelo que você conhece). \
Login, notificações push, atualizações, certificados (OCSP), CDNs, APIs de aplicativos, mapas, lojas de apps, \
e-mail e armazenamento são normal, mesmo de empresas que também fazem anúncios. \
Bloquear um serviço necessário quebra a internet da casa: só use ad, tracker ou malware quando tiver certeza. \
Devolva todos os domínios recebidos, escritos igual. ";

fn reason_language(lang: Lang) -> &'static str {
    match lang {
        Lang::Pt => "O motivo vai em português do Brasil, curto (até 12 palavras).",
        Lang::En => "Write the reason in English, short (up to 12 words).",
        Lang::Es => "Escribe el motivo en español, corto (hasta 12 palabras).",
    }
}

/// Body for POST /v1/responses with a strict JSON schema.
pub fn request_body(model: &str, domains: &[String], lang: Lang) -> Value {
    json!({
        "model": model,
        "store": false,
        "input": [
            { "role": "system", "content": format!("{INSTRUCTIONS}{}", reason_language(lang)) },
            { "role": "user", "content": format!("Domínios:\n{}", domains.join("\n")) }
        ],
        "text": { "format": {
            "type": "json_schema",
            "name": "dns_verdicts",
            "strict": true,
            "schema": {
                "type": "object",
                "properties": { "verdicts": { "type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "domain": { "type": "string" },
                        "category": { "type": "string", "enum": ["ad", "tracker", "malware", "normal", "unsure"] },
                        "reason": { "type": "string" }
                    },
                    "required": ["domain", "category", "reason"],
                    "additionalProperties": false
                }}},
                "required": ["verdicts"],
                "additionalProperties": false
            }
        }}
    })
}

/// Reads the verdicts and the tokens used out of a Responses API reply.
pub fn parse_response(body: &Value) -> anyhow::Result<Reply> {
    if body["status"] == "incomplete" {
        let why = body["incomplete_details"]["reason"].as_str().unwrap_or("?");
        anyhow::bail!("a resposta da OpenAI veio incompleta ({why})");
    }
    let mut text = String::new();
    for item in body["output"].as_array().into_iter().flatten().filter(|i| i["type"] == "message") {
        for c in item["content"].as_array().into_iter().flatten() {
            match c["type"].as_str() {
                Some("output_text") => text.push_str(c["text"].as_str().unwrap_or_default()),
                Some("refusal") => anyhow::bail!("a OpenAI recusou analisar"),
                _ => {}
            }
        }
    }
    #[derive(Deserialize)]
    struct Out {
        verdicts: Vec<Classified>,
    }
    let out: Out = serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("resposta da OpenAI fora do formato: {e}"))?;
    let u = &body["usage"];
    let usage = Usage {
        input: u["input_tokens"].as_u64().unwrap_or(0),
        cached: u["input_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0),
        output: u["output_tokens"].as_u64().unwrap_or(0),
    };
    Ok(Reply { verdicts: out.verdicts, usage })
}

/// Text models from GET /v1/models, sorted.
pub fn parse_models(body: &Value) -> Vec<String> {
    const SKIP: &[&str] = &["image", "realtime", "audio", "tts", "transcribe", "search", "embedding"];
    let mut ids: Vec<String> = body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str())
        .filter(|id| id.starts_with("gpt-") && !SKIP.iter().any(|s| id.contains(s)))
        .map(String::from)
        .collect();
    ids.sort();
    ids
}

fn http_error(status: reqwest::StatusCode, body: &[u8]) -> anyhow::Error {
    let msg = serde_json::from_slice::<Value>(body).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_default();
    match status.as_u16() {
        401 => Msg(Text::new("A OpenAI recusou a chave. Confira em Configurações", "OpenAI refused the key. Check it in Settings", "OpenAI rechazó la clave. Revísala en Configuración")).into(),
        429 => Msg(tx!("Limite ou crédito da OpenAI esgotado. {}", "OpenAI limit or credit used up. {}", "Límite o crédito de OpenAI agotado. {}", msg)).into(),
        _ => Msg(tx!("A OpenAI respondeu {}. {}", "OpenAI answered {}. {}", "OpenAI respondió {}. {}", status, msg)).into(),
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(90)).build().unwrap_or_default()
}

/// The real thing: HTTPS to api.openai.com.
pub struct OpenAi;

#[async_trait]
impl Classifier for OpenAi {
    async fn classify(&self, model: &str, key: &str, domains: &[String], lang: Lang) -> anyhow::Result<Reply> {
        let resp = client()
            .post(format!("{ENDPOINT}/responses"))
            .bearer_auth(key.trim())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(serde_json::to_vec(&request_body(model, domains, lang))?)
            .send()
            .await
            .map_err(|e| Msg(tx!("Não consegui falar com a OpenAI: {}", "Could not reach OpenAI: {}", "No pude hablar con OpenAI: {}", e)))?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if !status.is_success() {
            return Err(http_error(status, &bytes));
        }
        parse_response(&serde_json::from_slice(&bytes)?)
    }
}

/// Models the key can use (for the select in Configurações).
pub async fn list_models(key: &str) -> anyhow::Result<Vec<String>> {
    let resp = client()
        .get(format!("{ENDPOINT}/models"))
        .bearer_auth(key.trim())
        .send()
        .await
        .map_err(|e| Msg(tx!("Não consegui falar com a OpenAI: {}", "Could not reach OpenAI: {}", "No pude hablar con OpenAI: {}", e)))?;
    let status = resp.status();
    let bytes = resp.bytes().await?;
    if !status.is_success() {
        return Err(http_error(status, &bytes));
    }
    Ok(parse_models(&serde_json::from_slice(&bytes)?))
}

/// Live AI state, inside AppState.
pub struct Ai {
    settings: ArcSwap<AiSettings>,
    /// domain -> blocked? Read on every DNS query.
    verdicts: RwLock<HashMap<String, bool>>,
    pending: Mutex<(VecDeque<String>, HashSet<String>)>,
    classifier: ArcSwap<Box<dyn Classifier>>,
    last_error: Mutex<Option<String>>,
}

impl Default for Ai {
    fn default() -> Self {
        Ai {
            settings: ArcSwap::from_pointee(AiSettings::default()),
            verdicts: RwLock::new(HashMap::new()),
            pending: Mutex::new((VecDeque::new(), HashSet::new())),
            classifier: ArcSwap::from_pointee(Box::new(OpenAi) as Box<dyn Classifier>),
            last_error: Mutex::new(None),
        }
    }
}

impl Ai {
    pub fn settings(&self) -> Arc<AiSettings> {
        self.settings.load_full()
    }

    pub fn set_settings(&self, s: AiSettings) {
        self.settings.store(Arc::new(s));
    }

    pub fn set_classifier(&self, c: Box<dyn Classifier>) {
        self.classifier.store(Arc::new(c));
    }

    /// Some(true) = blocked by the AI, Some(false) = released, None = no verdict.
    pub fn lookup(&self, domain: &str) -> Option<bool> {
        self.verdicts.read().unwrap_or_else(|e| e.into_inner()).get(domain).copied()
    }

    pub fn verdict_count(&self) -> usize {
        self.verdicts.read().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Queues a domain flagged by the Automático, once, while the AI is ready.
    pub fn enqueue(&self, domain: &str) {
        if !self.settings.load().ready() || self.lookup(domain).is_some() {
            return;
        }
        let mut p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if p.0.len() < MAX_PENDING && p.1.insert(domain.to_string()) {
            p.0.push_back(domain.to_string());
        }
    }

    pub fn take_pending(&self, max: usize) -> Vec<String> {
        let mut p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let n = max.min(p.0.len());
        let out: Vec<String> = p.0.drain(..n).collect();
        for d in &out {
            p.1.remove(d);
        }
        out
    }

    pub fn pending_len(&self) -> usize {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).0.len()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_error(&self, e: Option<String>) {
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = e;
    }

    fn remember(&self, domain: &str, block: bool) {
        self.verdicts.write().unwrap_or_else(|e| e.into_inner()).insert(domain.to_string(), block);
    }

    fn forget(&self, domain: &str) {
        self.verdicts.write().unwrap_or_else(|e| e.into_inner()).remove(domain);
    }

    fn forget_all(&self) {
        self.verdicts.write().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// Loads settings and saved verdicts at startup.
pub async fn load(state: &AppState) -> anyhow::Result<()> {
    if let Some(s) = state.db.setting_get::<AiSettings>("ai").await? {
        state.ai.set_settings(s);
    }
    let rows: Vec<(String, bool)> = state
        .db
        .call(|c| {
            let mut st = c.prepare("SELECT domain, block FROM ai_verdicts")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?;
    for (d, b) in rows {
        state.ai.remember(&d, b);
    }
    Ok(())
}

pub async fn save_settings(state: &AppState, s: AiSettings) -> anyhow::Result<()> {
    state.db.setting_set("ai", &s).await?;
    state.ai.set_settings(s);
    Ok(())
}

/// Erases one domain's verdict.
pub async fn forget(state: &AppState, domain: &str) -> anyhow::Result<()> {
    let d = domain.to_string();
    state.db.call(move |c| c.execute("DELETE FROM ai_verdicts WHERE domain = ?1", [d])).await?;
    state.ai.forget(domain);
    Ok(())
}

/// Erases every verdict (the domains get analyzed again).
pub async fn clear_verdicts(state: &AppState) -> anyhow::Result<()> {
    state.db.call(|c| c.execute("DELETE FROM ai_verdicts", [])).await?;
    state.ai.forget_all();
    Ok(())
}

fn normalize(d: &str) -> String {
    d.trim().trim_end_matches('.').to_ascii_lowercase()
}

async fn saved(state: &AppState, domains: Vec<String>) -> anyhow::Result<Vec<Verdict>> {
    state
        .db
        .call(move |c| {
            let mut st = c.prepare("SELECT domain, block, category, reason, source, model, ts_ms FROM ai_verdicts WHERE domain = ?1")?;
            let mut out = vec![];
            for d in &domains {
                if let Some(v) = st
                    .query_map([d], |r| {
                        let source: String = r.get(4)?;
                        Ok(Verdict {
                            domain: r.get(0)?,
                            block: r.get(1)?,
                            category: Category::parse(&r.get::<_, String>(2)?),
                            reason: r.get(3)?,
                            source: if source == "auto" { Source::Auto } else { Source::Recording },
                            model: r.get(5)?,
                            ts_ms: r.get(6)?,
                        })
                    })?
                    .next()
                {
                    out.push(v?);
                }
            }
            Ok(out)
        })
        .await
}

/// Sends the domains that still need it to the AI, saves the verdicts and
/// returns the verdicts of every requested domain (new and saved).
/// Skipped: rules of the user, list entries, domains with a verdict.
pub async fn review(state: &AppState, domains: Vec<String>, source: Source) -> anyhow::Result<Vec<Verdict>> {
    let settings = state.ai.settings();
    if !settings.ready() {
        return Err(Msg(Text::new("Ligue a IA e cole a chave da OpenAI em Configurações", "Turn on the AI and paste the OpenAI key in Settings", "Activa la IA y pega la clave de OpenAI en Configuración")).into());
    }
    let mut seen = HashSet::new();
    let wanted: Vec<String> = domains.iter().map(|d| normalize(d)).filter(|d| !d.is_empty() && seen.insert(d.clone())).collect();
    let engine = state.engine.load();
    let todo: Vec<String> = wanted
        .iter()
        .filter(|d| state.ai.lookup(d).is_none())
        .filter(|d| !matches!(engine.decide(d).reason, Reason::ManualAllow | Reason::ManualBlock | Reason::Category { .. } | Reason::List { .. } | Reason::ListException { .. }))
        .cloned()
        .collect();

    let classifier = state.ai.classifier.load_full();
    for chunk in todo.chunks(BATCH) {
        let reply = match classifier.classify(&settings.model, &settings.api_key, chunk, state.lang.get()).await {
            Ok(r) => r,
            Err(e) => {
                state.ai.set_error(Some(format!("{e:#}")));
                return Err(e);
            }
        };
        state.ai.set_error(None);
        let (found, usage) = (reply.verdicts, reply.usage);
        let asked: HashSet<&String> = chunk.iter().collect();
        let now = now_ms();
        let rows: Vec<Verdict> = found
            .into_iter()
            .filter_map(|c| {
                let domain = normalize(&c.domain);
                asked.contains(&domain).then(|| Verdict {
                    block: blocks(c.category, source),
                    domain,
                    category: c.category,
                    reason: c.reason.chars().take(200).collect(),
                    source,
                    model: settings.model.clone(),
                    ts_ms: now,
                })
            })
            .collect();
        let to_save = rows.clone();
        let model = settings.model.clone();
        state
            .db
            .call(move |c| {
                let tx = c.transaction()?;
                tx.execute(
                    "INSERT INTO ai_usage (ts_ms, model, input_tokens, cached_tokens, output_tokens) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![now, model, usage.input as i64, usage.cached as i64, usage.output as i64],
                )?;
                for v in &to_save {
                    tx.execute(
                        "INSERT OR REPLACE INTO ai_verdicts (domain, block, category, reason, source, model, ts_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![v.domain, v.block, v.category.as_str(), v.reason, v.source.as_str(), v.model, v.ts_ms],
                    )?;
                }
                tx.commit()
            })
            .await?;
        for v in &rows {
            state.ai.remember(&v.domain, v.block);
        }
    }
    saved(state, wanted).await
}

/// Every few seconds, sends what the Automático flagged.
pub fn spawn_worker(state: Arc<AppState>) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if !state.ai.settings().ready() {
                continue;
            }
            let batch = state.ai.take_pending(BATCH);
            if batch.is_empty() {
                continue;
            }
            if let Err(e) = review(&state, batch, Source::Auto).await {
                tracing::warn!("revisão pela IA falhou: {e:#}");
                // The domains come back to the line on their next query.
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
        }
    });
}

/// Tokens and cost of one period.
#[derive(Debug, Default, Serialize)]
pub struct Spent {
    pub requests: u64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// Only the models with a known price.
    pub usd: f64,
}

/// What the AI cost in the last 24 hours, the last 30 days and since the start,
/// plus the models used that have no known price.
#[derive(Debug, Serialize)]
pub struct Spending {
    pub day: Spent,
    pub month: Spent,
    pub total: Spent,
    pub unpriced: Vec<String>,
}

pub async fn spending(state: &AppState) -> anyhow::Result<Spending> {
    let now = now_ms();
    let rows: Vec<(String, i64, Usage, u64)> = state
        .db
        .call(|c| {
            let mut st = c.prepare(
                "SELECT model, MAX(ts_ms), SUM(input_tokens), SUM(cached_tokens), SUM(output_tokens), COUNT(*) FROM ai_usage
                 GROUP BY model, CASE WHEN ts_ms >= ?1 THEN 0 WHEN ts_ms >= ?2 THEN 1 ELSE 2 END",
            )?;
            let r = st.query_map(params![now_ms() - 86_400_000, now_ms() - 30 * 86_400_000], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    Usage { input: r.get::<_, i64>(2)? as u64, cached: r.get::<_, i64>(3)? as u64, output: r.get::<_, i64>(4)? as u64 },
                    r.get::<_, i64>(5)? as u64,
                ))
            })?;
            r.collect::<rusqlite::Result<Vec<_>>>()
        })
        .await?;
    let mut out = Spending { day: Spent::default(), month: Spent::default(), total: Spent::default(), unpriced: vec![] };
    for (model, last, u, n) in rows {
        let usd = cost_usd(&model, &u);
        if usd.is_none() && !out.unpriced.contains(&model) {
            out.unpriced.push(model.clone());
        }
        let mut periods = vec![&mut out.total];
        if last >= now - 30 * 86_400_000 {
            periods.push(&mut out.month);
        }
        if last >= now - 86_400_000 {
            periods.push(&mut out.day);
        }
        for p in periods {
            p.requests += n;
            p.input_tokens += u.input;
            p.cached_tokens += u.cached;
            p.output_tokens += u.output;
            p.usd += usd.unwrap_or(0.0);
        }
    }
    out.unpriced.sort();
    Ok(out)
}

/// Commercial dollar quote (no key needed). Only "USD-BRL" goes out, nothing about the house.
const USD_BRL_URL: &str = "https://economia.awesomeapi.com.br/json/last/USD-BRL";
const USD_BRL_KEY: &str = "usd_brl";
const USD_BRL_EVERY: Duration = Duration::from_secs(6 * 3600);

/// R$ per US$ and when it was fetched.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct UsdBrl {
    pub rate: f64,
    pub ts_ms: i64,
}

/// The selling price ("ask") of the quote.
pub fn parse_usd_brl(body: &Value) -> Option<f64> {
    let ask = &body["USDBRL"]["ask"];
    let rate = ask.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| ask.as_f64())?;
    (rate.is_finite() && rate > 0.0 && rate < 1000.0).then_some(rate)
}

pub async fn save_usd_brl(state: &AppState, rate: f64, ts_ms: i64) -> anyhow::Result<()> {
    state.db.setting_set(USD_BRL_KEY, &UsdBrl { rate, ts_ms }).await
}

pub async fn usd_brl(state: &AppState) -> anyhow::Result<Option<UsdBrl>> {
    state.db.setting_get(USD_BRL_KEY).await
}

async fn fetch_usd_brl() -> anyhow::Result<f64> {
    let resp = reqwest::Client::builder().timeout(Duration::from_secs(15)).build()?.get(USD_BRL_URL).send().await?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("a cotação respondeu {status}");
    }
    parse_usd_brl(&serde_json::from_slice::<Value>(&resp.bytes().await?)?).ok_or_else(|| anyhow::anyhow!("cotação fora do formato"))
}

/// Keeps the dollar rate fresh while there is an OpenAI key: on start and every 6 hours.
/// A failure keeps the last rate.
pub fn spawn_usd_brl(state: Arc<AppState>) {
    tokio::spawn(async move {
        loop {
            if !state.ai.settings().api_key.trim().is_empty() {
                let stale = match usd_brl(&state).await {
                    Ok(Some(q)) => now_ms() - q.ts_ms >= USD_BRL_EVERY.as_millis() as i64,
                    _ => true,
                };
                if stale {
                    match fetch_usd_brl().await {
                        Ok(rate) => {
                            if let Err(e) = save_usd_brl(&state, rate, now_ms()).await {
                                tracing::warn!("não consegui guardar a cotação do dólar: {e:#}");
                            }
                        }
                        Err(e) => tracing::warn!("não consegui buscar a cotação do dólar: {e:#}"),
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(600)).await;
        }
    });
}

//! Configurações > Backup: the whole setup as one JSON file, and restoring it.
//! Never carries the OpenAI key, users or sessions.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::auth::AuthUser;
use super::config_routes::UPSTREAM_TIMEOUT;
use super::{ApiError, ApiResult, ApiState};
use crate::ai::{self, AiSettings};
use crate::categories::{self, Group, Schedule};
use crate::db::now_ms;
use crate::i18n::{text_of, Text};
use crate::tx;
use crate::db::repo::RuleKind;
use crate::state::RuntimeSettings;
use crate::updater::{list_path, rebuild_engine, update_list};
use crate::upstream::{FallbackForwarder, UpstreamConfig};
use addns_core::domain::normalize;

const APP: &str = "hush";
const VERSION: u32 = 1;
const NOT_OURS: Text = Text::new("Esse arquivo não é uma configuração do Hush", "This file is not a Hush configuration", "Este archivo no es una configuración de Hush");

fn bad(msg: Text) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, msg)
}

#[derive(Serialize, Deserialize)]
pub struct BRule {
    kind: RuleKind,
    domain: String,
}

#[derive(Serialize, Deserialize)]
pub struct BList {
    name: String,
    url: String,
    enabled: bool,
}

#[derive(Serialize, Deserialize)]
pub struct BClient {
    ip: String,
    name: String,
}

#[derive(Serialize, Deserialize)]
pub struct BMac {
    mac: String,
    key: String,
}

#[derive(Serialize, Deserialize)]
pub struct BAi {
    enabled: bool,
    model: String,
}

#[derive(Serialize, Deserialize)]
pub struct Backup {
    app: String,
    version: u32,
    #[serde(default)]
    exported_ms: i64,
    rules: Vec<BRule>,
    lists: Vec<BList>,
    upstreams: Vec<UpstreamConfig>,
    clients: Vec<BClient>,
    settings: RuntimeSettings,
    categories: BTreeSet<String>,
    schedules: Vec<Schedule>,
    groups: Vec<Group>,
    ai: BAi,
    /// Domains taken off the Automático.
    #[serde(default)]
    auto_ignore: Vec<String>,
    /// Which MAC each device has, so names and rules follow it after a restore.
    #[serde(default)]
    macs: Vec<BMac>,
}

pub async fn backup_get(_: AuthUser, State(api): State<Arc<ApiState>>) -> ApiResult<Json<Backup>> {
    let s = &api.app;
    let ai = s.ai.settings();
    Ok(Json(Backup {
        app: APP.into(),
        version: VERSION,
        exported_ms: now_ms(),
        rules: s.db.rules_all().await?.into_iter().map(|r| BRule { kind: r.kind, domain: r.domain }).collect(),
        lists: s.db.lists_all().await?.into_iter().map(|l| BList { name: l.name, url: l.url, enabled: l.enabled }).collect(),
        upstreams: s.db.upstreams_all().await?,
        clients: s.db.clients_all().await?.into_iter().filter_map(|c| Some(BClient { ip: c.ip, name: c.name? })).collect(),
        settings: (**s.settings.load()).clone(),
        categories: categories::enabled(s).await?,
        schedules: categories::schedules(s).await?,
        groups: categories::groups(s).await?,
        ai: BAi { enabled: ai.enabled, model: ai.model.clone() },
        auto_ignore: s.db.setting_get::<Vec<String>>("auto_ignore").await?.unwrap_or_default(),
        macs: crate::devices::bindings(s).await?.into_iter().map(|(mac, key)| BMac { mac, key }).collect(),
    }))
}

/// Checks everything first; on any problem nothing is changed.
fn validate(b: &mut Backup) -> Result<(), ApiError> {
    if b.app != APP {
        return Err(bad(NOT_OURS));
    }
    if b.version > VERSION {
        return Err(bad(Text::new("Essa configuração veio de uma versão mais nova do Hush. Atualize antes de restaurar", "This configuration comes from a newer version of Hush. Update before restoring", "Esta configuración viene de una versión más nueva de Hush. Actualiza antes de restaurar")));
    }
    for r in &mut b.rules {
        r.domain = normalize(&r.domain).ok_or_else(|| bad(tx!("Domínio inválido no arquivo: {}", "Invalid domain in the file: {}", "Dominio no válido en el archivo: {}", r.domain)))?;
    }
    for l in &b.lists {
        if l.name.trim().is_empty() || !(l.url.starts_with("http://") || l.url.starts_with("https://")) {
            return Err(bad(tx!("Lista inválida no arquivo: {}", "Invalid list in the file: {}", "Lista no válida en el archivo: {}", l.name)));
        }
    }
    if b.upstreams.is_empty() {
        return Err(bad(Text::new("O arquivo não tem nenhum DNS de saída", "The file has no upstream DNS", "El archivo no tiene ningún DNS de salida")));
    }
    for c in &b.clients {
        if !crate::devices::valid_key(&c.ip) {
            return Err(bad(tx!("IP inválido no arquivo: {}", "Invalid IP in the file: {}", "IP no válida en el archivo: {}", c.ip)));
        }
    }
    for g in &b.groups {
        if let Some(d) = g.devices.iter().find(|d| !crate::devices::valid_key(d)) {
            return Err(bad(tx!("Aparelho inválido no arquivo: {}", "Invalid device in the file: {}", "Dispositivo no válido en el archivo: {}", d)));
        }
    }
    for m in &b.macs {
        if crate::devices::normalize_mac(&m.mac).as_deref() != Some(m.mac.as_str()) || !crate::devices::valid_key(&m.key) {
            return Err(bad(tx!("Aparelho inválido no arquivo: {}", "Invalid device in the file: {}", "Dispositivo no válido en el archivo: {}", m.mac)));
        }
    }
    let s = &b.settings;
    if s.allowed_nets.is_empty() || s.rate_limit == 0 || s.retention_days == 0 || s.list_interval_h == 0 {
        return Err(bad(Text::new("As configurações do arquivo estão incompletas", "The settings in the file are incomplete", "Los ajustes del archivo están incompletos")));
    }
    if let Some(id) = b.categories.iter().find(|id| categories::find(id).is_none()) {
        return Err(bad(tx!("Serviço desconhecido no arquivo: {}", "Unknown service in the file: {}", "Servicio desconocido en el archivo: {}", id)));
    }
    for sc in &b.schedules {
        categories::validate_with(sc, &b.groups).map_err(bad)?;
    }
    if b.ai.model.trim().is_empty() {
        b.ai.model = AiSettings::default().model;
    }
    Ok(())
}

pub async fn backup_put(_: AuthUser, State(api): State<Arc<ApiState>>, Json(raw): Json<serde_json::Value>) -> ApiResult<StatusCode> {
    if raw.get("app").and_then(|v| v.as_str()) != Some(APP) {
        return Err(bad(NOT_OURS));
    }
    let mut b: Backup = serde_json::from_value(raw).map_err(|_| bad(Text::new("O arquivo está incompleto ou foi alterado", "The file is incomplete or was changed", "El archivo está incompleto o fue modificado")))?;
    validate(&mut b)?;
    let fwd = FallbackForwarder::new(b.upstreams.clone(), UPSTREAM_TIMEOUT).map_err(|e| bad(text_of(&e)))?;
    let s = &api.app;

    let settings = vec![
        ("runtime", serde_json::to_string(&b.settings).map_err(anyhow::Error::from)?),
        ("categories", serde_json::to_string(&b.categories).map_err(anyhow::Error::from)?),
        ("schedules", serde_json::to_string(&b.schedules).map_err(anyhow::Error::from)?),
        ("groups", serde_json::to_string(&b.groups).map_err(anyhow::Error::from)?),
        ("auto_ignore", serde_json::to_string(&b.auto_ignore).map_err(anyhow::Error::from)?),
    ];

    // lists: keep the ones whose address is in the file (their download stays), drop the rest
    let keep: BTreeSet<String> = b.lists.iter().map(|l| l.url.clone()).collect();
    let old = s.db.lists_all().await?;
    for l in old.iter().filter(|l| !keep.contains(&l.url)) {
        s.db.list_delete(l.id).await?;
        let _ = std::fs::remove_file(list_path(s, l.id));
    }
    let mut fresh = Vec::new();
    for l in &b.lists {
        let id = match old.iter().find(|o| o.url == l.url) {
            Some(o) => o.id,
            None => {
                let id = s.db.list_insert(l.name.trim(), &l.url).await?;
                fresh.push(id);
                id
            }
        };
        s.db.list_set_enabled(id, l.enabled).await?;
    }

    let rules: Vec<(RuleKind, String)> = b.rules.iter().map(|r| (r.kind, r.domain.clone())).collect();
    let clients: Vec<(String, String)> = b.clients.iter().map(|c| (c.ip.clone(), c.name.trim().to_string())).collect();
    let macs: Vec<(String, String)> = b.macs.iter().map(|m| (m.mac.clone(), m.key.clone())).collect();
    s.db.call(move |c| {
        let tx = c.transaction()?;
        tx.execute("DELETE FROM rules", [])?;
        let now = now_ms();
        for (kind, domain) in &rules {
            tx.execute("INSERT OR IGNORE INTO rules (kind, domain, created) VALUES (?1, ?2, ?3)", params![kind.as_str(), domain, now])?;
        }
        for (ip, name) in &clients {
            tx.execute(
                "INSERT INTO clients (ip, name) VALUES (?1, ?2) ON CONFLICT(ip) DO UPDATE SET name = excluded.name",
                params![ip, name],
            )?;
            tx.execute("DELETE FROM client_hidden WHERE ip = ?1", [ip])?;
        }
        for (mac, key) in &macs {
            tx.execute("INSERT INTO client_macs (mac, key) VALUES (?1, ?2) ON CONFLICT(mac) DO UPDATE SET key = excluded.key", params![mac, key])?;
        }
        for (key, value) in &settings {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        tx.commit()
    })
    .await?;
    s.db.upstreams_replace(b.upstreams).await?;
    s.set_forwarder(Box::new(fwd));
    s.settings.store(Arc::new(b.settings));
    let key = s.ai.settings().api_key.clone();
    ai::save_settings(s, AiSettings { enabled: b.ai.enabled, api_key: key, model: b.ai.model }).await?;
    rebuild_engine(s).await?;

    // new lists download in the background; the engine is rebuilt when they arrive
    if !fresh.is_empty() {
        let app = Arc::clone(&api.app);
        tokio::spawn(async move {
            for id in fresh {
                let _ = update_list(&app, id).await;
            }
            let _ = rebuild_engine(&app).await;
        });
    }
    Ok(StatusCode::NO_CONTENT)
}


//! Blocklist downloads and engine rebuilds.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::db::repo::RuleKind;
use crate::i18n::Text;
use crate::state::AppState;
use crate::tx;
use addns_core::engine::{Engine, EngineInput, ListId};
use addns_core::lists::{in_use, parse_list};

const MAX_BYTES: usize = 50 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);

pub fn list_path(state: &AppState, id: ListId) -> PathBuf {
    state.data_dir.join("lists").join(format!("{id}.txt"))
}

/// Rebuilds the engine from enabled lists on disk, manual rules and auto settings.
pub async fn rebuild_engine(state: &AppState) -> anyhow::Result<()> {
    let _guard = state.rebuild_lock.lock().await;
    let lists = state.db.lists_all().await?;
    let rules = state.db.rules_all().await?;
    let auto = state.settings.load().auto;
    let auto_ignore: Vec<String> = state.db.setting_get::<Vec<String>>("auto_ignore").await?.unwrap_or_default();
    let now = crate::categories::blocked_now(state).await?;
    let lang = state.lang.get();
    let category_block = crate::categories::engine_input(&now.network, lang);
    let category_by_client: Vec<_> = now.devices.iter().map(|(ip, set)| (ip.clone(), crate::categories::engine_input(set, lang))).collect();
    let rewrite = crate::categories::rewrite_input(&now.network);
    let rewrite_by_client: Vec<_> = now.devices.iter().map(|(ip, set)| (ip.clone(), crate::categories::rewrite_input(set))).collect();
    // Enabled lists in the order they were turned on (each domain counts for the first one),
    // then the disabled ones.
    let order = state.db.lists_enabled_order().await?;
    let mut paths: Vec<(ListId, bool, PathBuf)> = order.iter().map(|id| (*id, true, list_path(state, *id))).collect();
    paths.extend(lists.iter().filter(|l| !order.contains(&l.id)).map(|l| (l.id, false, list_path(state, l.id))));
    let (engine, counts) = tokio::task::spawn_blocking(move || {
        let mut input = EngineInput { auto, auto_ignore, category_block, category_by_client, rewrite, rewrite_by_client, ..Default::default() };
        let mut disabled = Vec::new();
        for (id, enabled, path) in paths {
            if let Ok(text) = std::fs::read_to_string(&path) {
                let parsed = parse_list(&text);
                if enabled {
                    input.lists.push((id, parsed));
                } else {
                    disabled.push((id, parsed));
                }
            }
        }
        let on: Vec<_> = input.lists.iter().map(|(id, l)| (*id, l)).collect();
        let off: Vec<_> = disabled.iter().map(|(id, l)| (*id, l)).collect();
        let counts = in_use(&on, &off);
        drop(disabled);
        for r in rules {
            match r.kind {
                RuleKind::Block => input.manual_block.push(r.domain),
                RuleKind::Allow => input.manual_allow.push(r.domain),
            }
        }
        (Engine::build(input), counts)
    })
    .await?;
    tracing::info!("regras carregadas: {}", engine.rule_count());
    state.engine.store(Arc::new(engine));
    state.list_in_use.store(Arc::new(counts));
    Ok(())
}

/// Downloads one list. On failure the previous copy stays and the error is stored.
/// The error is stored in the language of the install at that moment.
pub async fn update_list(state: &AppState, id: ListId) -> Result<usize, Text> {
    let row = state.db.list_get(id).await.map_err(|e| Text::same(e.to_string()))?.ok_or(Text::new("Lista não encontrada", "List not found", "Lista no encontrada"))?;
    let result = download(&row.url).await.and_then(|text| {
        let parsed = parse_list(&text);
        let n = parsed.block.len() + parsed.allow.len();
        if n == 0 {
            Err(Text::new("O endereço não devolveu nenhuma regra válida", "The address returned no valid rule", "La dirección no devolvió ninguna regla válida"))
        } else {
            Ok((text, n))
        }
    });
    match result {
        Ok((text, n)) => {
            let path = list_path(state, id);
            save(&path, &text).map_err(|e| tx!("Não consegui salvar a lista: {}", "Could not save the list: {}", "No pude guardar la lista: {}", e))?;
            state.db.list_set_status(id, n, None).await.map_err(|e| Text::same(e.to_string()))?;
            Ok(n)
        }
        Err(e) => {
            let _ = state.db.list_set_status(id, 0, Some(e.get(state.lang.get()).to_string())).await;
            Err(e)
        }
    }
}

async fn download(url: &str) -> Result<String, Text> {
    let client = reqwest::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .user_agent("addns")
        .build()
        .map_err(|e| Text::same(e.to_string()))?;
    let failed = |e: reqwest::Error| tx!("Falha ao baixar: {}", "Download failed: {}", "Falló la descarga: {}", e);
    let mut resp = client.get(url).send().await.map_err(failed)?;
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        return Err(tx!("O servidor respondeu {}", "The server answered {}", "El servidor respondió {}", code));
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(failed)? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err(Text::new("A lista passa de 50 MB", "The list is over 50 MB", "La lista pasa de 50 MB"));
        }
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

fn save(path: &PathBuf, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Updates all enabled lists and rebuilds once.
pub async fn update_all(state: &AppState) {
    if let Ok(lists) = state.db.lists_all().await {
        for l in lists.into_iter().filter(|l| l.enabled) {
            if let Err(e) = update_list(state, l.id).await {
                tracing::warn!("lista {} não atualizou: {}", l.name, e.pt);
            }
        }
    }
    if let Err(e) = rebuild_engine(state).await {
        tracing::warn!("falha ao recarregar regras: {e}");
    }
}

/// Boot: download enabled lists without a local copy; then refresh every `list_interval_h`.
pub fn spawn_scheduler(state: Arc<AppState>) {
    tokio::spawn(async move {
        if let Ok(lists) = state.db.lists_all().await {
            let missing: Vec<_> = lists.into_iter().filter(|l| l.enabled && !list_path(&state, l.id).exists()).collect();
            for l in &missing {
                if let Err(e) = update_list(&state, l.id).await {
                    tracing::warn!("lista {} não baixou: {}", l.name, e.pt);
                }
            }
            if !missing.is_empty() {
                let _ = rebuild_engine(&state).await;
            }
        }
        loop {
            let hours = state.settings.load().list_interval_h.max(1) as u64;
            tokio::time::sleep(Duration::from_secs(hours * 3600)).await;
            update_all(&state).await;
        }
    });
}

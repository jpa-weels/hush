// On Windows the program lives in the tray: no console window.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use addns::api::ApiState;
use addns::config::Config;
use addns::db::querylog::{run_retention, LogWriter};
use addns::db::{now_ms, Db};
use addns::state::{AppState, RuntimeSettings};
use addns::upstream::FallbackForwarder;

#[cfg(windows)]
mod tray;

const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(2);
/// How many ports after the configured one the panel tries when that one is taken.
const PANEL_PORT_TRIES: u16 = 20;

fn config_path() -> PathBuf {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("config.toml"))
}

/// What a running server hands to whoever keeps it alive (console or tray).
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Running {
    pub state: Arc<AppState>,
    pub api: Arc<ApiState>,
    /// Address a browser can open, e.g. http://192.168.0.20:3000.
    pub panel_url: String,
    /// The port asked for, when it was taken and the panel went to another one.
    pub panel_moved_from: Option<u16>,
}

#[cfg(not(windows))]
fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let rt = tokio::runtime::Runtime::new().expect("tokio");
    let result = rt.block_on(async {
        let running = start().await?;
        tokio::signal::ctrl_c().await?;
        tracing::info!("encerrando");
        running.state.log.flush().await;
        anyhow::Ok(())
    });
    if let Err(e) = result {
        tracing::error!("{e:#}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn main() {
    tray::main();
}

pub async fn start() -> anyhow::Result<Running> {
    let config = Config::load(&config_path())?;
    let db = Db::open(&config.data_dir.join("addns.db")).await?;
    let settings: RuntimeSettings = db.setting_get("runtime").await?.unwrap_or_default();
    let forwarder = FallbackForwarder::new(db.upstreams_all().await?, UPSTREAM_TIMEOUT)?;
    let log = LogWriter::spawn(db.clone(), 50_000);
    let state = Arc::new(AppState::new(db, Box::new(forwarder), settings, log, config.data_dir.clone()));
    // the saved mode, a first measure of every upstream, then one a minute
    state.forwarder.load().set_fastest(addns::upstream::fastest_setting(&state.db).await);
    let first = state.forwarder.load_full();
    tokio::spawn(async move { first.probe_all().await });
    addns::upstream::spawn_prober(state.clone());

    addns::ai::load(&state).await?;
    addns::updater::rebuild_engine(&state).await?;
    addns::dns::run_dns(state.clone(), &config.dns_listen).await?;
    addns::updater::spawn_scheduler(state.clone());

    let api = ApiState::new(state.clone()).await?;
    let (listener, http_listen) = addns::config::bind_panel(config.http_listen, PANEL_PORT_TRIES)
        .await
        .map_err(|e| {
            let text = addns::tx!(
                "Não consegui abrir o painel em {}: {}",
                "Could not open the panel on {}: {}",
                "No pude abrir el panel en {}: {}",
                config.http_listen,
                e
            );
            addns::i18n::StartError { kind: addns::i18n::StartKind::Panel, text }
        })?;
    let panel_moved_from = (http_listen != config.http_listen).then_some(config.http_listen.port());
    if let Some(old) = panel_moved_from {
        tracing::warn!("A porta {old} já estava em uso; o painel foi para a porta {}", http_listen.port());
        // Next start goes straight to the same port, so the address does not keep changing.
        if let Err(e) = addns::config::save_http_listen(&config_path(), http_listen) {
            tracing::warn!("Não consegui guardar a porta nova no config.toml: {e}");
        }
    }
    let panel_url = addns::config::panel_url(http_listen, addns::config::lan_ip());
    tracing::info!("Painel em {panel_url}");
    let app = addns::api::router(api.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("painel parou: {e}");
        }
    });
    spawn_retention(state.clone());
    addns::ai::spawn_worker(state.clone());
    addns::ai::spawn_usd_brl(state.clone());
    addns::categories::spawn_ticker(state.clone());
    addns::devices::spawn(state.clone());
    Ok(Running { state, api, panel_url, panel_moved_from })
}

fn spawn_retention(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            let days = state.settings.load().retention_days;
            if let Err(e) = run_retention(&state.db, days, now_ms()).await {
                tracing::warn!("limpeza do histórico falhou: {e}");
            }
        }
    });
}

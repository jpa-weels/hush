use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use addns::config::Config;
use addns::db::querylog::{run_retention, LogWriter};
use addns::db::{now_ms, Db};
use addns::state::{AppState, RuntimeSettings};
use addns::upstream::FallbackForwarder;

const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(2);

fn config_path() -> PathBuf {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("config.toml"))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    if let Err(e) = run().await {
        tracing::error!("{e:#}");
        std::process::exit(1);
    }
}

async fn run() -> anyhow::Result<()> {
    let config = Config::load(&config_path())?;
    let db = Db::open(&config.data_dir.join("addns.db")).await?;
    let settings: RuntimeSettings = db.setting_get("runtime").await?.unwrap_or_default();
    let forwarder = FallbackForwarder::new(db.upstreams_all().await?, UPSTREAM_TIMEOUT)?;
    let log = LogWriter::spawn(db.clone(), 50_000);
    let state = Arc::new(AppState::new(db, Box::new(forwarder), settings, log, config.data_dir.clone()));

    addns::updater::rebuild_engine(&state).await?;
    addns::dns::run_dns(state.clone(), &config.dns_listen).await?;
    addns::updater::spawn_scheduler(state.clone());

    let api = addns::api::ApiState::new(state.clone()).await?;
    let listener = tokio::net::TcpListener::bind(config.http_listen)
        .await
        .map_err(|e| anyhow::anyhow!("Não consegui abrir o painel em {}: {e}", config.http_listen))?;
    tracing::info!("Painel em http://{}", config.http_listen);
    let app = addns::api::router(api).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("painel parou: {e}");
        }
    });
    spawn_retention(state.clone());

    tokio::signal::ctrl_c().await?;
    tracing::info!("encerrando");
    state.log.flush().await;
    Ok(())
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

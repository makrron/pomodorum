//! Binario principal de `pomodorum-sync-server` para despliegue self-hosted en Umbrel/Docker.

use std::process::ExitCode;
use std::time::Duration;

use pomodorum_sync_protocol::SYNC_PROTOCOL_VERSION;
use pomodorum_sync_server::{
    build_router, init_db, spawn_maintenance_loop, ServerConfig, SyncServerState,
};

fn load_config_from_env() -> ServerConfig {
    let bind_addr = std::env::var("SYNC_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8787".to_string());
    let db_path =
        std::env::var("SYNC_DB_PATH").unwrap_or_else(|_| "./data/pomodorum-sync.db".to_string());
    let pairing_secret = std::env::var("SYNC_PAIRING_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    ServerConfig {
        bind_addr,
        db_path,
        pairing_secret,
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cfg = load_config_from_env();
    let pool = match init_db(&cfg.db_path).await {
        Ok(pool) => pool,
        Err(err) => {
            eprintln!("error inicializando SQLite ({}): {err}", cfg.db_path);
            return ExitCode::FAILURE;
        }
    };

    let maintenance_interval_secs = std::env::var("SYNC_MAINTENANCE_INTERVAL_SECS")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(21_600)
        .max(60);
    let compact_keep_tail = std::env::var("SYNC_COMPACT_KEEP_TAIL")
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(50)
        .clamp(10, 1_000);
    let _maintenance_task = spawn_maintenance_loop(
        pool.clone(),
        Duration::from_secs(maintenance_interval_secs),
        compact_keep_tail,
    );

    let state = SyncServerState {
        pool,
        pairing_secret: cfg.pairing_secret,
    };
    let app = build_router(state);

    let listener = match tokio::net::TcpListener::bind(&cfg.bind_addr).await {
        Ok(l) => l,
        Err(err) => {
            eprintln!("error escuchando en {}: {err}", cfg.bind_addr);
            return ExitCode::FAILURE;
        }
    };

    println!(
        "pomodorum-sync-server v{} (protocolo v{}) escuchando en {}",
        env!("CARGO_PKG_VERSION"),
        SYNC_PROTOCOL_VERSION,
        cfg.bind_addr
    );

    if let Err(err) = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    {
        eprintln!("error en servidor HTTP: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

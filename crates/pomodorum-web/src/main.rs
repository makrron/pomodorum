//! Binario principal de `pomodorum-web` para despliegue self-hosted en Umbrel/Docker.

use std::process::ExitCode;
use std::sync::Arc;

use pomodorum_domain::Clock;
use pomodorum_platform::SystemClock;
use pomodorum_storage::SqliteStorage;
use pomodorum_web::{
    bootstrap_sync_from_env, build_router, build_services, recover_initial_state,
    spawn_background_tasks, WebAppState, WebConfig,
};

#[tokio::main]
async fn main() -> ExitCode {
    let config = WebConfig::from_env();
    if let Err(err) = std::fs::create_dir_all(&config.data_dir) {
        eprintln!(
            "error creando WEB_DATA_DIR ({}): {err}",
            config.data_dir.display()
        );
        return ExitCode::FAILURE;
    }
    pomodorum_storage::harden_private_dir(&config.data_dir);

    let db_path = config.data_dir.join("pomodorum.db");
    let storage = match SqliteStorage::connect_file(&db_path).await {
        Ok(st) => Arc::new(st),
        Err(err) => {
            eprintln!("error abriendo SQLite ({}): {err}", db_path.display());
            return ExitCode::FAILURE;
        }
    };

    let clock = SystemClock::new();
    if let Err(err) = storage
        .seed_default_categories_if_empty(clock.now_utc_ms())
        .await
    {
        eprintln!("error inicializando categorías por defecto: {err}");
        return ExitCode::FAILURE;
    }

    let (service, sync_coordinator, live_handle, live_channels) =
        build_services(Arc::clone(&storage), &config);

    if let Err(err) = service.ensure_daily_backup().await {
        tracing::warn!(
            ?err,
            "no se pudo crear backup diario al iniciar pomodorum-web"
        );
    }

    bootstrap_sync_from_env(&sync_coordinator, &config).await;

    let state = Arc::new(WebAppState::new(
        config.clone(),
        service,
        storage,
        sync_coordinator,
        live_handle,
    ));

    recover_initial_state(&state).await;
    spawn_background_tasks(Arc::clone(&state), live_channels).await;

    let app = build_router(Arc::clone(&state));
    let listener = match tokio::net::TcpListener::bind(&config.bind_addr).await {
        Ok(l) => l,
        Err(err) => {
            eprintln!("error escuchando en {}: {err}", config.bind_addr);
            return ExitCode::FAILURE;
        }
    };

    println!(
        "pomodorum-web v{} escuchando en {}",
        env!("CARGO_PKG_VERSION"),
        config.bind_addr
    );

    let serve_res = axum::serve(listener, app).await;

    if let Ok(mut guard) = state.mcp_bridge.lock() {
        if let Some(handle) = guard.take() {
            handle.cleanup();
        }
    }

    if let Err(err) = serve_res {
        eprintln!("error en servidor HTTP pomodorum-web: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

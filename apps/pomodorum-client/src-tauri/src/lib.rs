mod commands;
mod dto;
mod extension_bridge;
mod platform;

use std::sync::Arc;

use pomodorum_app::{
    spawn_app_watcher_loop, spawn_calendar_sync_loop, spawn_daily_backup_loop,
    spawn_event_reminder_loop, spawn_idle_monitor_loop, spawn_tick_loop, AppService,
    StartFocusCommand, TimerPhase,
};
use pomodorum_calendar::{HttpCalendarConnector, LocalFileSecretStore};
use pomodorum_domain::Clock;
use pomodorum_platform::{HttpWebhookDispatcher, SystemClock, UuidV7Generator};
use pomodorum_storage::SqliteStorage;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

use crate::extension_bridge::{spawn_extension_bridge, ExtensionBridgeState};
use crate::platform::{
    apply_window_theme, show_main_window, toggle_mini_timer_window, TauriPlatformAdapter,
    TrayHandles,
};

pub struct McpBridgeState {
    pub port: Option<u16>,
    pub data_dir: std::path::PathBuf,
    handle: std::sync::Mutex<Option<pomodorum_mcp::LiveBridgeHandle>>,
}

impl McpBridgeState {
    pub fn is_active(&self) -> bool {
        self.handle
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    pub fn recent_activity(&self) -> Vec<pomodorum_mcp::McpActivityEntry> {
        self.handle
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|h| h.recent_activity()))
            .unwrap_or_default()
    }

    pub fn cleanup(&self) {
        if let Ok(mut guard) = self.handle.lock() {
            if let Some(handle) = guard.take() {
                handle.cleanup();
            }
        }
    }
}

async fn smart_toggle_timer(service: &AppService) {
    let snap = service.snapshot().await;
    match snap.phase {
        TimerPhase::Idle => {
            let _ = service
                .start_focus(StartFocusCommand {
                    category_id: None,
                    task_id: None,
                    intention: String::new(),
                    notes: String::new(),
                    duration_mins_override: None,
                    skip_breathing: false,
                })
                .await;
        }
        TimerPhase::Focusing => {
            let _ = service.pause().await;
        }
        TimerPhase::Paused => {
            let _ = service.resume().await;
        }
        TimerPhase::Breathing => {
            let _ = service.skip_breathing().await;
        }
        TimerPhase::FocusOverflow => {
            let _ = service.finish_session(false).await;
        }
        TimerPhase::OnBreak | TimerPhase::BreakOverflow => {
            let _ = service.skip_break().await;
        }
        TimerPhase::Reflecting => {}
    }
}

async fn finish_or_skip_timer(service: &AppService) {
    let snap = service.snapshot().await;
    match snap.phase {
        TimerPhase::Focusing | TimerPhase::Paused => {
            let _ = service.complete_early().await;
        }
        TimerPhase::FocusOverflow => {
            let _ = service.finish_session(false).await;
        }
        TimerPhase::OnBreak | TimerPhase::BreakOverflow => {
            let _ = service.skip_break().await;
        }
        TimerPhase::Breathing => {
            let _ = service.skip_breathing().await;
        }
        TimerPhase::Idle | TimerPhase::Reflecting => {}
    }
}

#[cfg(desktop)]
fn register_desktop_shortcuts(app: &tauri::App) {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

    let shortcuts = ["CmdOrCtrl+Shift+Space", "CmdOrCtrl+Shift+M"];
    for combo in shortcuts {
        let combo_str = combo.to_string();
        if let Err(err) =
            app.global_shortcut()
                .on_shortcut(combo, move |app_handle, _shortcut, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    if combo_str.ends_with('M') {
                        let handle = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = toggle_mini_timer_window(&handle) {
                                tracing::warn!(?err, "error alternando ventana mini-timer");
                            }
                        });
                    } else if let Some(svc) = app_handle.try_state::<Arc<AppService>>() {
                        let svc = Arc::clone(&*svc);
                        tauri::async_runtime::spawn(async move {
                            smart_toggle_timer(&svc).await;
                        });
                    }
                })
        {
            tracing::info!(
                shortcut = combo,
                ?err,
                "atajo global no disponible en este entorno (p. ej. Wayland)"
            );
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build());

    builder
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            pomodorum_storage::harden_private_dir(&data_dir);
            let db_path = data_dir.join("pomodorum.db");

            let clock = Arc::new(SystemClock::new());
            let storage = tauri::async_runtime::block_on(async {
                let st = SqliteStorage::connect_file(&db_path).await?;
                st.seed_default_categories_if_empty(clock.now_utc_ms())
                    .await?;
                Ok::<_, pomodorum_domain::DomainError>(Arc::new(st))
            })
            .map_err(|e| std::io::Error::other(e.to_string()))?;

            let platform = Arc::new(TauriPlatformAdapter::new_with_data_dir(data_dir.clone()));

            let status_item = MenuItem::with_id(app, "status", "En reposo", false, None::<&str>)?;
            let toggle_main = MenuItem::with_id(
                app,
                "toggle_main",
                "Mostrar / Ocultar Pomodorum",
                true,
                None::<&str>,
            )?;
            let toggle_mini = MenuItem::with_id(
                app,
                "toggle_mini",
                "Mini-Timer flotante",
                true,
                None::<&str>,
            )?;
            let toggle_timer = MenuItem::with_id(
                app,
                "toggle_timer",
                "Iniciar / Pausar / Reanudar",
                true,
                None::<&str>,
            )?;
            let finish_skip = MenuItem::with_id(
                app,
                "finish_skip",
                "Completar / Saltar fase",
                true,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(app, "quit", "Salir de Pomodorum", true, None::<&str>)?;

            let sep1 = PredefinedMenuItem::separator(app)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let tray_menu = Menu::with_items(
                app,
                &[
                    &status_item,
                    &sep1,
                    &toggle_main,
                    &toggle_mini,
                    &toggle_timer,
                    &finish_skip,
                    &sep2,
                    &quit,
                ],
            )?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&tray_menu)
                .tooltip("Pomodorum — En reposo")
                .show_menu_on_left_click(false)
                .on_menu_event(|app_handle, event| match event.id.as_ref() {
                    "toggle_main" => {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            if win.is_visible().unwrap_or(false) {
                                let _ = win.hide();
                            } else {
                                show_main_window(app_handle);
                            }
                        }
                    }
                    "toggle_mini" => {
                        let handle = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = toggle_mini_timer_window(&handle) {
                                tracing::warn!(?err, "error alternando ventana mini-timer");
                            }
                        });
                    }
                    "toggle_timer" => {
                        if let Some(svc) = app_handle.try_state::<Arc<AppService>>() {
                            let svc = Arc::clone(&*svc);
                            tauri::async_runtime::spawn(async move {
                                smart_toggle_timer(&svc).await;
                            });
                        }
                    }
                    "finish_skip" => {
                        if let Some(svc) = app_handle.try_state::<Arc<AppService>>() {
                            let svc = Arc::clone(&*svc);
                            tauri::async_runtime::spawn(async move {
                                finish_or_skip_timer(&svc).await;
                            });
                        }
                    }
                    "quit" => {
                        app_handle.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }

            let tray = tray_builder.build(app)?;
            platform.attach_tray(TrayHandles {
                tray,
                status: status_item,
                toggle_main,
                toggle_mini,
                toggle_timer,
                finish_skip,
                quit,
            });

            let service = Arc::new(
                AppService::new(
                    clock.clone(),
                    Arc::new(UuidV7Generator),
                    storage.clone(),
                    storage.clone(),
                    storage.clone(),
                    storage.clone(),
                    storage.clone(),
                    platform.clone(),
                )
                .with_calendar(
                    storage.clone(),
                    Arc::new(HttpCalendarConnector::new()),
                    Arc::new(LocalFileSecretStore::new(
                        data_dir.join("calendar_secrets.json"),
                    )),
                )
                .with_tasks(storage.clone())
                .with_agenda(storage.clone())
                .with_plan_imports(storage.clone())
                .with_backups(
                    storage.clone(),
                    data_dir.join("backups").to_string_lossy().to_string(),
                )
                .with_webhooks(storage.clone(), Arc::new(HttpWebhookDispatcher::new())),
            );

            let sync_coordinator = Arc::new(pomodorum_sync_client::SyncCoordinator::new(
                storage,
                Arc::new(LocalFileSecretStore::new(
                    data_dir.join("sync_secrets.json"),
                )),
                clock,
            ));
            app.manage(sync_coordinator.clone());
            let (live_handle, live_channels) = pomodorum_sync_client::create_live_sync_handle();
            app.manage(live_handle.clone());
            let sync_trigger = Arc::new(tokio::sync::Notify::new());
            let loop_sync_trigger = Arc::clone(&sync_trigger);
            let live_sync_trigger = Arc::clone(&sync_trigger);
            let ext_sync_coordinator = sync_coordinator.clone();
            let live_sync_coord = sync_coordinator.clone();
            let live_sync_svc = service.clone();
            let live_conflict_svc = service.clone();
            let live_conflict_app = app.handle().clone();
            let sync_app_handle = app.handle().clone();
            let sync_listener_coord = sync_coordinator.clone();
            let sync_listener_handle = app.handle().clone();
            let sync_listener_svc = service.clone();
            let sync_loop_svc = service.clone();
            tauri::async_runtime::spawn(async move {
                if let Ok(status) = sync_listener_coord.status().await {
                    if status.mode == pomodorum_sync_client::SyncTransportKind::P2p {
                        let _ = sync_listener_coord
                            .ensure_p2p_listener(
                                None,
                                true,
                                Arc::new(move || {
                                    let svc = sync_listener_svc.clone();
                                    tauri::async_runtime::spawn(async move {
                                        svc.sync_platform_block_rules().await;
                                    });
                                    let _ = sync_listener_handle.emit("sync:data_changed", ());
                                }),
                            )
                            .await;
                    }
                }
                pomodorum_sync_client::spawn_sync_loop_with_trigger(
                    sync_coordinator,
                    loop_sync_trigger,
                    Arc::new(move || {
                        let svc = sync_loop_svc.clone();
                        tauri::async_runtime::spawn(async move {
                            svc.sync_platform_block_rules().await;
                        });
                        let _ = sync_app_handle.emit("sync:data_changed", ());
                    }),
                );
            });

            tauri::async_runtime::block_on(service.sync_platform_block_rules());

            if let Err(err) = tauri::async_runtime::block_on(service.ensure_daily_backup()) {
                tracing::warn!(?err, "no se pudo crear backup diario al iniciar");
            }

            if let Ok(prefs) = tauri::async_runtime::block_on(service.get_preferences()) {
                platform.set_language(prefs.language);
                apply_window_theme(app.handle(), prefs.theme);
            }
            if let Err(err) =
                tauri::async_runtime::block_on(service.sync_native_audio_preferences())
            {
                tracing::warn!(?err, "no se pudo sincronizar audio nativo al iniciar");
            }
            app.manage(platform);

            let mut live_restored = false;
            if let Ok(Some(ctx)) =
                tauri::async_runtime::block_on(live_sync_coord.live_sync_context())
            {
                if ctx.mode == pomodorum_sync_client::SyncTransportKind::HttpServer
                    && ctx.live_session_sync_enabled
                {
                    if let (Some(p_url), Some(tok)) =
                        (ctx.server_url.as_deref(), ctx.http_token.as_deref())
                    {
                        let fetch_res = tauri::async_runtime::block_on(async {
                            tokio::time::timeout(
                                std::time::Duration::from_secs(3),
                                pomodorum_sync_client::LiveSessionClient::fetch_state(
                                    p_url,
                                    ctx.fallback_server_url.as_deref(),
                                    tok,
                                ),
                            )
                            .await
                        });
                        if let Ok(Ok(resp)) = fetch_res {
                            live_handle.set_initial_revision(resp.state.revision);
                            if resp.state.phase != pomodorum_sync_client::LiveSessionPhase::Idle {
                                let remote = pomodorum_sync_client::derive_remote_snapshot(
                                    &resp,
                                    ctx.passphrase.as_deref(),
                                    true,
                                );
                                if tauri::async_runtime::block_on(
                                    live_sync_svc.apply_remote_live_snapshot(
                                        remote,
                                        ctx.live_sync_apply_blocker,
                                        ctx.live_sync_mute_remote_audio,
                                    ),
                                )
                                .is_ok()
                                {
                                    live_restored = true;
                                }
                            }
                        }
                    }
                }
            }

            if !live_restored {
                match tauri::async_runtime::block_on(service.recover_after_crash()) {
                    Ok(report) => {
                        tracing::info!(?report, "crash recovery completado");
                    }
                    Err(err) => {
                        tracing::warn!(?err, "error en crash recovery al iniciar");
                    }
                }
            }

            let (live_out_tx, live_out_rx) =
                tokio::sync::mpsc::channel::<pomodorum_sync_client::LocalLiveState>(32);
            let mut app_live_rx = service.subscribe_live_outgoing();
            tauri::async_runtime::spawn(async move {
                loop {
                    match app_live_rx.recv().await {
                        Ok(snap) => {
                            let local = snapshot_to_local_live(&snap);
                            if live_out_tx.send(local).await.is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            let get_current_svc = service.clone();
            let on_remote_svc = service.clone();
            tauri::async_runtime::spawn(async move {
                pomodorum_sync_client::spawn_live_sync_loop(
                    live_sync_coord,
                    live_channels,
                    live_out_rx,
                    Arc::new(move || {
                        let svc = get_current_svc.clone();
                        Box::pin(async move {
                            let snap = svc.snapshot().await;
                            snapshot_to_local_live(&snap)
                        })
                    }),
                    Arc::new(move |remote, apply_blocker, mute_audio| {
                        let svc = on_remote_svc.clone();
                        Box::pin(async move {
                            svc.apply_remote_live_snapshot(remote, apply_blocker, mute_audio)
                                .await
                                .map(|_| ())
                                .map_err(|e| pomodorum_domain::DomainError::Storage(e.to_string()))
                        })
                    }),
                    Arc::new(move || {
                        live_sync_trigger.notify_one();
                    }),
                );
            });

            let mut conflict_rx = live_conflict_svc.subscribe_live_conflicts();
            tauri::async_runtime::spawn(async move {
                loop {
                    match conflict_rx.recv().await {
                        Ok(remote) => {
                            let payload = LiveSyncConflictPayload {
                                remote_session_id: remote.session_id.map(|s| s.0.to_string()),
                                owner_device_name: remote.owner_device_name,
                                phase: format!("{:?}", remote.phase),
                                intention: remote.intention,
                                remaining_ms: remote.remaining_ms,
                            };
                            let _ = live_conflict_app.emit("live:conflict", &payload);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            let mut rx = service.subscribe();
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match rx.recv().await {
                        Ok(snapshot) => {
                            let _ = app_handle.emit("timer:state", &snapshot);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            let mut reminder_rx = service.subscribe_reminders();
            let reminder_app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(reminder) = reminder_rx.recv().await {
                    let _ = reminder_app_handle.emit("agenda:upcoming_reminder", &reminder);
                }
            });

            let mut idle_rx = service.subscribe_idle();
            let idle_app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(idle_ev) = idle_rx.recv().await {
                    let _ = idle_app_handle.emit("timer:idle_detected", &idle_ev);
                }
            });

            let tick_service = service.clone();
            let sync_service = service.clone();
            let reminder_service = service.clone();
            let idle_service = service.clone();
            let watcher_service = service.clone();
            let backup_service = service.clone();
            tauri::async_runtime::spawn(async move {
                spawn_tick_loop(tick_service);
                spawn_calendar_sync_loop(sync_service);
                spawn_event_reminder_loop(reminder_service);
                spawn_idle_monitor_loop(idle_service);
                spawn_app_watcher_loop(watcher_service);
                spawn_daily_backup_loop(backup_service);
            });

            app.manage(service.clone());

            let mcp_app_handle = app.handle().clone();
            let mcp_state = match tauri::async_runtime::block_on(pomodorum_mcp::spawn_live_bridge(
                service.clone(),
                data_dir.clone(),
                Arc::new(move || {
                    let _ = mcp_app_handle.emit("mcp:data_changed", ());
                }),
            )) {
                Ok(handle) => McpBridgeState {
                    port: Some(handle.port),
                    data_dir: data_dir.clone(),
                    handle: std::sync::Mutex::new(Some(handle)),
                },
                Err(err) => {
                    tracing::warn!(?err, "no se pudo iniciar el puente local MCP");
                    McpBridgeState {
                        port: None,
                        data_dir: data_dir.clone(),
                        handle: std::sync::Mutex::new(None),
                    }
                }
            };
            app.manage(Arc::new(mcp_state));

            let ext_mut_handle = app.handle().clone();
            let ext_focus_handle = app.handle().clone();
            let ext_state = match tauri::async_runtime::block_on(spawn_extension_bridge(
                service,
                ext_sync_coordinator,
                data_dir.clone(),
                Arc::new(move || {
                    let _ = ext_mut_handle.emit("blocker:extension_changed", ());
                }),
                Arc::new(move || {
                    show_main_window(&ext_focus_handle);
                }),
            )) {
                Ok(state) => state,
                Err(err) => {
                    tracing::warn!(
                        ?err,
                        "no se pudo iniciar el bridge HTTP de extensión WebExtension"
                    );
                    ExtensionBridgeState::disabled(data_dir)
                }
            };
            app.manage(Arc::new(ext_state));

            #[cfg(desktop)]
            register_desktop_shortcuts(app);

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let label = window.label();
                if label == "mini" {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }
                if label == "main" {
                    if let Some(svc) = window.app_handle().try_state::<Arc<AppService>>() {
                        let snap = tauri::async_runtime::block_on(svc.snapshot());
                        let is_active =
                            !matches!(snap.phase, TimerPhase::Idle | TimerPhase::Reflecting);
                        if is_active {
                            api.prevent_close();
                            let _ = window.hide();
                        }
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_timer_snapshot,
            commands::start_focus,
            commands::start_break,
            commands::skip_breathing,
            commands::pause_session,
            commands::resume_session,
            commands::extend_session,
            commands::adjust_duration,
            commands::update_active_notes,
            commands::update_active_details,
            commands::complete_early,
            commands::abandon_session,
            commands::take_break_from_overflow,
            commands::finish_session,
            commands::save_reflection,
            commands::skip_break,
            commands::log_manual_session,
            commands::update_session,
            commands::reschedule_session,
            commands::restore_session,
            commands::duplicate_session,
            commands::split_session,
            commands::merge_sessions,
            commands::delete_session,
            commands::list_categories,
            commands::create_category,
            commands::update_category,
            commands::archive_category,
            commands::list_block_rules,
            commands::upsert_block_rule,
            commands::delete_block_rule,
            commands::get_preferences,
            commands::update_preferences,
            commands::today_summary,
            commands::sessions_in_range,
            commands::recent_intentions,
            commands::analytics_report,
            commands::platform_capabilities,
            commands::list_calendar_accounts,
            commands::discover_system_calendars,
            commands::save_calendar_account,
            commands::delete_calendar_account,
            commands::sync_calendars,
            commands::list_external_events,
            commands::toggle_mini_timer,
            commands::focus_main_window,
            commands::send_test_notification,
            commands::play_sound_cue,
            commands::preview_background_sound,
            commands::update_calendar_subcalendars,
            commands::take_recovery_report,
            commands::list_tasks,
            commands::save_task,
            commands::set_task_status,
            commands::delete_task,
            commands::list_webhooks,
            commands::save_webhook,
            commands::delete_webhook,
            commands::test_webhook,
            commands::get_blocker_status,
            commands::list_block_packs,
            commands::apply_block_pack,
            commands::discover_installed_apps,
            commands::get_extension_bridge_status,
            commands::rotate_extension_bridge_token,
            commands::list_agenda_items,
            commands::capture_agenda_item,
            commands::update_agenda_item,
            commands::snooze_agenda_item,
            commands::dismiss_agenda_item,
            commands::delete_agenda_item,
            commands::promote_agenda_item_to_task,
            commands::promote_agenda_item_to_event,
            commands::list_agenda_events,
            commands::save_agenda_event,
            commands::delete_agenda_event,
            commands::reschedule_agenda_event,
            commands::restore_agenda_event,
            commands::pin_task_for_date,
            commands::daily_time_budget,
            commands::snooze_event_reminder,
            commands::dismiss_event_reminder,
            commands::preview_plan_import,
            commands::execute_plan_import,
            commands::list_plan_imports,
            commands::undo_plan_import,
            commands::export_plan_ppf,
            commands::list_plan_templates,
            commands::save_plan_template,
            commands::delete_plan_template,
            commands::get_ppf_ai_prompt,
            commands::get_pending_idle,
            commands::resolve_idle,
            commands::list_backups,
            commands::create_backup_now,
            commands::export_backup_to_path,
            commands::restore_backup,
            commands::get_mcp_status,
            commands::get_sync_status,
            commands::save_sync_config,
            commands::pair_sync_server,
            commands::sync_now,
            commands::generate_p2p_pair_code,
            commands::pair_p2p_peer,
            commands::remove_p2p_peer,
            commands::discover_p2p_peers,
            commands::open_external_url,
            commands::get_live_sync_status,
            commands::resolve_live_sync_conflict,
            commands::check_for_updates,
            commands::install_available_update,
            commands::save_text_export,
        ])
        .build(tauri::generate_context!())
        .map(|built_app| {
            built_app.run(|app_handle, event| match event {
                tauri::RunEvent::Exit => {
                    if let Some(mcp_state) = app_handle.try_state::<Arc<McpBridgeState>>() {
                        mcp_state.cleanup();
                    }
                    if let Some(ext_state) = app_handle.try_state::<Arc<ExtensionBridgeState>>() {
                        ext_state.cleanup();
                    }
                }
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { .. } => {
                    show_main_window(app_handle);
                }
                _ => {}
            });
        })
        .unwrap_or_else(|err| {
            tracing::error!(?err, "error al ejecutar Tauri");
        });
}

#[derive(Clone, serde::Serialize)]
struct LiveSyncConflictPayload {
    remote_session_id: Option<String>,
    owner_device_name: String,
    phase: String,
    intention: String,
    remaining_ms: u64,
}

fn snapshot_to_local_live(
    s: &pomodorum_app::TimerSnapshot,
) -> pomodorum_sync_client::LocalLiveState {
    let phase = match s.phase {
        pomodorum_app::TimerPhase::Idle | pomodorum_app::TimerPhase::Reflecting => {
            pomodorum_sync_client::LiveSessionPhase::Idle
        }
        pomodorum_app::TimerPhase::Breathing => pomodorum_sync_client::LiveSessionPhase::Breathing,
        pomodorum_app::TimerPhase::Focusing => pomodorum_sync_client::LiveSessionPhase::Focusing,
        pomodorum_app::TimerPhase::Paused => pomodorum_sync_client::LiveSessionPhase::Paused,
        pomodorum_app::TimerPhase::FocusOverflow => {
            pomodorum_sync_client::LiveSessionPhase::FocusOverflow
        }
        pomodorum_app::TimerPhase::OnBreak => pomodorum_sync_client::LiveSessionPhase::OnBreak,
        pomodorum_app::TimerPhase::BreakOverflow => {
            pomodorum_sync_client::LiveSessionPhase::BreakOverflow
        }
    };
    pomodorum_sync_client::LocalLiveState {
        session_id: s.session_id,
        phase,
        break_kind: s.active_break_kind,
        planned_duration_ms: s.planned_duration_ms,
        remaining_ms: s.remaining_ms,
        overtime_ms: s.overtime_ms,
        paused_total_ms: s.paused_total_ms,
        category_id: s.category_id,
        task_id: s.task_id,
        intention: s.intention.clone(),
    }
}

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use pomodorum_app::AppService;
use pomodorum_domain::Clock;
use pomodorum_mcp::{
    handle_jsonrpc_line, spawn_live_bridge, try_call_live_bridge, McpBackend, McpError,
};
use pomodorum_platform::{NoopPlatform, SystemClock, UuidV7Generator};
use pomodorum_storage::SqliteStorage;
use serde_json::{json, Value};

async fn make_service() -> (Arc<AppService>, Arc<SqliteStorage>, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("pomodorum.db");
    let clock = Arc::new(SystemClock::new());
    let storage = Arc::new(
        SqliteStorage::connect_file(&db_path)
            .await
            .expect("sqlite connect"),
    );
    storage
        .seed_default_categories_if_empty(clock.now_utc_ms())
        .await
        .expect("seed categories");

    let service = Arc::new(
        AppService::new(
            clock,
            Arc::new(UuidV7Generator),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            Arc::new(NoopPlatform),
        )
        .with_tasks(storage.clone())
        .with_agenda(storage.clone())
        .with_plan_imports(storage.clone()),
    );
    (service, storage, tmp)
}

async fn rpc_call(backend: &McpBackend, payload: Value) -> Value {
    let line = serde_json::to_string(&payload).expect("serialize req");
    let resp = handle_jsonrpc_line(backend, &line)
        .await
        .expect("expected jsonrpc response");
    serde_json::from_str(&resp).expect("valid json response")
}

#[tokio::test]
async fn jsonrpc_initialize_ping_and_tools_list() {
    let (service, _, _tmp) = make_service().await;
    let backend = McpBackend::direct(service, true);

    let init = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-03-26" }
        }),
    )
    .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init["result"]["serverInfo"]["name"], "pomodorum-mcp");
    assert!(init["result"]["capabilities"]["resources"].is_object());
    assert!(init["result"]["capabilities"]["prompts"].is_object());

    let notif = handle_jsonrpc_line(
        &backend,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    )
    .await;
    assert!(notif.is_none());

    let ping = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
    )
    .await;
    assert_eq!(ping["result"], json!({}));

    let list = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}),
    )
    .await;
    let tools = list["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 23);

    let res_list = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 4, "method": "resources/list"}),
    )
    .await;
    assert_eq!(
        res_list["result"]["resources"]
            .as_array()
            .expect("resources")
            .len(),
        3
    );

    let res_read = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "resources/read",
            "params": { "uri": "pomodorum://today" }
        }),
    )
    .await;
    assert_eq!(
        res_read["result"]["contents"][0]["uri"],
        "pomodorum://today"
    );

    let prompts_list = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 6, "method": "prompts/list"}),
    )
    .await;
    assert_eq!(
        prompts_list["result"]["prompts"]
            .as_array()
            .expect("prompts")
            .len(),
        2
    );

    let prompt_get = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "prompts/get",
            "params": { "name": "plan_my_day", "arguments": { "date": "2026-12-15" } }
        }),
    )
    .await;
    assert!(prompt_get["result"]["messages"][0]["content"]["text"]
        .as_str()
        .expect("prompt text")
        .contains("2026-12-15"));
}

#[tokio::test]
async fn reads_context_and_executes_reversible_ppf_planning_with_outbox() {
    let (service, storage, _tmp) = make_service().await;
    let backend = McpBackend::direct(service.clone(), true);

    // 1. Capture agenda item
    let cap = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "capture_agenda_item",
                "arguments": {
                    "text": "Preparar demo MCP",
                    "date": "2026-12-15",
                    "kind": "task_draft"
                }
            }
        }),
    )
    .await;
    assert_eq!(cap["result"]["isError"], false);
    assert_eq!(
        cap["result"]["structuredContent"]["item"]["raw_text"],
        "Preparar demo MCP"
    );

    // 2. Read daily context & categories & analytics & guide
    let ctx = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "get_daily_context",
                "arguments": { "date": "2026-12-15", "timezone": "Europe/Madrid" }
            }
        }),
    )
    .await;
    assert_eq!(ctx["result"]["isError"], false);
    assert_eq!(
        ctx["result"]["structuredContent"]["agenda_items"]
            .as_array()
            .expect("items")
            .len(),
        1
    );

    let cats = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 12, "method": "tools/call", "params": {"name": "list_categories"}}),
    )
    .await;
    assert!(!cats["result"]["structuredContent"]["categories"]
        .as_array()
        .expect("categories")
        .is_empty());

    let analytics = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "tools/call",
            "params": { "name": "get_focus_analytics", "arguments": { "range": "7d" } }
        }),
    )
    .await;
    assert_eq!(analytics["result"]["isError"], false);

    let guide = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 14,
            "method": "tools/call",
            "params": { "name": "get_ppf_schema_guide", "arguments": { "date": "2026-12-15" } }
        }),
    )
    .await;
    assert_eq!(guide["result"]["isError"], false);
    assert!(guide["result"]["structuredContent"]["prompt"]
        .as_str()
        .expect("prompt")
        .contains("pomodorum.plan/v1"));

    // 3. Preview, apply, list, and undo PPF plan
    let ppf = json!({
        "schema": "pomodorum.plan/v1",
        "plan_id": "mcp-test-plan",
        "meta": {
            "title": "Plan generado por MCP",
            "timezone": "Europe/Madrid",
            "anchor_date": "2026-12-15"
        },
        "categories": [],
        "tasks": [
            {
                "external_key": "mcp-task-1",
                "title": "Revisar contrato MCP",
                "priority": "high",
                "estimated_mins": 45,
                "destination": "todo"
            }
        ],
        "events": []
    })
    .to_string();

    let preview = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 15,
            "method": "tools/call",
            "params": {
                "name": "preview_plan_ppf",
                "arguments": { "ppf_json": ppf }
            }
        }),
    )
    .await;
    assert_eq!(preview["result"]["isError"], false);
    assert_eq!(
        preview["result"]["structuredContent"]["preview"]["valid"],
        true
    );
    assert_eq!(
        preview["result"]["structuredContent"]["preview"]["tasks"]
            .as_array()
            .expect("preview tasks")
            .len(),
        1
    );

    let applied = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 16,
            "method": "tools/call",
            "params": {
                "name": "apply_plan_ppf",
                "arguments": { "ppf_json": ppf }
            }
        }),
    )
    .await;
    assert_eq!(applied["result"]["isError"], false);
    let import_id = applied["result"]["structuredContent"]["import_record"]["id"]
        .as_str()
        .expect("import id")
        .to_string();

    let tasks = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 17, "method": "tools/call", "params": {"name": "list_tasks"}}),
    )
    .await;
    assert_eq!(
        tasks["result"]["structuredContent"]["tasks"]
            .as_array()
            .expect("tasks")
            .len(),
        1
    );

    let imports = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 18, "method": "tools/call", "params": {"name": "list_recent_plan_imports"}}),
    )
    .await;
    assert_eq!(
        imports["result"]["structuredContent"]["imports"]
            .as_array()
            .expect("imports")
            .len(),
        1
    );

    let outbox_before = storage.pending_outbox_entries(50).await.expect("outbox");
    assert!(!outbox_before.is_empty());

    let undone = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 19,
            "method": "tools/call",
            "params": {
                "name": "undo_plan_ppf",
                "arguments": { "import_id": import_id }
            }
        }),
    )
    .await;
    assert_eq!(undone["result"]["isError"], false);

    let tasks_after = rpc_call(
        &backend,
        json!({"jsonrpc": "2.0", "id": 20, "method": "tools/call", "params": {"name": "list_tasks"}}),
    )
    .await;
    assert_eq!(
        tasks_after["result"]["structuredContent"]["tasks"]
            .as_array()
            .expect("tasks")
            .len(),
        0
    );

    // 4. Promote captured agenda item -> pin -> mark done -> export PPF -> list sessions
    let item_id = cap["result"]["structuredContent"]["item"]["id"]
        .as_str()
        .expect("item id");
    let promoted = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "tools/call",
            "params": {
                "name": "promote_agenda_item_to_task",
                "arguments": { "item_id": item_id, "priority": "high", "estimated_mins": 30 }
            }
        }),
    )
    .await;
    assert_eq!(promoted["result"]["isError"], false);
    let promoted_task_id = promoted["result"]["structuredContent"]["promotion"]["task"]["id"]
        .as_str()
        .expect("promoted task id")
        .to_string();

    let pinned = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 22,
            "method": "tools/call",
            "params": {
                "name": "pin_task_for_date",
                "arguments": { "task_id": promoted_task_id, "date": "2026-12-15" }
            }
        }),
    )
    .await;
    assert_eq!(pinned["result"]["isError"], false);
    assert_eq!(
        pinned["result"]["structuredContent"]["task"]["pinned_for_date"],
        "2026-12-15"
    );

    let done = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 23,
            "method": "tools/call",
            "params": {
                "name": "set_task_status",
                "arguments": { "task_id": promoted_task_id, "status": "done" }
            }
        }),
    )
    .await;
    assert_eq!(done["result"]["isError"], false);
    assert_eq!(
        done["result"]["structuredContent"]["task"]["status"],
        "done"
    );

    let exported = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 24,
            "method": "tools/call",
            "params": {
                "name": "export_plan_ppf",
                "arguments": { "date_from": "2026-12-15" }
            }
        }),
    )
    .await;
    assert_eq!(exported["result"]["isError"], false);
    assert!(exported["result"]["structuredContent"]["ppf_json"]
        .as_str()
        .expect("ppf_json")
        .contains("pomodorum.plan/v1"));

    let sessions = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 25,
            "method": "tools/call",
            "params": {
                "name": "list_sessions",
                "arguments": { "date_from": "2026-12-15" }
            }
        }),
    )
    .await;
    assert_eq!(sessions["result"]["isError"], false);
    assert!(sessions["result"]["structuredContent"]["sessions"].is_array());

    // 5. Capture and snooze/dismiss hot agenda items
    let cap_snooze = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 26,
            "method": "tools/call",
            "params": {
                "name": "capture_agenda_item",
                "arguments": { "text": "Revisar mañana", "date": "2026-12-15" }
            }
        }),
    )
    .await;
    let snooze_id = cap_snooze["result"]["structuredContent"]["item"]["id"]
        .as_str()
        .expect("snooze item id");
    let snoozed = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 27,
            "method": "tools/call",
            "params": {
                "name": "snooze_agenda_item",
                "arguments": { "item_id": snooze_id, "next_date": "2026-12-16" }
            }
        }),
    )
    .await;
    assert_eq!(snoozed["result"]["isError"], false);
    assert_eq!(
        snoozed["result"]["structuredContent"]["item"]["agenda_date"],
        "2026-12-16"
    );

    let dismissed = rpc_call(
        &backend,
        json!({
            "jsonrpc": "2.0",
            "id": 28,
            "method": "tools/call",
            "params": {
                "name": "dismiss_agenda_item",
                "arguments": { "item_id": snooze_id }
            }
        }),
    )
    .await;
    assert_eq!(dismissed["result"]["isError"], false);
    assert_eq!(
        dismissed["result"]["structuredContent"]["item"]["triage_status"],
        "dismissed"
    );
}

#[tokio::test]
async fn guardrails_block_disabled_timer_control_and_destructive_actions() {
    let (service, _, _tmp) = make_service().await;
    let live_backend = McpBackend::direct(service.clone(), true);
    let offline_backend = McpBackend::direct(service.clone(), false);

    // Create a task via AppService
    let task = service
        .save_task(pomodorum_app::SaveTaskCommand {
            id: None,
            title: "Tarea protegida".into(),
            description: String::new(),
            category_id: None,
            status: None,
            priority: Some(pomodorum_domain::TaskPriority::Medium),
            estimated_mins: Some(25),
            due_at_ms: None,
            pinned_for_date: None,
            recurrence_rule: None,
        })
        .await
        .expect("save task");

    // 1. Timer control blocked by default
    let timer_blocked = rpc_call(
        &live_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "start_focus", "arguments": { "intention": "Probar" } }
        }),
    )
    .await;
    assert_eq!(timer_blocked["result"]["isError"], true);

    // 2. Destructive delete blocked by default
    let del_blocked = rpc_call(
        &live_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "delete_task", "arguments": { "task_id": task.id.0.to_string() } }
        }),
    )
    .await;
    assert_eq!(del_blocked["result"]["isError"], true);

    // 3. Enable timer control & destructive actions
    let mut prefs = service.get_preferences().await.expect("prefs");
    prefs.mcp_allow_timer_control = true;
    prefs.mcp_allow_destructive_actions = true;
    service
        .update_preferences(prefs.clone())
        .await
        .expect("save prefs");

    // Still rejected in offline WAL mode for timer control
    let offline_timer = rpc_call(
        &offline_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "start_focus", "arguments": { "intention": "Offline" } }
        }),
    )
    .await;
    assert_eq!(offline_timer["result"]["isError"], true);

    // Succeeds in live mode
    let live_timer = rpc_call(
        &live_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "start_focus", "arguments": { "intention": "Live focus", "skip_breathing": true } }
        }),
    )
    .await;
    assert_eq!(live_timer["result"]["isError"], false);

    // update_active_notes appends in live mode and is rejected offline
    let notes_offline = rpc_call(
        &offline_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 41,
            "method": "tools/call",
            "params": { "name": "update_active_notes", "arguments": { "notes": "Offline note" } }
        }),
    )
    .await;
    assert_eq!(notes_offline["result"]["isError"], true);

    let notes_1 = rpc_call(
        &live_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 42,
            "method": "tools/call",
            "params": { "name": "update_active_notes", "arguments": { "notes": "Primera nota" } }
        }),
    )
    .await;
    assert_eq!(notes_1["result"]["isError"], false);
    assert_eq!(
        notes_1["result"]["structuredContent"]["snapshot"]["notes"],
        "Primera nota"
    );

    let notes_2 = rpc_call(
        &live_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 43,
            "method": "tools/call",
            "params": { "name": "update_active_notes", "arguments": { "notes": "Segunda línea", "append": true } }
        }),
    )
    .await;
    assert_eq!(notes_2["result"]["isError"], false);
    assert_eq!(
        notes_2["result"]["structuredContent"]["snapshot"]["notes"],
        "Primera nota\nSegunda línea"
    );

    let del_ok = rpc_call(
        &live_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "delete_task", "arguments": { "task_id": task.id.0.to_string() } }
        }),
    )
    .await;
    assert_eq!(del_ok["result"]["isError"], false);

    // 4. Disable MCP completely
    prefs.mcp_enabled = false;
    service
        .update_preferences(prefs)
        .await
        .expect("disable mcp");
    let disabled_read = rpc_call(
        &live_backend,
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "list_categories" }
        }),
    )
    .await;
    assert_eq!(disabled_read["result"]["isError"], true);
}

#[tokio::test]
async fn live_tcp_bridge_forwards_mutations_validates_token_and_falls_back_when_absent() {
    let (service, _, tmp) = make_service().await;
    let data_dir = tmp.path().to_path_buf();

    // Without bridge file, try_call_live_bridge returns None (fallback to WAL)
    assert!(
        try_call_live_bridge(&data_dir, "list_categories", &json!({}))
            .await
            .is_none()
    );

    let mutations = Arc::new(AtomicUsize::new(0));
    let mutations_cb = Arc::clone(&mutations);
    let handle = spawn_live_bridge(
        service.clone(),
        data_dir.clone(),
        Arc::new(move || {
            mutations_cb.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .await
    .expect("spawn bridge");

    assert!(handle.bridge_file.exists());

    // Valid read call does not increment mutations
    let cats = try_call_live_bridge(&data_dir, "list_categories", &json!({}))
        .await
        .expect("bridge active")
        .expect("list categories ok");
    assert!(!cats["categories"].as_array().expect("cats").is_empty());
    assert_eq!(mutations.load(Ordering::SeqCst), 0);

    // Valid mutating call triggers on_mutation callback
    let captured = try_call_live_bridge(
        &data_dir,
        "capture_agenda_item",
        &json!({ "text": "Via puente vivo", "date": "2026-12-15" }),
    )
    .await
    .expect("bridge active")
    .expect("capture ok");
    assert_eq!(captured["item"]["raw_text"], "Via puente vivo");
    assert_eq!(mutations.load(Ordering::SeqCst), 1);

    // Blocked tool call via live bridge is recorded in recent_activity
    let blocked_via_bridge =
        try_call_live_bridge(&data_dir, "start_focus", &json!({ "intention": "Blocked" }))
            .await
            .expect("bridge active");
    assert!(blocked_via_bridge.is_err());

    let activity = handle.recent_activity();
    assert!(activity.len() >= 3);
    assert_eq!(activity[0].tool_name, "start_focus");
    assert!(!activity[0].ok);
    assert_eq!(activity[1].tool_name, "capture_agenda_item");
    assert!(activity[1].ok);

    // Tampered token is rejected cleanly
    let raw_desc = std::fs::read_to_string(&handle.bridge_file).expect("read bridge file");
    let mut desc: Value = serde_json::from_str(&raw_desc).expect("parse descriptor");
    desc["token"] = json!("wrong-token");
    std::fs::write(&handle.bridge_file, serde_json::to_vec(&desc).expect("ser")).expect("write");
    let bad_auth = try_call_live_bridge(&data_dir, "list_categories", &json!({}))
        .await
        .expect("bridge reachable");
    assert!(matches!(bad_auth, Err(McpError::Bridge(_))));

    // Cleanup removes descriptor and LiveOrFallback falls back to WAL cleanly
    handle.cleanup();
    assert!(!handle.bridge_file.exists());
    let fallback_backend = McpBackend::live_or_fallback(data_dir);
    let fallback_cats = rpc_call(
        &fallback_backend,
        json!({"jsonrpc": "2.0", "id": 99, "method": "tools/call", "params": {"name": "list_categories"}}),
    )
    .await;
    assert_eq!(fallback_cats["result"]["isError"], false);
}

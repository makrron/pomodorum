import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SettingsView } from "./SettingsView";
import { sessionAudio } from "../lib/audio";
import type { Preferences } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";

const BASE_PREFS: Preferences = {
  focus_duration_mins: 25,
  short_break_mins: 5,
  long_break_mins: 15,
  sessions_before_long_break: 4,
  daily_goal_sessions: 8,
  snap_interval_mins: 5,
  breathing_enabled: true,
  breathing_duration_secs: 10,
  overflow_enabled: true,
  auto_start_break: false,
  ask_for_reflection: true,
  ending_soon_enabled: true,
  ending_soon_mins: 2,
  presence_interval_mins: 10,
  sound_enabled: true,
  sound_volume: 70,
  background_sound: "rain",
  theme: "dark",
  language: "es",
  calendar_auto_export_focus: false,
  calendar_export_include_notes: true,
  calendar_export_include_breaks: false,
  calendar_refresh_interval_mins: 10,
  blocker_enabled: false,
  dnd_enabled: false,
  native_audio_enabled: true,
  updated_at_ms: 0,
};

describe("SettingsView", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      preferences: { ...BASE_PREFS },
      blockRules: [],
      capabilities: null,
    });
  });

  it("changes interface language and updates sound volume/preview", () => {
    const updatePrefsSpy = vi.fn().mockResolvedValue(undefined);
    const playCueSpy = vi.spyOn(sessionAudio, "playCue");
    const previewSpy = vi.spyOn(sessionAudio, "previewBackground");

    usePomodorumStore.setState({ updatePreferences: updatePrefsSpy });

    render(<SettingsView />);

    const langTrigger = screen.getByRole("button", {
      name: "Idioma de la interfaz",
    });
    fireEvent.click(langTrigger);
    fireEvent.click(screen.getByRole("option", { name: "English" }));
    expect(updatePrefsSpy).toHaveBeenCalledWith(
      expect.objectContaining({ language: "en" }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Sonido ambiental" }));
    fireEvent.click(screen.getByRole("button", { name: "Probar campana" }));
    expect(playCueSpy).toHaveBeenCalledWith("complete", true);

    fireEvent.click(screen.getByRole("button", { name: "Probar fondo" }));
    expect(previewSpy).toHaveBeenCalledWith("rain");

    const slider = screen.getByLabelText("Volumen de audio");
    fireEvent.change(slider, { target: { value: "45" } });
    expect(updatePrefsSpy).toHaveBeenCalledWith(
      expect.objectContaining({ sound_volume: 45 }),
    );
  });

  it("manages calendar auto-export, adds CalDAV/ICS account, and syncs", () => {
    const updatePrefsSpy = vi.fn().mockResolvedValue(undefined);
    const saveAccSpy = vi.fn().mockResolvedValue(undefined);
    const syncSpy = vi.fn().mockResolvedValue({
      synced_accounts: 1,
      imported_events: 2,
      exported_sessions: 1,
      errors: [],
    });

    usePomodorumStore.setState({
      updatePreferences: updatePrefsSpy,
      saveCalendarAccount: saveAccSpy,
      syncCalendars: syncSpy,
      calendarAccounts: [],
    });

    render(<SettingsView />);

    fireEvent.click(screen.getByRole("button", { name: "Calendarios" }));
    fireEvent.click(
      screen.getByLabelText("Guardar sesiones completadas en calendario"),
    );
    expect(updatePrefsSpy).toHaveBeenCalledWith(
      expect.objectContaining({ calendar_auto_export_focus: true }),
    );

    fireEvent.change(screen.getByPlaceholderText("Nombre"), {
      target: { value: "Trabajo CalDAV" },
    });
    fireEvent.change(
      screen.getByPlaceholderText("URL del calendario / servidor"),
      { target: { value: "https://my-server.local:5232/cal" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Guardar calendario" }));
    expect(saveAccSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        provider: "cal_dav",
        display_name: "Trabajo CalDAV",
        endpoint_url: "https://my-server.local:5232/cal",
        write_target: true,
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Sincronizar ahora" }));
    expect(syncSpy).toHaveBeenCalled();
  });

  it("discovers and connects a Level 2 system calendar", () => {
    const loadSysSpy = vi.fn().mockResolvedValue(undefined);
    const connectSysSpy = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      loadSystemCalendars: loadSysSpy,
      connectSystemCalendar: connectSysSpy,
      systemCalendars: [
        {
          id: "system://pomodorum-local",
          name: "Pomodorum Local (.ics)",
          color_hex: "#DF4848",
          writable: true,
          source_hint: "~/.local/share/pomodorum/calendars/pomodorum.ics",
        },
      ],
      calendarAccounts: [],
    });

    render(<SettingsView />);
    fireEvent.click(screen.getByRole("button", { name: "Calendarios" }));

    fireEvent.click(
      screen.getByRole("button", { name: "Detectar calendarios del sistema" }),
    );
    expect(loadSysSpy).toHaveBeenCalled();

    expect(screen.getByText("Pomodorum Local (.ics)")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Conectar" }));
    expect(connectSysSpy).toHaveBeenCalledWith(
      expect.objectContaining({ id: "system://pomodorum-local" }),
      true,
    );
  });

  it("triggers native test notification from notifications tab", () => {
    const testNotifySpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ sendTestNotification: testNotifySpy });

    render(<SettingsView />);
    fireEvent.click(
      screen.getByRole("button", { name: "Notificaciones y presencia" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Probar notificación" }));
    expect(testNotifySpy).toHaveBeenCalled();
  });

  it("toggles subcalendars and changes export destination subcalendar", () => {
    const updateSubSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      updateCalendarSubcalendars: updateSubSpy,
      calendarAccounts: [
        {
          id: "acc-1",
          provider: "cal_dav",
          display_name: "Apple iCloud",
          endpoint_url: "https://caldav.icloud.com/",
          calendar_href: "https://caldav.icloud.com/cal/work/",
          username: "alice@icloud.com",
          color_hex: "#5B6EE1",
          read_enabled: true,
          write_target: true,
          subcalendars: [
            {
              href: "https://caldav.icloud.com/cal/work/",
              display_name: "Trabajo",
              color_hex: "#3DA68A",
              enabled: true,
            },
            {
              href: "https://caldav.icloud.com/cal/holidays/",
              display_name: "Festivos",
              color_hex: "#E5953C",
              enabled: true,
            },
          ],
          sync_cursor: null,
          last_synced_at_ms: null,
          last_error: null,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
      ],
    });

    render(<SettingsView />);
    fireEvent.click(screen.getByRole("button", { name: "Calendarios" }));

    fireEvent.click(screen.getByRole("button", { name: "Festivos" }));
    expect(updateSubSpy).toHaveBeenCalledWith(
      "acc-1",
      expect.arrayContaining([
        expect.objectContaining({ display_name: "Festivos", enabled: false }),
      ]),
      null,
    );

    fireEvent.click(
      screen.getByRole("button", { name: "Destino de exportación" }),
    );
    fireEvent.click(screen.getByRole("option", { name: "Festivos" }));
    expect(updateSubSpy).toHaveBeenCalledWith(
      "acc-1",
      expect.any(Array),
      "https://caldav.icloud.com/cal/holidays/",
    );
  });

  it("toggles native audio, blocker, and DND master switches", () => {
    const updatePrefsSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      updatePreferences: updatePrefsSpy,
      blockerStatus: {
        active: false,
        hosts_writable: true,
        dnd_available: true,
        native_audio_available: true,
        blocked_websites_count: 1,
        blocked_apps_count: 0,
        last_error: null,
      },
    });

    render(<SettingsView />);

    fireEvent.click(screen.getByRole("button", { name: "Sonido ambiental" }));
    fireEvent.click(screen.getByLabelText("Audio nativo del sistema (Tauri)"));
    expect(updatePrefsSpy).toHaveBeenCalledWith(
      expect.objectContaining({ native_audio_enabled: false }),
    );

    fireEvent.click(
      screen.getByRole("button", { name: "Bloqueador web y apps" }),
    );
    fireEvent.click(
      screen.getByLabelText("Activar bloqueador de distracciones durante Focus"),
    );
    expect(updatePrefsSpy).toHaveBeenCalledWith(
      expect.objectContaining({ blocker_enabled: true }),
    );

    fireEvent.click(
      screen.getByLabelText("Activar No Molestar (DND) durante Focus"),
    );
    expect(updatePrefsSpy).toHaveBeenCalledWith(
      expect.objectContaining({ dnd_enabled: true }),
    );
    expect(screen.queryByText("Diagnóstico del sistema")).not.toBeInTheDocument();
    expect(screen.queryByText(/Archivo hosts escribible/)).not.toBeInTheDocument();
  });

  it("creates and tests an outgoing webhook", () => {
    const saveWebhookSpy = vi.fn().mockResolvedValue(undefined);
    const testWebhookSpy = vi.fn().mockResolvedValue({
      status_code: 200,
      ok: true,
      error: null,
    });

    usePomodorumStore.setState({
      saveWebhook: saveWebhookSpy,
      testWebhook: testWebhookSpy,
      webhooks: [
        {
          id: "wh-1",
          name: "Home Assistant",
          url: "http://ha.local:8123/api/webhook/pomo",
          format: "home_assistant",
          events: ["session_started", "session_completed"],
          enabled: true,
          last_status_code: 200,
          last_error: null,
          last_triggered_at_ms: null,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
      ],
    });

    render(<SettingsView />);

    fireEvent.click(
      screen.getByRole("button", { name: "Webhooks y automatización" }),
    );

    fireEvent.change(screen.getByPlaceholderText("Ej. Home Assistant Oficina"), {
      target: { value: "Slack Alerts" },
    });
    fireEvent.change(screen.getByPlaceholderText("https://..."), {
      target: { value: "https://hooks.slack.com/services/T/B/X" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Formato" }),
    );
    fireEvent.click(screen.getByRole("option", { name: "Slack" }));
    fireEvent.click(screen.getByRole("button", { name: "Añadir webhook" }));

    expect(saveWebhookSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        name: "Slack Alerts",
        url: "https://hooks.slack.com/services/T/B/X",
        format: "slack",
        enabled: true,
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Probar" }));
    expect(testWebhookSpy).toHaveBeenCalledWith("wh-1");
  });

  it("manages local SQLite backups and two-step restore confirmation in sync tab", async () => {
    const loadBackupsSpy = vi.fn().mockResolvedValue(undefined);
    const createBackupSpy = vi.fn().mockResolvedValue({
      filename: "pomodorum-manual-2026-12-15.sqlite",
      path: "/backups/pomodorum-manual-2026-12-15.sqlite",
      size_bytes: 131_072,
      created_at_ms: 1_765_789_200_000,
    });
    const restoreBackupSpy = vi.fn().mockResolvedValue({
      restored_from: "/backups/pomodorum-2026-12-15.sqlite",
      safety_backup_path: "/backups/pomodorum-pre-restore.sqlite",
      integrity_ok: true,
    });
    usePomodorumStore.setState({
      loadBackups: loadBackupsSpy,
      createBackupNow: createBackupSpy,
      restoreBackup: restoreBackupSpy,
      backups: [
        {
          filename: "pomodorum-2026-12-15.sqlite",
          path: "/backups/pomodorum-2026-12-15.sqlite",
          size_bytes: 131_072,
          created_at_ms: 1_765_789_200_000,
        },
      ],
    });

    render(<SettingsView />);
    fireEvent.click(
      screen.getByRole("button", { name: "Datos, Backups y Sync" }),
    );
    expect(loadBackupsSpy).toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Crear backup ahora" }));
    expect(createBackupSpy).toHaveBeenCalledTimes(1);
    expect(
      await screen.findByText(/Copia creada: pomodorum-manual-2026-12-15\.sqlite/),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Restaurar" }));
    fireEvent.click(
      screen.getByRole("button", { name: "¿Confirmar restauración?" }),
    );
    await waitFor(() =>
      expect(restoreBackupSpy).toHaveBeenCalledWith(
        "/backups/pomodorum-2026-12-15.sqlite",
      ),
    );

    fireEvent.change(screen.getByPlaceholderText("/ruta/a/copia.sqlite"), {
      target: { value: "/externo/mi-copia.sqlite" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Restaurar archivo externo" }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "¿Confirmar restauración?" }),
    );
    await waitFor(() =>
      expect(restoreBackupSpy).toHaveBeenCalledWith("/externo/mi-copia.sqlite"),
    );
  });

  it("displays MCP server status, config snippet, and toggles MCP guardrails", () => {
    const loadMcpStatusSpy = vi.fn().mockResolvedValue(undefined);
    const updatePrefsSpy = vi.fn().mockImplementation(async (next) => {
      usePomodorumStore.setState({ preferences: next });
    });
    usePomodorumStore.setState({
      loadMcpStatus: loadMcpStatusSpy,
      updatePreferences: updatePrefsSpy,
      mcpStatus: {
        bridge_active: true,
        bridge_port: 43210,
        binary_detected: false,
        data_dir: "/tmp/pomodorum",
        recommended_config_json: '{\n  "mcpServers": { "pomodorum": {} }\n}',
        recent_activity: [
          {
            timestamp_ms: 1700000000000,
            tool_name: "get_daily_context",
            ok: true,
            error: null,
            duration_ms: 4,
          },
          {
            timestamp_ms: 1700000005000,
            tool_name: "start_focus",
            ok: false,
            error: "Control de temporizador desactivado",
            duration_ms: 1,
          },
        ],
      },
    });

    render(<SettingsView />);
    fireEvent.click(screen.getByRole("button", { name: "Asistentes IA (MCP)" }));

    expect(loadMcpStatusSpy).toHaveBeenCalled();
    expect(
      screen.getByText(/Puente en vivo activo \(127\.0\.0\.1:43210\)/),
    ).toBeInTheDocument();
    expect(screen.getByText(/"pomodorum"/)).toBeInTheDocument();
    expect(
      screen.getByText(/No se detectó el binario pomodorum-mcp/),
    ).toBeInTheDocument();
    expect(screen.getByText("get_daily_context")).toBeInTheDocument();
    expect(screen.getByText("start_focus")).toBeInTheDocument();
    expect(
      screen.getByText("Control de temporizador desactivado"),
    ).toBeInTheDocument();

    fireEvent.click(
      screen.getByLabelText("Permitir control del temporizador por MCP"),
    );
    expect(
      usePomodorumStore.getState().preferences?.mcp_allow_timer_control,
    ).toBe(true);

    fireEvent.click(
      screen.getByLabelText("Permitir borrados destructivos por MCP"),
    );
    expect(
      usePomodorumStore.getState().preferences?.mcp_allow_destructive_actions,
    ).toBe(true);

    fireEvent.click(screen.getByLabelText("Habilitar servidor MCP local"));
    expect(usePomodorumStore.getState().preferences?.mcp_enabled).toBe(false);
  });

  it("configures multi-transport sync with E2EE and runs sync now", async () => {
    const loadSyncSpy = vi.fn().mockResolvedValue(undefined);
    const saveSyncSpy = vi.fn().mockResolvedValue(undefined);
    const runSyncSpy = vi.fn().mockResolvedValue({
      mode: "folder",
      pushed_ops: 3,
      pulled_batches: 1,
      applied: 2,
      skipped_duplicate: 0,
      skipped_stale: 0,
      bootstrapped: false,
      compacted: false,
      synced_at_ms: 1_765_789_200_000,
    });

    usePomodorumStore.setState({
      loadSyncStatus: loadSyncSpy,
      saveSyncConfig: saveSyncSpy,
      runSyncNow: runSyncSpy,
      lastSyncReport: null,
      syncStatus: {
        device_id: "01960000-0000-7000-8000-000000000001",
        device_name: "PC Casa",
        mode: "disabled",
        folder_path: null,
        server_url: null,
        fallback_server_url: null,
        e2ee_enabled: false,
        has_e2ee_passphrase: false,
        has_server_token: false,
        auto_sync_enabled: true,
        sync_interval_secs: 60,
        p2p_port: 47219,
        p2p_listening_port: null,
        live_session_sync_enabled: false,
        live_sync_apply_blocker: true,
        live_sync_mute_remote_audio: true,
        pending_outbox_count: 3,
        last_sync_at_ms: null,
        last_error: null,
        paired_peers: [],
      },
    });

    render(<SettingsView />);
    fireEvent.click(
      screen.getByRole("button", { name: "Datos, Backups y Sync" }),
    );
    expect(loadSyncSpy).toHaveBeenCalled();

    fireEvent.click(
      screen.getByRole("button", { name: "Modo de sincronización" }),
    );
    fireEvent.click(
      screen.getByRole("option", {
        name: "Carpeta Append-Only (Drive / iCloud / OneDrive / Syncthing)",
      }),
    );

    fireEvent.change(screen.getByLabelText("Ruta de la carpeta sincronizada"), {
      target: { value: "/home/test/SyncFolder" },
    });

    fireEvent.click(
      screen.getByRole("switch", {
        name: "Cifrado de extremo a extremo (E2EE)",
      }),
    );
    fireEvent.change(screen.getByLabelText("Frase de paso compartida"), {
      target: { value: "clave-secreta" },
    });

    fireEvent.click(
      screen.getByRole("button", { name: "Guardar configuración" }),
    );
    await waitFor(() =>
      expect(saveSyncSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          mode: "folder",
          folder_path: "/home/test/SyncFolder",
          e2ee_enabled: true,
          e2ee_passphrase: "clave-secreta",
        }),
      ),
    );

    fireEvent.click(screen.getByRole("button", { name: "Sincronizar ahora" }));
    await waitFor(() => expect(runSyncSpy).toHaveBeenCalledTimes(1));
  });

  it("handles P2P pairing code generation, linking, and peer removal", async () => {
    const genCodeSpy = vi.fn().mockImplementation(async () => {
      usePomodorumStore.setState({
        p2pPairCode: {
          uri: "pomodorum-pair://v1/test",
          host: "192.168.10.20",
          port: 47219,
          device_id: "01960000-0000-7000-8000-000000000001",
          device_name: "PC Casa",
          e2ee_enabled: true,
        },
      });
    });
    const pairPeerSpy = vi.fn().mockImplementation(async () => {
      const cur = usePomodorumStore.getState().syncStatus!;
      usePomodorumStore.setState({
        syncStatus: {
          ...cur,
          paired_peers: [
            {
              peer_id: "01960000-0000-7000-8000-000000000002",
              name: "Pixel 9",
              address: "192.168.10.42:47219",
              last_seen_ms: null,
              created_at_ms: 1_000,
              updated_at_ms: 1_000,
            },
          ],
        },
      });
    });
    const removePeerSpy = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      generateP2pPairCode: genCodeSpy,
      pairP2pPeer: pairPeerSpy,
      removeP2pPeer: removePeerSpy,
      p2pPairCode: null,
      syncStatus: {
        device_id: "01960000-0000-7000-8000-000000000001",
        device_name: "PC Casa",
        mode: "p2p",
        folder_path: null,
        server_url: null,
        fallback_server_url: null,
        e2ee_enabled: true,
        has_e2ee_passphrase: true,
        has_server_token: false,
        auto_sync_enabled: true,
        sync_interval_secs: 60,
        p2p_port: 47219,
        p2p_listening_port: 47219,
        live_session_sync_enabled: false,
        live_sync_apply_blocker: true,
        live_sync_mute_remote_audio: true,
        pending_outbox_count: 0,
        last_sync_at_ms: null,
        last_error: null,
        paired_peers: [],
      },
    });

    render(<SettingsView />);
    fireEvent.click(
      screen.getByRole("button", { name: "Datos, Backups y Sync" }),
    );

    fireEvent.change(
      screen.getByLabelText("IP / Host opcional (Tailscale o LAN)"),
      { target: { value: "100.64.0.12" } },
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Generar código de emparejamiento" }),
    );
    await waitFor(() =>
      expect(genCodeSpy).toHaveBeenCalledWith("100.64.0.12"),
    );
    await waitFor(() =>
      expect(screen.getByTestId("p2p-pair-uri")).toHaveTextContent(
        "pomodorum-pair://v1/test",
      ),
    );

    fireEvent.change(
      screen.getByLabelText("Pegar código pomodorum-pair:// de otro dispositivo"),
      { target: { value: "pomodorum-pair://v1/remote" } },
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Vincular dispositivo" }),
    );
    await waitFor(() =>
      expect(pairPeerSpy).toHaveBeenCalledWith("pomodorum-pair://v1/remote"),
    );
    expect(screen.getByText("Pixel 9")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Quitar Pixel 9" }));
    await waitFor(() =>
      expect(removePeerSpy).toHaveBeenCalledWith(
        "01960000-0000-7000-8000-000000000002",
      ),
    );
  });

  it("configures blocker mode, 1-click packs, visual app picker, and category rules", async () => {
    const updatePrefsSpy = vi.fn().mockResolvedValue(undefined);
    const applyPackSpy = vi.fn().mockResolvedValue(undefined);
    const loadAppsSpy = vi.fn().mockResolvedValue(undefined);
    const upsertRuleSpy = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      updatePreferences: updatePrefsSpy,
      applyBlockPack: applyPackSpy,
      loadDiscoveredApps: loadAppsSpy,
      upsertBlockRule: upsertRuleSpy,
      categories: [
        {
          id: "cat-write",
          name: "Escritura",
          color_hex: "#3DA68A",
          default_duration_mins: 45,
          sort_order: 0,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
      ],
      blockPacks: [
        {
          id: "social",
          name_es: "Redes Sociales",
          name_en: "Social Media",
          description_es: "Feeds sociales",
          description_en: "Social feeds",
          domains: ["x.com", "reddit.com"],
        },
      ],
      discoveredApps: [
        {
          display_name: "Slack",
          process_name: "slack",
          identifier: "slack.desktop",
          is_running: true,
        },
        {
          display_name: "Steam",
          process_name: "steam",
          identifier: "steam.desktop",
          is_running: false,
        },
      ],
      blockRules: [
        {
          id: "r-global",
          rule_type: "website",
          pattern: "youtube.com",
          enabled: true,
          category_id: null,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
        {
          id: "r-cat",
          rule_type: "app",
          pattern: "discord",
          enabled: true,
          category_id: "cat-write",
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
      ],
    });

    render(<SettingsView />);

    fireEvent.click(
      screen.getByRole("button", { name: "Bloqueador web y apps" }),
    );

    // El selector de modo Suave/Estricto ya no existe (único modo simple y efectivo)
    expect(
      screen.queryByRole("button", { name: "Modo de bloqueo" }),
    ).not.toBeInTheDocument();

    // Seleccionar categoría objetivo "Escritura"
    fireEvent.click(
      screen.getByRole("button", {
        name: "Perfil objetivo (packs, apps y reglas nuevas)",
      }),
    );
    fireEvent.click(
      screen.getByRole("option", { name: "Categoría: Escritura" }),
    );

    // Activar pack en 1 clic sobre Escritura
    fireEvent.click(screen.getByRole("button", { name: "Activar" }));
    await waitFor(() =>
      expect(applyPackSpy).toHaveBeenCalledWith("social", true, "cat-write"),
    );

    // App Picker visual: explorar, buscar y bloquear en 1 clic
    fireEvent.click(screen.getByRole("button", { name: "Explorar apps" }));
    expect(loadAppsSpy).toHaveBeenCalled();

    fireEvent.change(
      screen.getByPlaceholderText("Buscar app o proceso..."),
      { target: { value: "slack" } },
    );
    expect(screen.getByText("Slack")).toBeInTheDocument();
    expect(screen.queryByText("Steam")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Bloquear" }));
    expect(upsertRuleSpy).toHaveBeenCalledWith(
      null,
      "app",
      "slack",
      true,
      "cat-write",
    );

    // Añadir regla manual con categoría Escritura y filtrar listado
    fireEvent.change(
      screen.getByPlaceholderText("x.com, youtube.com, Slack..."),
      { target: { value: "twitch.tv" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Añadir" }));
    expect(upsertRuleSpy).toHaveBeenCalledWith(
      null,
      "website",
      "twitch.tv",
      true,
      "cat-write",
    );

    fireEvent.click(screen.getByRole("button", { name: "Escritura" }));
    expect(screen.getByText("discord")).toBeInTheDocument();
    expect(screen.queryByText("youtube.com")).not.toBeInTheDocument();
  });

  it("renders browser extension bridge card, refreshes heartbeat status, rotates token, and shows allow/path rule badges", async () => {
    const rotateSpy = vi.fn().mockResolvedValue(undefined);
    const loadBridgeSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      loadExtensionBridgeStatus: loadBridgeSpy,
      rotateExtensionBridgeToken: rotateSpy,
      extensionBridgeStatus: {
        running: true,
        port: 47821,
        token: "tok-1",
        pairing_uri: "pomodorum-ext://127.0.0.1:47821?token=tok-1",
        last_heartbeat_ms: null,
      },
      blockRules: [
        {
          id: "r-path",
          rule_type: "website",
          pattern: "youtube.com/shorts",
          enabled: true,
          category_id: null,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
        {
          id: "r-allow",
          rule_type: "website",
          pattern: "!youtube.com/watch",
          enabled: true,
          category_id: null,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
      ],
    });

    render(<SettingsView />);
    fireEvent.click(
      screen.getByRole("button", { name: "Bloqueador web y apps" }),
    );

    expect(loadBridgeSpy).toHaveBeenCalled();
    expect(screen.getByText("Extensión de navegador")).toBeInTheDocument();
    expect(screen.getByText("Pendiente de emparejar")).toBeInTheDocument();
    expect(
      screen.getByText("pomodorum-ext://127.0.0.1:47821?token=tok-1"),
    ).toBeInTheDocument();
    expect(screen.getByText("permitir")).toBeInTheDocument();
    expect(screen.getAllByText("ruta").length).toBe(2);

    // Simular heartbeat reciente desde la extensión -> muestra Conectada
    usePomodorumStore.setState({
      extensionBridgeStatus: {
        running: true,
        port: 47821,
        token: "tok-1",
        pairing_uri: "pomodorum-ext://127.0.0.1:47821?token=tok-1",
        last_heartbeat_ms: Date.now(),
      },
    });
    expect(await screen.findByText("Conectada")).toBeInTheDocument();
    expect(screen.getByText(/Última sincronización:/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Rotar token" }));
    await waitFor(() => expect(rotateSpy).toHaveBeenCalled());
  });

  it("re-enables a disabled app rule from Visual App Picker instead of deleting it", async () => {
    const upsertRuleSpy = vi.fn().mockResolvedValue(undefined);
    const deleteRuleSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      upsertBlockRule: upsertRuleSpy,
      deleteBlockRule: deleteRuleSpy,
      discoveredApps: [
        {
          display_name: "Spotify",
          process_name: "spotify",
          identifier: "spotify.desktop",
          is_running: false,
        },
      ],
      blockRules: [
        {
          id: "r-spotify-disabled",
          rule_type: "app",
          pattern: "spotify",
          enabled: false,
          category_id: null,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
      ],
    });

    render(<SettingsView />);
    fireEvent.click(
      screen.getByRole("button", { name: "Bloqueador web y apps" }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Bloquear" }));
    expect(deleteRuleSpy).not.toHaveBeenCalled();
    expect(upsertRuleSpy).toHaveBeenCalledWith(
      "r-spotify-disabled",
      "app",
      "spotify",
      true,
      null,
    );
  });

  it("disables DND toggle and hides URL scheme card when platform capabilities are false", () => {
    usePomodorumStore.setState({
      capabilities: {
        tray_text: true,
        floating_mini_timer: true,
        global_shortcuts: true,
        web_blocker: true,
        app_blocker: true,
        system_dnd: false,
        native_notifications: true,
        haptics: false,
        system_calendar_read: true,
        system_calendar_write: true,
        idle_detection: true,
        prefer_native_audio: false,
        url_scheme: false,
      },
    });

    render(<SettingsView />);

    fireEvent.click(
      screen.getByRole("button", { name: "Bloqueador web y apps" }),
    );
    const dndToggle = screen.getByLabelText(
      "Activar No Molestar (DND) durante Focus",
    );
    expect(dndToggle).toBeDisabled();
    expect(
      screen.getByText(/No disponible automáticamente en esta plataforma/i),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Atajos/i }));
    expect(screen.queryByText(/pomodorum:\/\/\/start/i)).not.toBeInTheDocument();
  });

  it("shows URL scheme card only when capabilities.url_scheme is true", () => {
    usePomodorumStore.setState({
      capabilities: {
        tray_text: true,
        floating_mini_timer: true,
        global_shortcuts: true,
        web_blocker: true,
        app_blocker: true,
        system_dnd: true,
        native_notifications: true,
        haptics: false,
        system_calendar_read: true,
        system_calendar_write: true,
        idle_detection: true,
        prefer_native_audio: false,
        url_scheme: true,
      },
    });

    render(<SettingsView />);
    fireEvent.click(screen.getByRole("button", { name: /Atajos/i }));
    expect(screen.getByText(/pomodorum:\/\/\/start/i)).toBeInTheDocument();
  });
});

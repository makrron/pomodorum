import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SyncSettingsPanel } from "./SyncSettingsPanel";
import { pomodorumApi, type PomodorumApi } from "../lib/ipc";
import type { SyncStatusSnapshot } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";

const BASE_SYNC_STATUS: SyncStatusSnapshot = {
  device_id: "01940000-0000-7000-8000-000000000001",
  device_name: "Debian",
  mode: "http_server",
  folder_path: null,
  server_url: "http://100.64.0.10:8787",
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
  pending_outbox_count: 2,
  last_sync_at_ms: null,
  last_error: null,
  paired_peers: [],
};

describe("SyncSettingsPanel", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    usePomodorumStore.setState({
      syncStatus: { ...BASE_SYNC_STATUS },
      syncRunning: false,
      lastSyncReport: null,
      error: null,
      loadSyncStatus: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("deshabilita Sincronizar ahora sin emparejar en modo http_server y muestra aviso", () => {
    render(<SyncSettingsPanel />);

    const syncBtn = screen.getByRole("button", { name: "Sincronizar ahora" });
    expect(syncBtn).toBeDisabled();
    expect(
      screen.getByText("Empareja este dispositivo antes de sincronizar."),
    ).toBeInTheDocument();
  });

  it("extrae el mensaje real de un rechazo IpcError { message } al emparejar sin mostrar [object Object]", async () => {
    const errMsg =
      "error emparejando con servidor (401 Unauthorized): Secreto de emparejamiento incorrecto";
    vi.spyOn(
      pomodorumApi as Required<Pick<PomodorumApi, "pairSyncServer">>,
      "pairSyncServer",
    ).mockRejectedValueOnce({
      message: errMsg,
    });
    const loadSyncStatusSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ loadSyncStatus: loadSyncStatusSpy });

    await usePomodorumStore.getState().pairSyncServer({
      server_url: "http://100.64.0.10:8787",
      pairing_secret: "wrong",
      device_name: "Debian",
    });

    await waitFor(() => {
      const storeErr = usePomodorumStore.getState().error;
      expect(storeErr).toBe(errMsg);
      expect(storeErr).not.toContain("[object Object]");
      expect(loadSyncStatusSpy).toHaveBeenCalled();
    });
  });

  it("interpola correctamente el resumen de sincronización sin llaves literales", () => {
    usePomodorumStore.setState({
      syncStatus: { ...BASE_SYNC_STATUS, has_server_token: true },
      lastSyncReport: {
        mode: "http_server",
        pushed_ops: 4,
        pulled_batches: 1,
        applied: 3,
        skipped_duplicate: 1,
        skipped_stale: 0,
        bootstrapped: true,
        compacted: false,
        synced_at_ms: Date.now(),
      },
    });

    render(<SyncSettingsPanel />);

    const report = screen.getByTestId("sync-run-report");
    expect(report).toHaveTextContent("Subidas: 4 · Aplicadas: 3 · Duplicadas: 1");
    expect(report.textContent).not.toContain("{");
    expect(
      screen.getByRole("button", { name: "Sincronizar ahora" }),
    ).not.toBeDisabled();
  });

  it("guarda la configuración en modo http_server antes de emparejar si el formulario está modificado", async () => {
    const saveSpy = vi.fn().mockResolvedValue(undefined);
    const pairSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      syncStatus: { ...BASE_SYNC_STATUS, mode: "folder" },
      saveSyncConfig: saveSpy,
      pairSyncServer: pairSpy,
    });

    render(<SyncSettingsPanel />);

    fireEvent.click(screen.getByRole("button", { name: "Modo de sincronización" }));
    fireEvent.click(
      screen.getByRole("option", {
        name: "Servidor propio (pomodorum-sync-server)",
      }),
    );

    fireEvent.change(screen.getByLabelText("URL del servidor self-hosted (Docker)"), {
      target: { value: "http://100.64.0.10:8787" },
    });
    fireEvent.change(
      screen.getByLabelText("URL secundaria / Tailscale (opcional)"),
      { target: { value: "http://192.168.1.10:8787" } },
    );
    fireEvent.change(
      screen.getByLabelText("Secreto de emparejamiento (si el servidor lo exige)"),
      { target: { value: "mi-secreto" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Emparejar dispositivo" }));

    await waitFor(() => {
      expect(saveSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          mode: "http_server",
          server_url: "http://100.64.0.10:8787",
          fallback_server_url: "http://192.168.1.10:8787",
        }),
      );
      expect(pairSpy).toHaveBeenCalledWith({
        server_url: "http://100.64.0.10:8787",
        fallback_server_url: "http://192.168.1.10:8787",
        pairing_secret: "mi-secreto",
        device_name: "Debian",
      });
    });
  });

  it("abre el dashboard externo al pulsar Abrir dashboard", () => {
    const openSpy = vi
      .spyOn(
        pomodorumApi as Required<Pick<PomodorumApi, "openExternalUrl">>,
        "openExternalUrl",
      )
      .mockResolvedValueOnce(undefined);

    render(<SyncSettingsPanel />);

    fireEvent.click(screen.getByRole("button", { name: "Abrir dashboard" }));
    expect(openSpy).toHaveBeenCalledWith("http://100.64.0.10:8787");
  });
});

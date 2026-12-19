import { useEffect, useState } from "react";
import { Check, Copy, ExternalLink, Radio, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";

import { useI18n } from "../lib/i18n";
import { pomodorumApi } from "../lib/ipc";
import type { LiveSyncStatus, SyncTransportKind } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { SessionSelect } from "./SessionSelect";

export function SyncSettingsPanel() {
  const syncStatus = usePomodorumStore((s) => s.syncStatus);
  const syncRunning = usePomodorumStore((s) => s.syncRunning);
  const lastSyncReport = usePomodorumStore((s) => s.lastSyncReport);
  const p2pPairCode = usePomodorumStore((s) => s.p2pPairCode);
  const discoveredLanPeers = usePomodorumStore((s) => s.discoveredLanPeers);
  const discoveringPeers = usePomodorumStore((s) => s.discoveringPeers);
  const loadSyncStatus = usePomodorumStore((s) => s.loadSyncStatus);
  const saveSyncConfig = usePomodorumStore((s) => s.saveSyncConfig);
  const pairSyncServer = usePomodorumStore((s) => s.pairSyncServer);
  const runSyncNow = usePomodorumStore((s) => s.runSyncNow);
  const generateP2pPairCode = usePomodorumStore((s) => s.generateP2pPairCode);
  const pairP2pPeer = usePomodorumStore((s) => s.pairP2pPeer);
  const removeP2pPeer = usePomodorumStore((s) => s.removeP2pPeer);
  const discoverP2pPeers = usePomodorumStore((s) => s.discoverP2pPeers);
  const { t } = useI18n();

  const [deviceName, setDeviceName] = useState("Pomodorum");
  const [mode, setMode] = useState<SyncTransportKind>("disabled");
  const [folderPath, setFolderPath] = useState("");
  const [serverUrl, setServerUrl] = useState("");
  const [fallbackServerUrl, setFallbackServerUrl] = useState("");
  const [pairingSecret, setPairingSecret] = useState("");
  const [e2eeEnabled, setE2eeEnabled] = useState(false);
  const [passphrase, setPassphrase] = useState("");
  const [autoSync, setAutoSync] = useState(true);
  const [intervalSecs, setIntervalSecs] = useState("60");
  const [p2pPort, setP2pPort] = useState("47219");
  const [liveSessionSync, setLiveSessionSync] = useState(false);
  const [liveApplyBlocker, setLiveApplyBlocker] = useState(true);
  const [liveMuteRemoteAudio, setLiveMuteRemoteAudio] = useState(true);
  const [liveStatus, setLiveStatus] = useState<LiveSyncStatus | null>(null);
  const [p2pHostOverride, setP2pHostOverride] = useState("");
  const [pairUriInput, setPairUriInput] = useState("");
  const [pairCopied, setPairCopied] = useState(false);
  const [lanScanned, setLanScanned] = useState(false);
  const [savedFeedback, setSavedFeedback] = useState(false);
  const [formDirty, setFormDirty] = useState(false);

  useEffect(() => {
    void loadSyncStatus();
  }, [loadSyncStatus]);

  useEffect(() => {
    if (mode !== "http_server" || !pomodorumApi.getLiveSyncStatus) {
      return;
    }
    let cancelled = false;
    const poll = async () => {
      try {
        const next = await pomodorumApi.getLiveSyncStatus?.();
        if (!cancelled && next) {
          setLiveStatus(next);
        }
      } catch {
        // Ignorar error puntual de telemetría
      }
    };
    void poll();
    const timer = setInterval(() => {
      void poll();
    }, 3000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [mode, syncStatus?.live_session_sync_enabled, syncStatus?.has_server_token]);

  useEffect(() => {
    if (!syncStatus) return;
    setDeviceName(syncStatus.device_name);
    setMode(syncStatus.mode);
    setFolderPath(syncStatus.folder_path ?? "");
    setServerUrl(syncStatus.server_url ?? "");
    setFallbackServerUrl(syncStatus.fallback_server_url ?? "");
    setE2eeEnabled(syncStatus.e2ee_enabled);
    setAutoSync(syncStatus.auto_sync_enabled);
    setIntervalSecs(String(syncStatus.sync_interval_secs || 60));
    setP2pPort(String(syncStatus.p2p_port || 47219));
    setLiveSessionSync(syncStatus.live_session_sync_enabled);
    setLiveApplyBlocker(syncStatus.live_sync_apply_blocker);
    setLiveMuteRemoteAudio(syncStatus.live_sync_mute_remote_audio);
    setFormDirty(false);
  }, [syncStatus]);

  const handleSave = async () => {
    await saveSyncConfig({
      device_name: deviceName.trim() || "Pomodorum",
      mode,
      folder_path: folderPath.trim() || null,
      server_url: serverUrl.trim() || null,
      fallback_server_url: fallbackServerUrl.trim() || null,
      e2ee_enabled: e2eeEnabled,
      e2ee_passphrase: passphrase.trim() || null,
      auto_sync_enabled: autoSync,
      sync_interval_secs: Number(intervalSecs) || 60,
      p2p_port: Number(p2pPort) || 47219,
      live_session_sync_enabled: liveSessionSync,
      live_sync_apply_blocker: liveApplyBlocker,
      live_sync_mute_remote_audio: liveMuteRemoteAudio,
    });
    setPassphrase("");
    setFormDirty(false);
    setSavedFeedback(true);
    setTimeout(() => setSavedFeedback(false), 2500);
  };

  const handleToggleLiveOption = async (
    nextLive: boolean,
    nextBlocker: boolean,
    nextMute: boolean,
  ) => {
    setLiveSessionSync(nextLive);
    setLiveApplyBlocker(nextBlocker);
    setLiveMuteRemoteAudio(nextMute);
    await saveSyncConfig({
      device_name: deviceName.trim() || "Pomodorum",
      mode,
      folder_path: folderPath.trim() || null,
      server_url: serverUrl.trim() || null,
      fallback_server_url: fallbackServerUrl.trim() || null,
      e2ee_enabled: e2eeEnabled,
      e2ee_passphrase: passphrase.trim() || null,
      auto_sync_enabled: autoSync,
      sync_interval_secs: Number(intervalSecs) || 60,
      p2p_port: Number(p2pPort) || 47219,
      live_session_sync_enabled: nextLive,
      live_sync_apply_blocker: nextBlocker,
      live_sync_mute_remote_audio: nextMute,
    });
    if (pomodorumApi.getLiveSyncStatus) {
      try {
        setLiveStatus(await pomodorumApi.getLiveSyncStatus());
      } catch {
        // Ignorar error puntual
      }
    }
  };

  const handleSyncNow = async () => {
    if (formDirty) {
      await handleSave();
    }
    await runSyncNow();
  };

  const handlePair = async () => {
    if (!serverUrl.trim()) return;
    if (formDirty) {
      await saveSyncConfig({
        device_name: deviceName.trim() || "Pomodorum",
        mode: "http_server",
        folder_path: folderPath.trim() || null,
        server_url: serverUrl.trim() || null,
        fallback_server_url: fallbackServerUrl.trim() || null,
        e2ee_enabled: e2eeEnabled,
        e2ee_passphrase: passphrase.trim() || null,
        auto_sync_enabled: autoSync,
        sync_interval_secs: Number(intervalSecs) || 60,
        p2p_port: Number(p2pPort) || 47219,
        live_session_sync_enabled: liveSessionSync,
        live_sync_apply_blocker: liveApplyBlocker,
        live_sync_mute_remote_audio: liveMuteRemoteAudio,
      });
      setPassphrase("");
      setFormDirty(false);
    }
    await pairSyncServer({
      server_url: serverUrl.trim(),
      fallback_server_url: fallbackServerUrl.trim() || null,
      pairing_secret: pairingSecret.trim() || null,
      device_name: deviceName.trim() || null,
    });
    setPairingSecret("");
  };

  const handleOpenDashboard = () => {
    const trimmed = serverUrl.trim();
    if (!trimmed) return;
    void pomodorumApi.openExternalUrl?.(trimmed);
  };

  const canOpenDashboard =
    serverUrl.trim().startsWith("http://") ||
    serverUrl.trim().startsWith("https://");
  const httpUnpaired = mode === "http_server" && !syncStatus?.has_server_token;

  return (
    <div className="space-y-4 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 text-xs">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div>
          <p className="text-sm font-medium text-[var(--text-primary)]">
            {t("settings.syncTitle")}
          </p>
          <p className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
            {t("settings.syncDesc")}
          </p>
        </div>
        {syncStatus && (
          <span className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 font-mono text-[10px] text-[var(--text-secondary)]">
            ID: {syncStatus.device_id.slice(0, 8)}…
          </span>
        )}
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
        <label className="space-y-1">
          <span className="block font-medium text-[var(--text-primary)]">
            {t("settings.syncModeLabel")}
          </span>
          <SessionSelect<SyncTransportKind>
            ariaLabel={t("settings.syncModeLabel")}
            value={mode}
            onChange={(val) => {
              setMode(val);
              setFormDirty(true);
            }}
            buttonClassName="h-9 w-full bg-[var(--bg-elevated)] px-3 text-xs"
            options={[
              { value: "disabled", label: t("settings.syncModeDisabled") },
              { value: "folder", label: t("settings.syncModeFolder") },
              { value: "http_server", label: t("settings.syncModeHttp") },
              { value: "p2p", label: t("settings.syncModeP2p") },
            ]}
          />
        </label>

        <label className="space-y-1">
          <span className="block font-medium text-[var(--text-primary)]">
            {t("settings.syncDeviceName")}
          </span>
          <input
            type="text"
            value={deviceName}
            onChange={(e) => {
              setDeviceName(e.target.value);
              setFormDirty(true);
            }}
            aria-label={t("settings.syncDeviceName")}
            className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs text-[var(--text-primary)]"
          />
        </label>
      </div>

      {mode === "folder" && (
        <div className="space-y-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/50 p-3">
          <label className="block space-y-1">
            <span className="block font-medium text-[var(--text-primary)]">
              {t("settings.syncFolderPath")}
            </span>
            <input
              type="text"
              value={folderPath}
              onChange={(e) => {
                setFolderPath(e.target.value);
                setFormDirty(true);
              }}
              placeholder={t("settings.syncFolderPlaceholder")}
              aria-label={t("settings.syncFolderPath")}
              className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 font-mono text-xs text-[var(--text-primary)]"
            />
          </label>
          <p className="text-[11px] text-[var(--text-secondary)]">
            {t("settings.syncFolderHint")}
          </p>
        </div>
      )}

      {mode === "http_server" && (
        <div className="space-y-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/50 p-3">
          <div className="grid gap-2.5 sm:grid-cols-2">
            <label className="space-y-1">
              <span className="block font-medium text-[var(--text-primary)]">
                {t("settings.syncServerUrl")}
              </span>
              <input
                type="url"
                value={serverUrl}
                onChange={(e) => {
                  setServerUrl(e.target.value);
                  setFormDirty(true);
                }}
                placeholder={t("settings.syncServerPlaceholder")}
                aria-label={t("settings.syncServerUrl")}
                className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 font-mono text-xs text-[var(--text-primary)]"
              />
            </label>
            <label className="space-y-1">
              <span className="block font-medium text-[var(--text-primary)]">
                {t("settings.syncPairingSecret")}
              </span>
              <input
                type="password"
                value={pairingSecret}
                onChange={(e) => setPairingSecret(e.target.value)}
                aria-label={t("settings.syncPairingSecret")}
                className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs text-[var(--text-primary)]"
              />
            </label>
          </div>
          <label className="block space-y-1">
            <span className="block font-medium text-[var(--text-primary)]">
              {t("settings.syncFallbackUrl")}
            </span>
            <input
              type="url"
              value={fallbackServerUrl}
              onChange={(e) => {
                setFallbackServerUrl(e.target.value);
                setFormDirty(true);
              }}
              placeholder={t("settings.syncFallbackPlaceholder")}
              aria-label={t("settings.syncFallbackUrl")}
              className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 font-mono text-xs text-[var(--text-primary)]"
            />
          </label>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-[11px] text-[var(--text-secondary)]">
              {syncStatus?.has_server_token
                ? t("settings.syncPairedOk")
                : t("settings.syncPairedMissing")}
            </span>
            <div className="flex flex-wrap items-center gap-2">
              {canOpenDashboard && (
                <button
                  type="button"
                  onClick={handleOpenDashboard}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  {t("settings.syncOpenDashboard")}
                </button>
              )}
              <button
                type="button"
                onClick={() => void handlePair()}
                disabled={syncRunning || !serverUrl.trim()}
                className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110 disabled:opacity-50"
              >
                {t("settings.syncPairBtn")}
              </button>
            </div>
          </div>
          <p className="text-[11px] text-[var(--text-secondary)]">
            {t("settings.syncServerHint")}
          </p>
          <div className="space-y-2 border-t border-[var(--border-subtle)]/70 pt-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <label className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                <input
                  type="checkbox"
                  checked={liveSessionSync}
                  onChange={(e) => {
                    void handleToggleLiveOption(
                      e.target.checked,
                      liveApplyBlocker,
                      liveMuteRemoteAudio,
                    );
                  }}
                  className="h-4 w-4 rounded border-[var(--border-subtle)] accent-[var(--accent-focus)]"
                />
                <span>{t("settings.syncLiveEnabled")}</span>
              </label>
              {liveStatus && (
                <span
                  data-testid="live-sync-status-badge"
                  className={`inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[10px] font-medium ${
                    liveStatus.state === "connected"
                      ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-400"
                      : liveStatus.state === "connecting"
                        ? "border-amber-500/40 bg-amber-500/10 text-amber-400"
                        : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                  }`}
                  title={liveStatus.last_error ?? liveStatus.active_url ?? undefined}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      liveStatus.state === "connected"
                        ? "bg-emerald-400"
                        : liveStatus.state === "connecting"
                          ? "bg-amber-400"
                          : "bg-[var(--text-secondary)]"
                    }`}
                  />
                  {liveStatus.state === "connected"
                    ? `${t("settings.syncLiveStateConnected")} · rev #${liveStatus.revision}`
                    : liveStatus.state === "connecting"
                      ? t("settings.syncLiveStateConnecting")
                      : liveStatus.state === "disconnected"
                        ? t("settings.syncLiveStateDisconnected")
                        : liveStatus.state === "unpaired"
                          ? t("settings.syncLiveStateUnpaired")
                          : t("settings.syncLiveStateDisabled")}
                </span>
              )}
            </div>
            {liveSessionSync && (
              <div className="space-y-1.5 pl-6">
                <label className="flex items-center gap-2 text-[11px] text-[var(--text-secondary)]">
                  <input
                    type="checkbox"
                    checked={liveApplyBlocker}
                    onChange={(e) => {
                      void handleToggleLiveOption(
                        liveSessionSync,
                        e.target.checked,
                        liveMuteRemoteAudio,
                      );
                    }}
                    className="h-3.5 w-3.5 rounded border-[var(--border-subtle)] accent-[var(--accent-focus)]"
                  />
                  <span>{t("settings.syncLiveBlocker")}</span>
                </label>
                <label className="flex items-center gap-2 text-[11px] text-[var(--text-secondary)]">
                  <input
                    type="checkbox"
                    checked={liveMuteRemoteAudio}
                    onChange={(e) => {
                      void handleToggleLiveOption(
                        liveSessionSync,
                        liveApplyBlocker,
                        e.target.checked,
                      );
                    }}
                    className="h-3.5 w-3.5 rounded border-[var(--border-subtle)] accent-[var(--accent-focus)]"
                  />
                  <span>{t("settings.syncLiveMuteAudio")}</span>
                </label>
              </div>
            )}
          </div>
        </div>
      )}

      {mode === "p2p" && (
        <div className="space-y-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/50 p-3">
          <div className="flex flex-wrap items-end justify-between gap-2">
            <div className="flex flex-wrap items-end gap-2">
              <label className="space-y-1">
                <span className="block font-medium text-[var(--text-primary)]">
                  {t("settings.syncP2pPort")}
                </span>
                <input
                  type="number"
                  min={1024}
                  max={65535}
                  value={p2pPort}
                  onChange={(e) => {
                    setP2pPort(e.target.value);
                    setFormDirty(true);
                  }}
                  aria-label={t("settings.syncP2pPort")}
                  className="h-9 w-32 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 tabular-nums text-xs text-[var(--text-primary)]"
                />
              </label>
              <label className="space-y-1">
                <span className="block font-medium text-[var(--text-primary)]">
                  {t("settings.syncP2pHostOverride")}
                </span>
                <input
                  type="text"
                  value={p2pHostOverride}
                  onChange={(e) => setP2pHostOverride(e.target.value)}
                  placeholder={t("settings.syncP2pHostOverridePlaceholder")}
                  aria-label={t("settings.syncP2pHostOverride")}
                  className="h-9 w-52 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 font-mono text-xs text-[var(--text-primary)]"
                />
              </label>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              {syncStatus?.p2p_listening_port && (
                <span className="rounded-lg border border-[var(--accent-ok)]/40 bg-[var(--accent-ok)]/10 px-2.5 py-1 text-[11px] text-[var(--text-primary)]">
                  {t("settings.syncP2pListening", {
                    port: syncStatus.p2p_listening_port,
                  })}
                </span>
              )}
              <button
                type="button"
                onClick={() => void generateP2pPairCode(p2pHostOverride.trim() || null)}
                className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110"
              >
                {t("settings.syncP2pGenCode")}
              </button>
              <button
                type="button"
                onClick={() => {
                  setLanScanned(true);
                  void discoverP2pPeers();
                }}
                disabled={discoveringPeers}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110 disabled:opacity-50"
              >
                <Radio className="h-3.5 w-3.5" />
                {discoveringPeers
                  ? t("settings.syncP2pDiscovering")
                  : t("settings.syncP2pDiscoverBtn")}
              </button>
            </div>
          </div>

          {p2pPairCode && (
            <div className="space-y-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                  {p2pPairCode.host}:{p2pPairCode.port}
                </span>
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(p2pPairCode.uri);
                    setPairCopied(true);
                    setTimeout(() => setPairCopied(false), 2000);
                  }}
                  className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 py-1 text-[10px] font-medium text-[var(--text-primary)]"
                >
                  {pairCopied ? (
                    <>
                      <Check className="h-3 w-3 text-[var(--accent-ok)]" />
                      {t("settings.syncP2pCopied")}
                    </>
                  ) : (
                    <>
                      <Copy className="h-3 w-3" />
                      {t("settings.syncP2pCopyCode")}
                    </>
                  )}
                </button>
              </div>
              <p
                data-testid="p2p-pair-uri"
                className="break-all font-mono text-[10px] text-[var(--text-primary)]"
              >
                {p2pPairCode.uri}
              </p>
            </div>
          )}

          {lanScanned && !discoveringPeers && (
            <div className="space-y-1">
              {discoveredLanPeers.length === 0 ? (
                <p className="text-[11px] text-[var(--text-secondary)]">
                  {t("settings.syncP2pNoLanPeers")}
                </p>
              ) : (
                <ul className="space-y-1">
                  {discoveredLanPeers.map((peer) => (
                    <li
                      key={peer.device_id}
                      className="flex items-center justify-between rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11px]"
                    >
                      <span>
                        <strong>{peer.device_name}</strong> · {peer.host}:
                        {peer.port}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="text"
              value={pairUriInput}
              onChange={(e) => setPairUriInput(e.target.value)}
              placeholder={t("settings.syncP2pPasteCode")}
              aria-label={t("settings.syncP2pPasteCode")}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 font-mono text-xs text-[var(--text-primary)]"
            />
            <button
              type="button"
              onClick={() => {
                if (!pairUriInput.trim()) return;
                void pairP2pPeer(pairUriInput.trim()).then(() =>
                  setPairUriInput(""),
                );
              }}
              disabled={!pairUriInput.trim()}
              className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110 disabled:opacity-50"
            >
              {t("settings.syncP2pPairBtn")}
            </button>
          </div>

          <div className="space-y-1">
            <p className="font-medium text-[var(--text-primary)]">
              {t("settings.syncP2pPeersTitle")}
            </p>
            {!syncStatus || syncStatus.paired_peers.length === 0 ? (
              <p className="text-[11px] text-[var(--text-secondary)]">
                {t("settings.syncP2pNoPeers")}
              </p>
            ) : (
              <ul className="space-y-1">
                {syncStatus.paired_peers.map((peer) => (
                  <li
                    key={peer.peer_id}
                    className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11px]"
                  >
                    <div className="min-w-0">
                      <p className="truncate font-medium text-[var(--text-primary)]">
                        {peer.name}
                      </p>
                      <p className="truncate font-mono text-[10px] text-[var(--text-secondary)]">
                        {peer.address}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => void removeP2pPeer(peer.peer_id)}
                      aria-label={`${t("settings.syncP2pRemovePeer")} ${peer.name}`}
                      className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2 py-1 text-[10px] text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
                    >
                      <Trash2 className="h-3 w-3" />
                      {t("settings.syncP2pRemovePeer")}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      )}

      <div className="space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
        <div className="flex items-center justify-between gap-3">
          <div>
            <p className="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
              <ShieldCheck className="h-3.5 w-3.5 text-[var(--accent-ok)]" />
              {t("settings.syncE2eeLabel")}
            </p>
            <p className="text-[11px] text-[var(--text-secondary)]">
              {t("settings.syncE2eeDesc")}
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={e2eeEnabled}
            aria-label={t("settings.syncE2eeLabel")}
            onClick={() => {
              setE2eeEnabled((v) => !v);
              setFormDirty(true);
            }}
            className={`h-6 w-11 rounded-full transition ${
              e2eeEnabled ? "bg-[var(--accent-focus)]" : "bg-[var(--bg-elevated)]"
            }`}
          >
            <span
              className={`block h-5 w-5 rounded-full bg-white shadow transition-transform ${
                e2eeEnabled ? "translate-x-5" : "translate-x-0.5"
              }`}
            />
          </button>
        </div>

        {e2eeEnabled && (
          <div className="space-y-1">
            <label className="block space-y-1">
              <span className="block font-medium text-[var(--text-primary)]">
                {t("settings.syncPassphraseLabel")}
              </span>
              <input
                type="password"
                value={passphrase}
                onChange={(e) => {
                  setPassphrase(e.target.value);
                  setFormDirty(true);
                }}
                placeholder={t("settings.syncPassphrasePlaceholder")}
                aria-label={t("settings.syncPassphraseLabel")}
                className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs text-[var(--text-primary)]"
              />
            </label>
            {syncStatus?.has_e2ee_passphrase && (
              <p className="text-[10px] text-[var(--accent-ok)]">
                {t("settings.syncPassphraseSaved")}
              </p>
            )}
          </div>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] pt-3">
        <div className="flex items-center gap-2.5">
          <button
            type="button"
            role="switch"
            aria-checked={autoSync}
            aria-label={t("settings.syncAutoLabel")}
            onClick={() => {
              setAutoSync((v) => !v);
              setFormDirty(true);
            }}
            className={`h-6 w-11 rounded-full transition ${
              autoSync ? "bg-[var(--accent-focus)]" : "bg-[var(--bg-elevated)]"
            }`}
          >
            <span
              className={`block h-5 w-5 rounded-full bg-white shadow transition-transform ${
                autoSync ? "translate-x-5" : "translate-x-0.5"
              }`}
            />
          </button>
          <span className="font-medium text-[var(--text-primary)]">
            {t("settings.syncAutoLabel")}
          </span>
        </div>

        <SessionSelect<string>
          ariaLabel={t("settings.syncIntervalLabel")}
          value={intervalSecs}
          onChange={(val) => {
            setIntervalSecs(val);
            setFormDirty(true);
          }}
          align="right"
          buttonClassName="tabular-nums h-8 min-w-[96px] bg-[var(--bg-elevated)] px-3 text-xs"
          options={[
            { value: "30", label: "30 s" },
            { value: "60", label: "60 s" },
            { value: "300", label: "5 min" },
          ]}
        />
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3">
        <div className="space-y-0.5 text-[11px] text-[var(--text-secondary)]">
          <p className="tabular-nums">
            {t("settings.syncPendingOps")}:{" "}
            <strong className="text-[var(--text-primary)]">
              {syncStatus?.pending_outbox_count ?? 0}
            </strong>{" "}
            · {t("settings.syncLastAt")}:{" "}
            {syncStatus?.last_sync_at_ms
              ? new Date(syncStatus.last_sync_at_ms).toLocaleTimeString()
              : t("settings.syncNever")}
          </p>
          {syncStatus?.last_error && (
            <p className="break-words text-[var(--accent-focus)]">
              {syncStatus.last_error}
            </p>
          )}
          {httpUnpaired && (
            <p className="text-[11px] text-[var(--text-secondary)]">
              {t("settings.syncPairRequiredHint")}
            </p>
          )}
          {lastSyncReport && (
            <p data-testid="sync-run-report" className="text-[var(--accent-ok)]">
              {t("settings.syncResult", {
                pushed: lastSyncReport.pushed_ops,
                applied: lastSyncReport.applied,
                dups: lastSyncReport.skipped_duplicate,
              })}
            </p>
          )}
          {savedFeedback && (
            <p className="text-[var(--accent-ok)]">{t("settings.syncSaved")}</p>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void handleSave()}
            className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110"
          >
            {t("settings.syncSaveBtn")}
          </button>
          <button
            type="button"
            onClick={() => void handleSyncNow()}
            disabled={syncRunning || mode === "disabled" || httpUnpaired}
            title={httpUnpaired ? t("settings.syncPairRequiredHint") : undefined}
            className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--accent-focus)] px-3 py-1.5 text-xs font-semibold text-white transition hover:brightness-110 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${syncRunning ? "animate-spin" : ""}`} />
            {t("settings.syncNowBtn")}
          </button>
        </div>
      </div>
    </div>
  );
}

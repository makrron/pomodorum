import { useEffect, useState } from "react";
import { Download, ExternalLink, RefreshCw } from "lucide-react";

import { useI18n } from "../lib/i18n";
import { isWebServerRuntime, pomodorumApi } from "../lib/ipc";
import type { AppUpdateInfo, UpdaterProgressEvent } from "../lib/types";

function extractErrMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (
    typeof err === "object" &&
    err !== null &&
    "message" in err &&
    typeof (err as { message: unknown }).message === "string"
  ) {
    return (err as { message: string }).message;
  }
  return String(err);
}

export function UpdaterCard() {
  const { t } = useI18n();
  const [info, setInfo] = useState<AppUpdateInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<UpdaterProgressEvent | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void pomodorumApi.onUpdaterProgress?.((ev) => {
      setProgress(ev);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  const handleCheck = async () => {
    if (!pomodorumApi.checkForUpdates) return;
    setChecking(true);
    setError(null);
    try {
      const res = await pomodorumApi.checkForUpdates();
      setInfo(res);
    } catch (err) {
      setError(extractErrMessage(err));
    } finally {
      setChecking(false);
    }
  };

  const handleInstall = async () => {
    if (!pomodorumApi.installAvailableUpdate) return;
    setInstalling(true);
    setProgress(null);
    setError(null);
    try {
      await pomodorumApi.installAvailableUpdate();
    } catch (err) {
      setError(extractErrMessage(err));
      setInstalling(false);
    }
  };

  const pct =
    progress && progress.total_bytes && progress.total_bytes > 0
      ? Math.min(
          100,
          Math.round((progress.downloaded_bytes / progress.total_bytes) * 100),
        )
      : null;

  return (
    <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-sm font-medium text-[var(--text-primary)]">
            {t("settings.updatesTitle")}
          </div>
          {info && (
            <div className="text-xs text-[var(--text-secondary)]">
              {t("settings.updatesCurrent", { version: info.current_version })}
            </div>
          )}
        </div>
        <button
          type="button"
          onClick={() => void handleCheck()}
          disabled={checking || installing}
          className="inline-flex h-9 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110 disabled:opacity-50"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${checking ? "animate-spin" : ""}`} />
          {checking ? t("settings.updatesChecking") : t("settings.updatesCheck")}
        </button>
      </div>

      {error && (
        <div className="rounded-xl border border-[#DF4848]/40 bg-[#DF4848]/10 px-3 py-2 text-xs text-[#ff9f9f]">
          {error}
        </div>
      )}

      {info && !info.available && (
        <div className="text-xs text-[var(--text-secondary)]">
          {t("settings.updatesUpToDate")}
        </div>
      )}

      {info && info.available && (
        <div className="space-y-2.5 rounded-xl border border-[var(--accent-focus)]/35 bg-[var(--bg-canvas)]/50 p-3">
          <div className="text-xs font-semibold text-[var(--text-primary)]">
            {t("settings.updatesAvailable", {
              version: info.latest_version ?? "",
            })}
          </div>
          {info.release_notes && (
            <pre className="max-h-28 overflow-y-auto whitespace-pre-wrap rounded-lg bg-[var(--bg-elevated)]/60 p-2 font-sans text-[11px] text-[var(--text-secondary)]">
              {info.release_notes}
            </pre>
          )}
          {!info.can_install_in_app && info.unsupported_reason && (
            <p className="text-[11px] text-[var(--text-secondary)]">
              {info.unsupported_reason}
            </p>
          )}
          {installing && (
            <div className="space-y-1">
              <div className="text-[11px] text-[var(--text-secondary)]">
                {pct !== null
                  ? t("settings.updatesDownloading", { pct })
                  : t("settings.updatesInstalling")}
              </div>
              <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-elevated)]">
                <div
                  className="h-full rounded-full bg-[var(--accent-focus)] transition-all"
                  style={{ width: `${pct ?? 40}%` }}
                />
              </div>
            </div>
          )}
          <div className="flex flex-wrap items-center gap-2">
            {info.can_install_in_app && (
              <button
                type="button"
                onClick={() => void handleInstall()}
                disabled={installing}
                className="inline-flex h-8 items-center gap-1.5 rounded-xl bg-[var(--accent-focus)] px-3 text-xs font-medium text-white transition hover:brightness-110 disabled:opacity-50"
              >
                <Download className="h-3.5 w-3.5" />
                {installing
                  ? t("settings.updatesInstalling")
                  : t("settings.updatesInstall")}
              </button>
            )}
            <button
              type="button"
              onClick={() => void pomodorumApi.openExternalUrl?.(info.release_url)}
              className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110"
            >
              <ExternalLink className="h-3.5 w-3.5" />
              {t("settings.updatesOpenReleases")}
            </button>
            {isWebServerRuntime() && (
              <a
                href="/downloads"
                className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110"
              >
                <Download className="h-3.5 w-3.5" />
                /downloads
              </a>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

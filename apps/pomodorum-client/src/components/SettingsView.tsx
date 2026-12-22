import { useEffect, useState } from "react";
import {
  Bell,
  Bot,
  Calendar,
  Globe,
  Keyboard,
  Music,
  RefreshCw,
  Settings2,
  Trash2,
  Volume2,
  Webhook,
} from "lucide-react";

import { sessionAudio } from "../lib/audio";
import { useI18n } from "../lib/i18n";
import { isTauriRuntime } from "../lib/ipc";
import {
  CATEGORY_SWATCHES,
  type BackgroundSound,
  type CalendarProviderKind,
  type EventReminderFocusPolicy,
  type UiLanguage,
  type WebhookEventKind,
  type WebhookFormat,
} from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { BlockerSettingsPanel } from "./BlockerSettingsPanel";
import { SessionSelect } from "./SessionSelect";
import { SyncSettingsPanel } from "./SyncSettingsPanel";
import { UpdaterCard } from "./UpdaterCard";

type SettingsSection =
  | "general"
  | "notifications"
  | "sound"
  | "blocker"
  | "webhooks"
  | "calendars"
  | "shortcuts"
  | "mcp"
  | "sync";

export function SettingsView() {
  const preferences = usePomodorumStore((s) => s.preferences);
  const capabilities = usePomodorumStore((s) => s.capabilities);
  const calendarAccounts = usePomodorumStore((s) => s.calendarAccounts);
  const systemCalendars = usePomodorumStore((s) => s.systemCalendars);
  const loadingSystemCalendars = usePomodorumStore(
    (s) => s.loadingSystemCalendars,
  );
  const syncingCalendars = usePomodorumStore((s) => s.syncingCalendars);
  const lastCalendarSyncSummary = usePomodorumStore(
    (s) => s.lastCalendarSyncSummary,
  );
  const updatePreferences = usePomodorumStore((s) => s.updatePreferences);
  const saveCalendarAccount = usePomodorumStore((s) => s.saveCalendarAccount);
  const loadSystemCalendars = usePomodorumStore((s) => s.loadSystemCalendars);
  const connectSystemCalendar = usePomodorumStore(
    (s) => s.connectSystemCalendar,
  );
  const deleteCalendarAccount = usePomodorumStore(
    (s) => s.deleteCalendarAccount,
  );
  const syncCalendars = usePomodorumStore((s) => s.syncCalendars);
  const updateCalendarSubcalendars = usePomodorumStore(
    (s) => s.updateCalendarSubcalendars,
  );
  const sendTestNotification = usePomodorumStore(
    (s) => s.sendTestNotification,
  );
  const playSoundCue = usePomodorumStore((s) => s.playSoundCue);
  const previewBackgroundSound = usePomodorumStore(
    (s) => s.previewBackgroundSound,
  );
  const webhooks = usePomodorumStore((s) => s.webhooks);
  const testingWebhookId = usePomodorumStore((s) => s.testingWebhookId);
  const saveWebhook = usePomodorumStore((s) => s.saveWebhook);
  const deleteWebhook = usePomodorumStore((s) => s.deleteWebhook);
  const testWebhook = usePomodorumStore((s) => s.testWebhook);
  const backups = usePomodorumStore((s) => s.backups);
  const backupsLoading = usePomodorumStore((s) => s.backupsLoading);
  const lastRestoreReport = usePomodorumStore((s) => s.lastRestoreReport);
  const loadBackups = usePomodorumStore((s) => s.loadBackups);
  const createBackupNow = usePomodorumStore((s) => s.createBackupNow);
  const exportBackupToPath = usePomodorumStore((s) => s.exportBackupToPath);
  const restoreBackup = usePomodorumStore((s) => s.restoreBackup);
  const mcpStatus = usePomodorumStore((s) => s.mcpStatus);
  const loadMcpStatus = usePomodorumStore((s) => s.loadMcpStatus);
  const requestedSettingsSection = usePomodorumStore(
    (s) => s.requestedSettingsSection,
  );
  const requestSettingsSection = usePomodorumStore(
    (s) => s.requestSettingsSection,
  );
  const { t } = useI18n();

  const [section, setSection] = useState<SettingsSection>("general");
  const [previewPlaying, setPreviewPlaying] = useState(false);

  const [whName, setWhName] = useState("");
  const [whUrl, setWhUrl] = useState("");
  const [whFormat, setWhFormat] = useState<WebhookFormat>("generic_json");
  const [whSecret, setWhSecret] = useState("");
  const [whEvents, setWhEvents] = useState<WebhookEventKind[]>([
    "session_started",
    "session_completed",
  ]);

  const [calProvider, setCalProvider] =
    useState<CalendarProviderKind>("cal_dav");
  const [calName, setCalName] = useState("");
  const [calUrl, setCalUrl] = useState("");
  const [calUser, setCalUser] = useState("");
  const [calSecret, setCalSecret] = useState("");
  const [calColor, setCalColor] = useState<string>(CATEGORY_SWATCHES[3]);
  const [calWriteTarget, setCalWriteTarget] = useState(true);
  const [calPreset, setCalPreset] = useState<string>("");
  const [exportPath, setExportPath] = useState("");
  const [exportFeedback, setExportFeedback] = useState<string | null>(null);
  const [backupCreatedFeedback, setBackupCreatedFeedback] = useState<
    string | null
  >(null);
  const [externalRestorePath, setExternalRestorePath] = useState("");
  const [confirmExternalRestore, setConfirmExternalRestore] = useState(false);
  const [confirmRestorePath, setConfirmRestorePath] = useState<string | null>(
    null,
  );
  const [mcpCopied, setMcpCopied] = useState(false);

  useEffect(() => {
    if (
      requestedSettingsSection &&
      [
        "general",
        "notifications",
        "sound",
        "blocker",
        "webhooks",
        "calendars",
        "shortcuts",
        "mcp",
        "sync",
      ].includes(requestedSettingsSection)
    ) {
      setSection(requestedSettingsSection as SettingsSection);
      requestSettingsSection(null);
    }
  }, [requestSettingsSection, requestedSettingsSection]);

  useEffect(() => {
    setConfirmRestorePath(null);
    setConfirmExternalRestore(false);
    if (section === "sync") {
      void loadBackups();
    }
    if (section === "mcp") {
      void loadMcpStatus();
    }
  }, [loadBackups, loadMcpStatus, section]);

  useEffect(() => {
    return () => {
      sessionAudio.stopPreview();
      if (isTauriRuntime()) {
        void previewBackgroundSound("none");
      }
    };
  }, [previewBackgroundSound]);

  useEffect(() => {
    if (section !== "sound" && previewPlaying) {
      sessionAudio.stopPreview();
      if (isTauriRuntime()) {
        void previewBackgroundSound("none");
      }
      setPreviewPlaying(false);
    }
  }, [previewBackgroundSound, previewPlaying, section]);

  if (!preferences) return null;

  const forceNativeAudio =
    isTauriRuntime() && Boolean(capabilities?.prefer_native_audio);
  const useNativeAudio =
    isTauriRuntime() &&
    Boolean(preferences.native_audio_enabled || capabilities?.prefer_native_audio);

  const savePatch = (patch: Partial<typeof preferences>) => {
    void updatePreferences({ ...preferences, ...patch });
  };

  const navItems: {
    id: SettingsSection;
    label: string;
    icon: typeof Settings2;
  }[] = [
    { id: "general", label: t("settings.general"), icon: Settings2 },
    { id: "notifications", label: t("settings.notifications"), icon: Bell },
    { id: "sound", label: t("settings.sound"), icon: Music },
    { id: "blocker", label: t("settings.blocker"), icon: Globe },
    { id: "webhooks", label: t("settings.webhooks"), icon: Webhook },
    { id: "calendars", label: t("settings.calendars"), icon: Calendar },
    { id: "shortcuts", label: t("settings.shortcuts"), icon: Keyboard },
    { id: "mcp", label: t("settings.mcpTab"), icon: Bot },
    { id: "sync", label: t("settings.sync"), icon: RefreshCw },
  ];

  const volume = preferences.sound_volume ?? 70;

  return (
    <div className="grid h-full w-full grid-cols-1 bg-[var(--bg-canvas)] md:grid-cols-[240px_1fr]">
      {/* Menú lateral */}
      <aside className="border-b border-[var(--border-subtle)] bg-[var(--bg-pane-right)] p-3 md:border-r md:border-b-0">
        <div className="space-y-1">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = section === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setSection(item.id)}
                className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-xs font-medium transition ${
                  active
                    ? "bg-[var(--accent-focus)] text-white"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                }`}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>
      </aside>

      {/* Contenido de ajustes */}
      <div className="overflow-y-auto p-6">
        <div className="mx-auto max-w-xl space-y-4">
          {section === "general" && (
            <>
              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <span className="text-sm font-medium">
                  {t("settings.language")}
                </span>
                <SessionSelect<UiLanguage>
                  ariaLabel={t("settings.language")}
                  value={preferences.language ?? "es"}
                  onChange={(lang) => savePatch({ language: lang })}
                  align="right"
                  buttonClassName="h-9 min-w-[136px] bg-[var(--bg-elevated)] px-3 text-xs"
                  menuClassName="w-40"
                  options={[
                    { value: "es", label: t("settings.languageEs") },
                    { value: "en", label: t("settings.languageEn") },
                  ]}
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <span className="text-sm font-medium">
                  {t("settings.dailyTarget")}
                </span>
                <input
                  type="number"
                  min={1}
                  max={16}
                  value={preferences.daily_goal_sessions}
                  onChange={(e) =>
                    savePatch({
                      daily_goal_sessions: Math.max(
                        1,
                        Number(e.target.value) || 8,
                      ),
                    })
                  }
                  className="tabular-nums h-9 w-24 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-sm"
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div>
                  <div className="text-sm font-medium">
                    {t("settings.snapInterval")}
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {t("settings.snapDesc", {
                      mins: preferences.snap_interval_mins,
                    })}
                  </div>
                </div>
                <SessionSelect
                  ariaLabel={t("settings.snapInterval")}
                  value={String(preferences.snap_interval_mins)}
                  onChange={(val) =>
                    savePatch({ snap_interval_mins: Number(val) })
                  }
                  align="right"
                  buttonClassName="tabular-nums h-9 min-w-[104px] bg-[var(--bg-elevated)] px-3 text-xs"
                  menuClassName="w-32"
                  options={[
                    { value: "1", label: "1 min" },
                    { value: "5", label: "5 min" },
                  ]}
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div>
                  <div className="text-sm font-medium">
                    {t("settings.breathing")}
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {t("settings.breathingDesc", {
                      secs: preferences.breathing_duration_secs,
                    })}
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={preferences.breathing_enabled}
                  onChange={(e) =>
                    savePatch({ breathing_enabled: e.target.checked })
                  }
                  className="h-4 w-4 accent-[var(--accent-focus)]"
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div>
                  <div className="text-sm font-medium">
                    {t("settings.overflow")}
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {t("settings.overflowDesc")}
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={preferences.overflow_enabled}
                  onChange={(e) =>
                    savePatch({ overflow_enabled: e.target.checked })
                  }
                  className="h-4 w-4 accent-[var(--accent-focus)]"
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <span className="text-sm font-medium">
                  {t("settings.askReflection")}
                </span>
                <input
                  type="checkbox"
                  checked={preferences.ask_for_reflection}
                  onChange={(e) =>
                    savePatch({ ask_for_reflection: e.target.checked })
                  }
                  className="h-4 w-4 accent-[var(--accent-focus)]"
                />
              </div>

              <UpdaterCard />
            </>
          )}

          {section === "notifications" && (
            <>
              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div>
                  <div className="text-sm font-medium">
                    {t("settings.endingSoon")}
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {t("settings.endingSoonDesc", {
                      mins: preferences.ending_soon_mins,
                    })}
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={preferences.ending_soon_enabled}
                  onChange={(e) =>
                    savePatch({ ending_soon_enabled: e.target.checked })
                  }
                  className="h-4 w-4 accent-[var(--accent-focus)]"
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div>
                  <div className="text-sm font-medium">
                    {t("settings.presenceChime")}
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {t("settings.presenceDesc", {
                      mins: preferences.presence_interval_mins,
                    })}
                  </div>
                </div>
                <input
                  type="number"
                  min={0}
                  max={60}
                  value={preferences.presence_interval_mins}
                  onChange={(e) =>
                    savePatch({
                      presence_interval_mins: Number(e.target.value) || 0,
                    })
                  }
                  className="tabular-nums h-9 w-20 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-sm"
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div>
                  <div className="text-sm font-medium">
                    {t("settings.nativeNotify")}
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {t("settings.nativeNotifyDesc")}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => void sendTestNotification()}
                  className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:brightness-110"
                >
                  {t("settings.testNotify")}
                </button>
              </div>

              <div className="space-y-4 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div className="text-sm font-semibold text-[var(--text-primary)]">
                  {t("settings.agendaSection")}
                </div>

                <div className="flex items-center justify-between gap-3">
                  <div>
                    <div className="text-sm font-medium">
                      {t("settings.workdayMins")}
                    </div>
                    <div className="text-xs text-[var(--text-secondary)]">
                      {t("settings.workdayDesc", {
                        hours: (
                          (preferences.workday_duration_mins ?? 480) / 60
                        ).toFixed(1),
                      })}
                    </div>
                  </div>
                  <input
                    type="number"
                    min={60}
                    max={960}
                    step={30}
                    value={preferences.workday_duration_mins ?? 480}
                    onChange={(e) =>
                      savePatch({
                        workday_duration_mins: Math.max(
                          60,
                          Math.min(960, Number(e.target.value) || 480),
                        ),
                      })
                    }
                    className="tabular-nums h-9 w-24 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-sm"
                  />
                </div>

                <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-3">
                  <div>
                    <div className="text-sm font-medium">
                      {t("settings.eventReminders")}
                    </div>
                    <div className="text-xs text-[var(--text-secondary)]">
                      {t("settings.eventRemindersDesc")}
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={preferences.event_reminders_enabled ?? true}
                    onChange={(e) =>
                      savePatch({ event_reminders_enabled: e.target.checked })
                    }
                    className="h-4 w-4 accent-[var(--accent-focus)]"
                  />
                </div>

                <div className="flex items-center justify-between gap-3">
                  <span className="text-sm font-medium">
                    {t("settings.eventReminderOffsets")}
                  </span>
                  <SessionSelect
                    ariaLabel={t("settings.eventReminderOffsets")}
                    value={(
                      preferences.default_event_reminder_mins ?? [15, 5]
                    ).join(",")}
                    onChange={(val) =>
                      savePatch({
                        default_event_reminder_mins: val
                          .split(",")
                          .map((n) => Number(n.trim()))
                          .filter((n) => Number.isFinite(n) && n >= 0),
                      })
                    }
                    align="right"
                    buttonClassName="tabular-nums h-9 min-w-[140px] bg-[var(--bg-elevated)] px-3 text-xs"
                    options={[
                      { value: "15,5", label: "15 min & 5 min" },
                      { value: "10", label: "10 min" },
                      { value: "30,10", label: "30 min & 10 min" },
                      { value: "5", label: "5 min" },
                    ]}
                  />
                </div>

                <div className="flex items-center justify-between gap-3">
                  <span className="text-sm font-medium">
                    {t("settings.remindersDuringFocus")}
                  </span>
                  <SessionSelect<EventReminderFocusPolicy>
                    ariaLabel={t("settings.remindersDuringFocus")}
                    value={
                      preferences.event_reminders_during_focus ?? "banner_only"
                    }
                    onChange={(val) =>
                      savePatch({ event_reminders_during_focus: val })
                    }
                    align="right"
                    buttonClassName="h-9 min-w-[190px] bg-[var(--bg-elevated)] px-3 text-xs"
                    options={[
                      { value: "banner_only", label: t("settings.policyBanner") },
                      { value: "os_notification", label: t("settings.policyOs") },
                      { value: "muted", label: t("settings.policyMuted") },
                    ]}
                  />
                </div>

                <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-3">
                  <div>
                    <div className="text-sm font-medium">
                      {t("settings.idleTitle")}
                    </div>
                    <div className="text-xs text-[var(--text-secondary)]">
                      {t("settings.idleDesc")}
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    aria-label={t("settings.idleTitle")}
                    checked={preferences.idle_detection_enabled ?? true}
                    onChange={(e) =>
                      savePatch({ idle_detection_enabled: e.target.checked })
                    }
                    className="h-4 w-4 accent-[var(--accent-focus)]"
                  />
                </div>

                <div className="flex items-center justify-between gap-3">
                  <span className="text-sm font-medium">
                    {t("settings.idleThreshold")}
                  </span>
                  <SessionSelect<string>
                    ariaLabel={t("settings.idleThreshold")}
                    value={String(preferences.idle_threshold_mins ?? 5)}
                    onChange={(val) =>
                      savePatch({ idle_threshold_mins: Number(val) || 5 })
                    }
                    align="right"
                    buttonClassName="tabular-nums h-9 min-w-[110px] bg-[var(--bg-elevated)] px-3 text-xs"
                    options={[
                      { value: "2", label: "2 min" },
                      { value: "3", label: "3 min" },
                      { value: "5", label: "5 min" },
                      { value: "10", label: "10 min" },
                      { value: "15", label: "15 min" },
                      { value: "20", label: "20 min" },
                    ]}
                  />
                </div>

                {capabilities && capabilities.idle_detection === false && (
                  <p className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 px-3 py-2 text-[11px] text-[var(--text-secondary)]">
                    {t("settings.idleUnsupported")}
                  </p>
                )}
              </div>
            </>
          )}

          {section === "sound" && (
            <div className="space-y-5 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
              <div className="flex items-center justify-between">
                <span className="text-sm font-medium">
                  {t("settings.soundEffects")}
                </span>
                <div className="flex items-center gap-3">
                  <button
                    type="button"
                    onClick={() => {
                      if (useNativeAudio) {
                        void playSoundCue("session_complete");
                      } else {
                        sessionAudio.playCue("complete", true);
                      }
                    }}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] hover:brightness-110"
                  >
                    {t("settings.testBell")}
                  </button>
                  <input
                    type="checkbox"
                    checked={preferences.sound_enabled}
                    onChange={(e) =>
                      savePatch({ sound_enabled: e.target.checked })
                    }
                    className="h-4 w-4 accent-[var(--accent-focus)]"
                  />
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-4">
                <div>
                  <div className="text-sm font-medium">
                    {t("settings.nativeAudio")}
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {t("settings.nativeAudioDesc")}
                  </div>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("settings.nativeAudio")}
                  checked={Boolean(
                    preferences.native_audio_enabled || forceNativeAudio,
                  )}
                  disabled={forceNativeAudio}
                  onChange={(e) =>
                    savePatch({ native_audio_enabled: e.target.checked })
                  }
                  className="h-4 w-4 accent-[var(--accent-focus)] disabled:opacity-70"
                />
              </div>

              <div>
                <div className="flex items-center justify-between text-xs font-medium text-[var(--text-secondary)]">
                  <span className="inline-flex items-center gap-1.5">
                    <Volume2 className="h-3.5 w-3.5" />
                    {t("settings.volume")}
                  </span>
                  <span className="tabular-nums text-[var(--text-primary)]">
                    {volume}%
                  </span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={volume}
                  aria-label={t("settings.volume")}
                  onChange={(e) => {
                    const nextVol = Number(e.target.value);
                    sessionAudio.setVolume(nextVol);
                    const nextPrefs = { ...preferences, sound_volume: nextVol };
                    void updatePreferences(nextPrefs).then(() => {
                      if (useNativeAudio && previewPlaying) {
                        void previewBackgroundSound(nextPrefs.background_sound);
                      }
                    });
                  }}
                  className="mt-2 w-full accent-[var(--accent-focus)]"
                />
              </div>

              <div>
                <div className="flex items-center justify-between">
                  <label className="block text-xs font-medium text-[var(--text-secondary)]">
                    {t("settings.bgSound")}
                  </label>
                  {preferences.background_sound !== "none" && (
                    <button
                      type="button"
                      onClick={() => {
                        if (previewPlaying) {
                          if (useNativeAudio) {
                            void previewBackgroundSound("none");
                          } else {
                            sessionAudio.stopPreview();
                          }
                          setPreviewPlaying(false);
                        } else {
                          if (useNativeAudio) {
                            void previewBackgroundSound(
                              preferences.background_sound,
                            );
                          } else {
                            sessionAudio.previewBackground(
                              preferences.background_sound,
                            );
                          }
                          setPreviewPlaying(true);
                        }
                      }}
                      className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] hover:brightness-110"
                    >
                      {previewPlaying
                        ? t("settings.stopPreview")
                        : t("settings.previewBg")}
                    </button>
                  )}
                </div>
                <div className="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {(
                    [
                      { id: "none", label: t("settings.soundNone") },
                      { id: "ticking", label: t("settings.soundTicking") },
                      { id: "brown_noise", label: t("settings.soundBrown") },
                      { id: "rain", label: t("settings.soundRain") },
                    ] as { id: BackgroundSound; label: string }[]
                  ).map((item) => (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => {
                        if (item.id === "none") {
                          sessionAudio.stopPreview();
                          sessionAudio.stopBackground();
                          if (useNativeAudio) {
                            void previewBackgroundSound("none");
                          }
                          setPreviewPlaying(false);
                        } else if (previewPlaying) {
                          if (useNativeAudio) {
                            void previewBackgroundSound(item.id);
                          } else {
                            sessionAudio.previewBackground(item.id);
                          }
                        }
                        savePatch({ background_sound: item.id });
                      }}
                      className={`min-h-[40px] rounded-xl border text-xs font-medium ${
                        preferences.background_sound === item.id
                          ? "border-[var(--accent-focus)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                          : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                      }`}
                    >
                      {item.label}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}

          {section === "blocker" && (
            <BlockerSettingsPanel savePatch={savePatch} />
          )}

          {section === "webhooks" && (
            <div className="space-y-4">
              <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                  {t("settings.webhooksTitle")}
                </h3>
                <p className="mt-1 text-xs text-[var(--text-secondary)]">
                  {t("settings.webhooksDesc")}
                </p>

                <div className="mt-3 flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      setWhFormat("home_assistant");
                      if (!whName) setWhName("Home Assistant");
                      if (!whUrl) {
                        setWhUrl("http://homeassistant.local:8123/api/webhook/pomodorum");
                      }
                    }}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:brightness-110"
                  >
                    {t("settings.webhookPresetHa")}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setWhFormat("slack");
                      if (!whName) setWhName("Slack");
                    }}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:brightness-110"
                  >
                    {t("settings.webhookPresetSlack")}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setWhFormat("discord");
                      if (!whName) setWhName("Discord");
                    }}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:brightness-110"
                  >
                    {t("settings.webhookPresetDiscord")}
                  </button>
                </div>

                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!whName.trim() || !whUrl.trim()) return;
                    void saveWebhook({
                      id: null,
                      name: whName.trim(),
                      url: whUrl.trim(),
                      format: whFormat,
                      events: whEvents,
                      enabled: true,
                      secret: whSecret.trim() ? whSecret.trim() : null,
                    });
                    setWhName("");
                    setWhUrl("");
                    setWhSecret("");
                  }}
                  className="mt-4 space-y-3"
                >
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <div>
                      <label className="block text-xs font-medium text-[var(--text-secondary)]">
                        {t("settings.webhookName")}
                      </label>
                      <input
                        type="text"
                        value={whName}
                        onChange={(e) => setWhName(e.target.value)}
                        placeholder={t("settings.webhookNamePlaceholder")}
                        className="mt-1 h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs"
                      />
                    </div>
                    <div>
                      <label className="block text-xs font-medium text-[var(--text-secondary)]">
                        {t("settings.webhookFormat")}
                      </label>
                      <div className="mt-1">
                        <SessionSelect<WebhookFormat>
                          ariaLabel={t("settings.webhookFormat")}
                          value={whFormat}
                          onChange={setWhFormat}
                          align="left"
                          buttonClassName="h-9 w-full px-3 text-xs"
                          menuClassName="w-48"
                          options={[
                            { value: "generic_json", label: "Generic JSON" },
                            { value: "home_assistant", label: "Home Assistant" },
                            { value: "slack", label: "Slack" },
                            { value: "discord", label: "Discord" },
                          ]}
                        />
                      </div>
                    </div>
                  </div>

                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <div>
                      <label className="block text-xs font-medium text-[var(--text-secondary)]">
                        {t("settings.webhookUrl")}
                      </label>
                      <input
                        type="url"
                        value={whUrl}
                        onChange={(e) => setWhUrl(e.target.value)}
                        placeholder={t("settings.webhookUrlPlaceholder")}
                        className="mt-1 h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs"
                      />
                    </div>
                    <div>
                      <label className="block text-xs font-medium text-[var(--text-secondary)]">
                        {t("settings.webhookSecret")}
                      </label>
                      <input
                        type="password"
                        value={whSecret}
                        onChange={(e) => setWhSecret(e.target.value)}
                        placeholder="Bearer token"
                        className="mt-1 h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs"
                      />
                    </div>
                  </div>

                  <div>
                    <div className="text-xs font-medium text-[var(--text-secondary)]">
                      {t("settings.webhookEvents")}
                    </div>
                    <div className="mt-2 flex flex-wrap gap-3 text-xs">
                      {(
                        [
                          ["session_started", t("settings.webhookEventStarted")],
                          ["session_completed", t("settings.webhookEventCompleted")],
                          ["session_abandoned", t("settings.webhookEventAbandoned")],
                          ["break_started", t("settings.webhookEventBreakStarted")],
                          ["break_completed", t("settings.webhookEventBreakCompleted")],
                        ] as [WebhookEventKind, string][]
                      ).map(([ev, label]) => {
                        const checked = whEvents.includes(ev);
                        return (
                          <label
                            key={ev}
                            className="inline-flex items-center gap-1.5 text-[var(--text-primary)]"
                          >
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() =>
                                setWhEvents((prev) =>
                                  prev.includes(ev)
                                    ? prev.filter((item) => item !== ev)
                                    : [...prev, ev],
                                )
                              }
                              className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                            />
                            {label}
                          </label>
                        );
                      })}
                    </div>
                  </div>

                  <button
                    type="submit"
                    className="h-9 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white"
                  >
                    {t("settings.webhookSave")}
                  </button>
                </form>
              </div>

              {webhooks.length === 0 ? (
                <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs text-[var(--text-secondary)]">
                  {t("settings.webhookEmpty")}
                </div>
              ) : (
                <ul className="divide-y divide-[var(--border-subtle)] rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4">
                  {webhooks.map((wh) => (
                    <li
                      key={wh.id}
                      className="flex flex-wrap items-center justify-between gap-3 py-3 text-xs"
                    >
                      <div className="flex items-center gap-2.5">
                        <input
                          type="checkbox"
                          aria-label={`${wh.name} enabled`}
                          checked={wh.enabled}
                          onChange={() =>
                            void saveWebhook({
                              id: wh.id,
                              name: wh.name,
                              url: wh.url,
                              format: wh.format,
                              events: wh.events,
                              enabled: !wh.enabled,
                              secret: null,
                            })
                          }
                          className="h-4 w-4 accent-[var(--accent-focus)]"
                        />
                        <div>
                          <div className="flex items-center gap-2">
                            <span className="font-semibold text-[var(--text-primary)]">
                              {wh.name}
                            </span>
                            <span className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] uppercase text-[var(--text-secondary)]">
                              {wh.format}
                            </span>
                          </div>
                          <div className="text-[11px] text-[var(--text-secondary)]">
                            {wh.url}
                          </div>
                          {wh.last_status_code != null && !wh.last_error && (
                            <div className="text-[11px] text-emerald-500">
                              {t("settings.webhookLastOk", { status: wh.last_status_code })}
                            </div>
                          )}
                          {wh.last_error && (
                            <div className="text-[11px] text-[var(--accent-focus)]">
                              {t("settings.webhookLastErr", { error: wh.last_error })}
                            </div>
                          )}
                        </div>
                      </div>

                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          disabled={testingWebhookId === wh.id}
                          onClick={() => void testWebhook(wh.id)}
                          className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:brightness-110 disabled:opacity-50"
                        >
                          {testingWebhookId === wh.id
                            ? t("settings.webhookTesting")
                            : t("settings.webhookTest")}
                        </button>
                        <button
                          type="button"
                          onClick={() => void deleteWebhook(wh.id)}
                          aria-label={`${t("editSession.delete")} ${wh.name}`}
                          className="text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          {section === "calendars" && (
            <div className="space-y-4">
              <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <div className="text-sm font-medium">
                      {t("settings.calAutoExport")}
                    </div>
                    <div className="text-xs text-[var(--text-secondary)]">
                      {t("settings.calAutoExportDesc")}
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    aria-label={t("settings.calAutoExport")}
                    checked={Boolean(preferences.calendar_auto_export_focus)}
                    onChange={(e) =>
                      savePatch({
                        calendar_auto_export_focus: e.target.checked,
                      })
                    }
                    className="h-4 w-4 accent-[var(--accent-focus)]"
                  />
                </div>

                <div className="flex items-center justify-between">
                  <span className="text-xs text-[var(--text-secondary)]">
                    {t("settings.calIncludeNotes")}
                  </span>
                  <input
                    type="checkbox"
                    checked={preferences.calendar_export_include_notes ?? true}
                    onChange={(e) =>
                      savePatch({
                        calendar_export_include_notes: e.target.checked,
                      })
                    }
                    className="h-4 w-4 accent-[var(--accent-focus)]"
                  />
                </div>

                <div className="flex items-center justify-between">
                  <span className="text-xs text-[var(--text-secondary)]">
                    {t("settings.calIncludeBreaks")}
                  </span>
                  <input
                    type="checkbox"
                    checked={Boolean(preferences.calendar_export_include_breaks)}
                    onChange={(e) =>
                      savePatch({
                        calendar_export_include_breaks: e.target.checked,
                      })
                    }
                    className="h-4 w-4 accent-[var(--accent-focus)]"
                  />
                </div>

                <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-3">
                  <button
                    type="button"
                    disabled={syncingCalendars}
                    onClick={() => void syncCalendars()}
                    className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-[var(--bg-elevated)] px-3.5 text-xs font-medium text-[var(--text-primary)] hover:brightness-110 disabled:opacity-60"
                  >
                    <RefreshCw
                      className={`h-3.5 w-3.5 ${
                        syncingCalendars ? "animate-spin" : ""
                      }`}
                    />
                    {syncingCalendars
                      ? t("settings.calSyncing")
                      : t("settings.calSyncNow")}
                  </button>
                  {lastCalendarSyncSummary && (
                    <span className="tabular-nums text-[11px] text-[var(--text-secondary)]">
                      {lastCalendarSyncSummary.imported_events} ev ·{" "}
                      {lastCalendarSyncSummary.exported_sessions} exp
                    </span>
                  )}
                </div>
              </div>

              {/* Calendario del sistema (Nivel 2) */}
              <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="text-sm font-medium">
                      {t("settings.calSystemTitle")}
                    </div>
                    <div className="text-xs text-[var(--text-secondary)]">
                      {t("settings.calSystemDesc")}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={loadingSystemCalendars}
                    onClick={() => void loadSystemCalendars()}
                    className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:brightness-110 disabled:opacity-60"
                  >
                    {loadingSystemCalendars
                      ? t("settings.calSystemDetecting")
                      : t("settings.calSystemDetect")}
                  </button>
                </div>

                {systemCalendars.length > 0 && (
                  <ul className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/40 px-3">
                    {systemCalendars.map((cal) => {
                      const alreadyConnected = calendarAccounts.some(
                        (acc) => acc.endpoint_url === cal.id,
                      );
                      return (
                        <li
                          key={cal.id}
                          className="flex items-center justify-between gap-3 py-2.5 text-xs"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <span
                                className="h-2.5 w-2.5 shrink-0 rounded-full"
                                style={{ backgroundColor: cal.color_hex }}
                              />
                              <span className="truncate font-medium text-[var(--text-primary)]">
                                {cal.name}
                              </span>
                              <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                                {cal.writable
                                  ? t("settings.calSystemReadWrite")
                                  : t("settings.calSystemReadOnly")}
                              </span>
                            </div>
                            <div className="truncate text-[11px] text-[var(--text-secondary)]">
                              {cal.source_hint}
                            </div>
                          </div>
                          <button
                            type="button"
                            disabled={alreadyConnected}
                            onClick={() =>
                              void connectSystemCalendar(cal, cal.writable)
                            }
                            className="shrink-0 rounded-lg bg-[var(--accent-focus)] px-3 py-1.5 text-[11px] font-semibold text-white disabled:bg-[var(--bg-elevated)] disabled:text-[var(--text-secondary)]"
                          >
                            {alreadyConnected
                              ? t("settings.calSystemConnected")
                              : t("settings.calSystemConnect")}
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>

              {/* Formulario añadir calendario */}
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!calName.trim() || !calUrl.trim()) return;
                  void saveCalendarAccount({
                    id: null,
                    provider: calProvider,
                    display_name: calName.trim(),
                    endpoint_url: calUrl.trim(),
                    calendar_href: null,
                    username: calProvider === "cal_dav" ? calUser.trim() || null : null,
                    secret: calProvider === "cal_dav" ? calSecret || null : null,
                    color_hex: calColor,
                    read_enabled: true,
                    write_target: calProvider === "cal_dav" ? calWriteTarget : false,
                  });
                  setCalName("");
                  setCalUrl("");
                  setCalUser("");
                  setCalSecret("");
                  setCalPreset("");
                }}
                className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4"
              >
                <div className="text-sm font-medium">
                  {t("settings.calAddTitle")}
                </div>

                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  <SessionSelect<CalendarProviderKind>
                    ariaLabel={t("settings.calAddTitle")}
                    value={calProvider}
                    onChange={setCalProvider}
                    align="left"
                    className="w-full"
                    buttonClassName="h-9 w-full bg-[var(--bg-elevated)] px-3 text-xs"
                    options={[
                      { value: "cal_dav", label: t("settings.calTypeCaldav") },
                      { value: "ics_feed", label: t("settings.calTypeIcs") },
                    ]}
                  />

                  {calProvider === "cal_dav" && (
                    <SessionSelect
                      ariaLabel={t("settings.calPreset")}
                      value={calPreset}
                      onChange={(preset) => {
                        setCalPreset(preset);
                        if (preset === "icloud") {
                          setCalName((n) => n || "Apple iCloud");
                          setCalUrl("https://caldav.icloud.com/");
                        } else if (preset === "nextcloud") {
                          setCalName((n) => n || "Nextcloud");
                          setCalUrl("https://tu-servidor/remote.php/dav");
                        } else if (preset === "radicale") {
                          setCalName((n) => n || "Radicale");
                          setCalUrl("http://my-server.local:5232/");
                        }
                      }}
                      align="left"
                      className="w-full"
                      buttonClassName="h-9 w-full bg-[var(--bg-elevated)] px-3 text-xs"
                      options={[
                        { value: "", label: t("settings.calPresetCustom") },
                        { value: "icloud", label: "Apple iCloud" },
                        { value: "nextcloud", label: "Nextcloud / OwnCloud" },
                        { value: "radicale", label: "Radicale (Self-Hosted)" },
                      ]}
                    />
                  )}
                </div>

                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  <input
                    type="text"
                    required
                    value={calName}
                    onChange={(e) => setCalName(e.target.value)}
                    placeholder={t("settings.calName")}
                    className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs"
                  />
                  <input
                    type="text"
                    required
                    value={calUrl}
                    onChange={(e) => setCalUrl(e.target.value)}
                    placeholder={t("settings.calUrl")}
                    className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs"
                  />
                </div>

                {calProvider === "cal_dav" && (
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    <input
                      type="text"
                      value={calUser}
                      onChange={(e) => setCalUser(e.target.value)}
                      placeholder={t("settings.calUser")}
                      className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs"
                    />
                    <input
                      type="password"
                      value={calSecret}
                      onChange={(e) => setCalSecret(e.target.value)}
                      placeholder={t("settings.calPass")}
                      className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs"
                    />
                  </div>
                )}

                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex gap-1.5">
                    {CATEGORY_SWATCHES.map((swatch) => (
                      <button
                        key={swatch}
                        type="button"
                        onClick={() => setCalColor(swatch)}
                        className={`h-5 w-5 rounded-full ${
                          calColor === swatch
                            ? "ring-2 ring-white ring-offset-2 ring-offset-[var(--bg-surface)]"
                            : ""
                        }`}
                        style={{ backgroundColor: swatch }}
                      />
                    ))}
                  </div>

                  {calProvider === "cal_dav" && (
                    <label className="inline-flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                      <input
                        type="checkbox"
                        checked={calWriteTarget}
                        onChange={(e) => setCalWriteTarget(e.target.checked)}
                        className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                      />
                      {t("settings.calWriteTarget")}
                    </label>
                  )}

                  <button
                    type="submit"
                    className="h-9 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white"
                  >
                    {t("settings.calAddBtn")}
                  </button>
                </div>
              </form>

              {/* Cuentas conectadas */}
              <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-2">
                {calendarAccounts.length === 0 ? (
                  <p className="py-4 text-center text-xs text-[var(--text-secondary)]">
                    {t("settings.calEmpty")}
                  </p>
                ) : (
                  <ul className="divide-y divide-[var(--border-subtle)]">
                    {calendarAccounts.map((acc) => {
                      const subs = acc.subcalendars ?? [];
                      return (
                        <li key={acc.id} className="space-y-2 py-3 text-xs">
                          <div className="flex items-center justify-between gap-3">
                            <div className="min-w-0">
                              <div className="flex items-center gap-2">
                                <span
                                  className="h-2.5 w-2.5 shrink-0 rounded-full"
                                  style={{ backgroundColor: acc.color_hex }}
                                />
                                <span className="truncate font-semibold text-[var(--text-primary)]">
                                  {acc.display_name}
                                </span>
                                {acc.write_target && (
                                  <span className="rounded-full bg-[var(--accent-focus)]/15 px-2 py-0.5 text-[10px] font-medium text-[var(--accent-focus)]">
                                    {t("settings.calTargetBadge")}
                                  </span>
                                )}
                              </div>
                              <div className="truncate text-[11px] text-[var(--text-secondary)]">
                                {acc.endpoint_url}
                              </div>
                              {acc.last_error && (
                                <div className="mt-0.5 text-[11px] text-[var(--accent-focus)]">
                                  {acc.last_error}
                                </div>
                              )}
                            </div>
                            <button
                              type="button"
                              onClick={() => void deleteCalendarAccount(acc.id)}
                              aria-label={`${t("editSession.delete")} ${acc.display_name}`}
                              className="shrink-0 text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                            </button>
                          </div>

                          {subs.length > 0 && (
                            <div className="space-y-2 rounded-xl border border-[var(--border-subtle)]/70 bg-[var(--bg-canvas)]/40 p-2.5">
                              <div className="text-[10px] font-medium text-[var(--text-secondary)]">
                                {t("settings.calSubcalendars")}
                              </div>
                              <div className="flex flex-wrap gap-1.5">
                                {subs.map((sub) => (
                                  <button
                                    key={sub.href}
                                    type="button"
                                    aria-pressed={sub.enabled}
                                    onClick={() => {
                                      const nextSubs = subs.map((s) =>
                                        s.href === sub.href
                                          ? { ...s, enabled: !s.enabled }
                                          : s,
                                      );
                                      void updateCalendarSubcalendars(
                                        acc.id,
                                        nextSubs,
                                        null,
                                      );
                                    }}
                                    className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] transition ${
                                      sub.enabled
                                        ? "border-[var(--border-subtle)] bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]"
                                        : "border-[var(--border-subtle)]/50 text-[var(--text-secondary)] opacity-60 line-through"
                                    }`}
                                  >
                                    <span
                                      className="h-2 w-2 shrink-0 rounded-full"
                                      style={{ backgroundColor: sub.color_hex }}
                                    />
                                    <span className="truncate max-w-[160px]">
                                      {sub.display_name}
                                    </span>
                                  </button>
                                ))}
                              </div>

                              {acc.write_target && subs.length > 1 && (
                                <div className="flex items-center justify-between gap-2 pt-1">
                                  <span className="text-[11px] text-[var(--text-secondary)]">
                                    {t("settings.calExportDest")}
                                  </span>
                                  <SessionSelect
                                    ariaLabel={t("settings.calExportDest")}
                                    value={acc.calendar_href ?? subs[0].href}
                                    onChange={(nextHref) =>
                                      void updateCalendarSubcalendars(
                                        acc.id,
                                        subs,
                                        nextHref,
                                      )
                                    }
                                    align="right"
                                    buttonClassName="h-8 min-w-[160px] bg-[var(--bg-elevated)] px-2.5 text-[11px]"
                                    menuClassName="w-52"
                                    options={subs.map((sub) => ({
                                      value: sub.href,
                                      label: sub.display_name,
                                      dotColor: sub.color_hex,
                                    }))}
                                  />
                                </div>
                              )}
                            </div>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>

              <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 p-3 text-[11px] text-[var(--text-secondary)]">
                {t("settings.calUpcomingLevels")}
                {capabilities &&
                  ` (system_calendar_read: ${String(capabilities.system_calendar_read)})`}
              </div>
            </div>
          )}

          {section === "shortcuts" && (
            <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 text-xs">
              <div className="flex justify-between">
                <span>{t("settings.shortcutToggle")}</span>
                <kbd className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono">
                  Space
                </kbd>
              </div>
              <div className="flex justify-between">
                <span>{t("settings.shortcutSkip")}</span>
                <kbd className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono">
                  Esc
                </kbd>
              </div>
              <div className="flex justify-between">
                <span>{t("settings.shortcutCommandPalette")}</span>
                <kbd className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono">
                  Ctrl/Cmd + K
                </kbd>
              </div>
              <div className="flex justify-between">
                <span>{t("settings.shortcutQuickCapture")}</span>
                <kbd className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono">
                  Ctrl/Cmd + J
                </kbd>
              </div>
              <div className="flex justify-between">
                <span>{t("settings.shortcutGlobalToggle")}</span>
                <kbd className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono">
                  Ctrl/Cmd + Shift + Space
                </kbd>
              </div>
              <div className="flex justify-between">
                <span>{t("settings.shortcutGlobalMini")}</span>
                <kbd className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 font-mono">
                  Ctrl/Cmd + Shift + M
                </kbd>
              </div>
              {capabilities && !capabilities.global_shortcuts && (
                <div className="rounded-xl border border-[var(--accent-warn)]/40 bg-[var(--accent-warn)]/10 p-3 text-[11px] text-[var(--text-primary)]">
                  {t("settings.shortcutWaylandNote")}
                </div>
              )}
              {capabilities?.url_scheme && (
                <div className="border-t border-[var(--border-subtle)] pt-3">
                  <p className="font-medium text-[var(--text-primary)]">
                    URL Scheme
                  </p>
                  <code className="mt-1 block rounded bg-[var(--bg-elevated)] p-2 text-[11px] text-[var(--text-secondary)]">
                    pomodorum:///start?intent=Deep%20Work&amp;duration=25
                  </code>
                </div>
              )}
            </div>
          )}

          {section === "mcp" && (
            <div className="space-y-4">
              <div className="space-y-4 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 text-xs">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <p className="text-sm font-medium text-[var(--text-primary)]">
                      {t("settings.mcpTitle")}
                    </p>
                    <p className="mt-1 text-[11px] leading-relaxed text-[var(--text-secondary)]">
                      {t("settings.mcpDesc")}
                    </p>
                  </div>
                  <span
                    className={`rounded-full px-2.5 py-1 text-[10px] font-medium ${
                      mcpStatus?.bridge_active
                        ? "bg-[var(--accent-focus)]/15 text-[var(--accent-focus)]"
                        : "bg-[var(--bg-canvas)] text-[var(--text-secondary)]"
                    }`}
                  >
                    {mcpStatus?.bridge_active
                      ? `${t("settings.mcpStatusActive")} (127.0.0.1:${mcpStatus.bridge_port})`
                      : t("settings.mcpStatusInactive")}
                  </span>
                </div>

                <div className="space-y-2.5">
                  <label className="flex items-start justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/40 px-3 py-2.5">
                    <div>
                      <span className="font-medium text-[var(--text-primary)]">
                        {t("settings.mcpEnabled")}
                      </span>
                      <p className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
                        {t("settings.mcpEnabledHint")}
                      </p>
                    </div>
                    <input
                      type="checkbox"
                      aria-label={t("settings.mcpEnabled")}
                      checked={preferences.mcp_enabled ?? true}
                      onChange={(e) => {
                        void updatePreferences({
                          ...preferences,
                          mcp_enabled: e.target.checked,
                        });
                      }}
                      className="mt-0.5 h-4 w-4 accent-[var(--accent-focus)]"
                    />
                  </label>

                  <label className="flex items-start justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/40 px-3 py-2.5">
                    <div>
                      <span className="font-medium text-[var(--text-primary)]">
                        {t("settings.mcpAllowTimer")}
                      </span>
                      <p className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
                        {t("settings.mcpAllowTimerHint")}
                      </p>
                    </div>
                    <input
                      type="checkbox"
                      aria-label={t("settings.mcpAllowTimer")}
                      checked={preferences.mcp_allow_timer_control ?? false}
                      onChange={(e) => {
                        void updatePreferences({
                          ...preferences,
                          mcp_allow_timer_control: e.target.checked,
                        });
                      }}
                      className="mt-0.5 h-4 w-4 accent-[var(--accent-focus)]"
                    />
                  </label>

                  <label className="flex items-start justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/40 px-3 py-2.5">
                    <div>
                      <span className="font-medium text-[var(--text-primary)]">
                        {t("settings.mcpAllowDestructive")}
                      </span>
                      <p className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
                        {t("settings.mcpAllowDestructiveHint")}
                      </p>
                    </div>
                    <input
                      type="checkbox"
                      aria-label={t("settings.mcpAllowDestructive")}
                      checked={
                        preferences.mcp_allow_destructive_actions ?? false
                      }
                      onChange={(e) => {
                        void updatePreferences({
                          ...preferences,
                          mcp_allow_destructive_actions: e.target.checked,
                        });
                      }}
                      className="mt-0.5 h-4 w-4 accent-[var(--accent-focus)]"
                    />
                  </label>
                </div>

                {mcpStatus?.recommended_config_json && (
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[11px] font-medium text-[var(--text-secondary)]">
                        {t("settings.mcpConfigTitle")}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          void navigator.clipboard?.writeText(
                            mcpStatus.recommended_config_json,
                          );
                          setMcpCopied(true);
                          window.setTimeout(() => setMcpCopied(false), 2000);
                        }}
                        className="rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
                      >
                        {mcpCopied
                          ? t("settings.mcpCopied")
                          : t("settings.mcpCopyConfig")}
                      </button>
                    </div>
                    <pre className="overflow-x-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3 font-mono text-[11px] leading-relaxed text-[var(--text-primary)]">
                      {mcpStatus.recommended_config_json}
                    </pre>
                    {!mcpStatus.binary_detected && (
                      <p className="rounded-xl border border-[var(--accent-warn)]/40 bg-[var(--accent-warn)]/10 px-3 py-2 text-[11px] leading-relaxed text-[var(--text-primary)]">
                        {t("settings.mcpBinaryMissingHint")}
                      </p>
                    )}
                  </div>
                )}

                <p className="text-[11px] leading-relaxed text-[var(--text-secondary)]">
                  {t("settings.mcpCapabilitiesNote")}
                </p>
              </div>

              <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 text-xs">
                <div className="flex items-center justify-between gap-2">
                  <p className="text-sm font-medium text-[var(--text-primary)]">
                    {t("settings.mcpActivityTitle")}
                  </p>
                  <button
                    type="button"
                    onClick={() => void loadMcpStatus()}
                    className="rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
                  >
                    {t("settings.mcpActivityRefresh")}
                  </button>
                </div>

                {!mcpStatus?.recent_activity?.length ? (
                  <p className="text-[11px] text-[var(--text-secondary)]">
                    {t("settings.mcpActivityEmpty")}
                  </p>
                ) : (
                  <ul className="space-y-1.5">
                    {mcpStatus.recent_activity.map((entry, idx) => (
                      <li
                        key={`${entry.timestamp_ms}-${entry.tool_name}-${idx}`}
                        className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/40 px-3 py-2"
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="font-mono text-[11px] font-medium text-[var(--text-primary)]">
                              {entry.tool_name}
                            </span>
                            <span
                              className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                                entry.ok
                                  ? "bg-[var(--accent-focus)]/15 text-[var(--accent-focus)]"
                                  : "bg-[var(--accent-warn)]/20 text-[var(--accent-warn)]"
                              }`}
                            >
                              {entry.ok
                                ? t("settings.mcpActivityOk")
                                : t("settings.mcpActivityError")}
                            </span>
                          </div>
                          {entry.error && (
                            <p className="mt-0.5 text-[10px] text-[var(--text-secondary)]">
                              {entry.error}
                            </p>
                          )}
                        </div>
                        <span className="tabular-nums text-[10px] text-[var(--text-secondary)]">
                          {entry.duration_ms} ms ·{" "}
                          {new Date(entry.timestamp_ms).toLocaleTimeString()}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            </div>
          )}

          {section === "sync" && (
            <div className="space-y-4">
              <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 text-xs">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <p className="text-sm font-medium text-[var(--text-primary)]">
                      {t("settings.backupsTitle")}
                    </p>
                    <p className="mt-0.5 text-[var(--text-secondary)]">
                      {t("settings.backupsDesc")}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() =>
                      void createBackupNow().then((info) => {
                        if (info) {
                          setBackupCreatedFeedback(
                            t("settings.backupsCreated", {
                              file: info.filename,
                            }),
                          );
                        }
                      })
                    }
                    className="rounded-xl bg-[var(--accent-focus)] px-3 py-1.5 text-xs font-semibold text-white transition hover:brightness-110"
                  >
                    {t("settings.backupsCreateBtn")}
                  </button>
                </div>

                {backupCreatedFeedback && (
                  <p className="text-[11px] text-[var(--accent-ok)]">
                    {backupCreatedFeedback}
                  </p>
                )}

                <div className="flex items-center justify-between gap-3 border-t border-[var(--border-subtle)] pt-3">
                  <span className="text-sm font-medium text-[var(--text-primary)]">
                    {t("settings.backupsRetention")}
                  </span>
                  <SessionSelect<string>
                    ariaLabel={t("settings.backupsRetention")}
                    value={String(preferences.backup_retention_days ?? 14)}
                    onChange={(val) =>
                      savePatch({ backup_retention_days: Number(val) || 14 })
                    }
                    align="right"
                    buttonClassName="tabular-nums h-9 min-w-[120px] bg-[var(--bg-elevated)] px-3 text-xs"
                    options={[
                      {
                        value: "7",
                        label: t("settings.backupsRetentionDays", { days: 7 }),
                      },
                      {
                        value: "14",
                        label: t("settings.backupsRetentionDays", { days: 14 }),
                      },
                      {
                        value: "30",
                        label: t("settings.backupsRetentionDays", { days: 30 }),
                      },
                      {
                        value: "60",
                        label: t("settings.backupsRetentionDays", { days: 60 }),
                      },
                    ]}
                  />
                </div>

                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!exportPath.trim()) return;
                    void exportBackupToPath(exportPath.trim()).then((info) => {
                      if (info) {
                        setExportFeedback(
                          t("settings.backupsExported", { path: info.path }),
                        );
                        setExportPath("");
                      }
                    });
                  }}
                  className="flex flex-col gap-2 border-t border-[var(--border-subtle)] pt-3 sm:flex-row"
                >
                  <input
                    type="text"
                    value={exportPath}
                    onChange={(e) => setExportPath(e.target.value)}
                    placeholder={t("settings.backupsExportPlaceholder")}
                    aria-label={t("settings.backupsExportPlaceholder")}
                    className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs text-[var(--text-primary)]"
                  />
                  <button
                    type="submit"
                    className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110"
                  >
                    {t("settings.backupsExportBtn")}
                  </button>
                </form>

                {exportFeedback && (
                  <p className="text-[11px] text-[var(--accent-ok)]">
                    {exportFeedback}
                  </p>
                )}

                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!externalRestorePath.trim()) return;
                    if (!confirmExternalRestore) {
                      setConfirmExternalRestore(true);
                      return;
                    }
                    const target = externalRestorePath.trim();
                    setConfirmExternalRestore(false);
                    void restoreBackup(target).then((rep) => {
                      if (rep?.integrity_ok) {
                        setExternalRestorePath("");
                      }
                    });
                  }}
                  className="flex flex-col gap-2 sm:flex-row"
                >
                  <input
                    type="text"
                    value={externalRestorePath}
                    onChange={(e) => {
                      setExternalRestorePath(e.target.value);
                      setConfirmExternalRestore(false);
                    }}
                    placeholder={t("settings.backupsRestoreExternalPlaceholder")}
                    aria-label={t("settings.backupsRestoreExternalPlaceholder")}
                    className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs text-[var(--text-primary)]"
                  />
                  {confirmExternalRestore ? (
                    <div className="flex items-center gap-1.5">
                      <button
                        type="submit"
                        className="rounded-xl bg-[var(--accent-focus)] px-3 py-1.5 text-xs font-semibold text-white hover:brightness-110"
                      >
                        {t("settings.backupsRestoreConfirm")}
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmExternalRestore(false)}
                        className="rounded-xl border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs text-[var(--text-secondary)]"
                      >
                        {t("settings.backupsRestoreCancel")}
                      </button>
                    </div>
                  ) : (
                    <button
                      type="submit"
                      className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:brightness-110"
                    >
                      {t("settings.backupsRestoreExternalBtn")}
                    </button>
                  )}
                </form>

                {lastRestoreReport?.integrity_ok && (
                  <p
                    data-testid="backup-restore-ok"
                    className="rounded-xl border border-[var(--accent-ok)]/40 bg-[var(--accent-ok)]/10 px-3 py-2 text-[11px] text-[var(--text-primary)]"
                  >
                    {t("settings.backupsRestoredOk")}
                  </p>
                )}

                {backupsLoading ? (
                  <p className="text-[11px] text-[var(--text-secondary)]">
                    {t("common.loading")}
                  </p>
                ) : backups.length === 0 ? (
                  <p className="text-[11px] text-[var(--text-secondary)]">
                    {t("settings.backupsEmpty")}
                  </p>
                ) : (
                  <ul className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3">
                    {backups.map((b) => {
                      const isConfirming = confirmRestorePath === b.path;
                      const kb = Math.max(1, Math.round(b.size_bytes / 1024));
                      return (
                        <li
                          key={b.path}
                          className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/50 px-3 py-2"
                        >
                          <div className="min-w-0">
                            <p className="truncate font-mono text-[11px] font-medium text-[var(--text-primary)]">
                              {b.filename}
                            </p>
                            <p className="tabular-nums text-[10px] text-[var(--text-secondary)]">
                              {kb} KB ·{" "}
                              {new Date(b.created_at_ms).toLocaleString()}
                            </p>
                          </div>
                          {isConfirming ? (
                            <div className="flex items-center gap-1.5">
                              <button
                                type="button"
                                onClick={() => {
                                  setConfirmRestorePath(null);
                                  void restoreBackup(b.path);
                                }}
                                className="rounded-lg bg-[var(--accent-focus)] px-2.5 py-1 text-[11px] font-semibold text-white hover:brightness-110"
                              >
                                {t("settings.backupsRestoreConfirm")}
                              </button>
                              <button
                                type="button"
                                onClick={() => setConfirmRestorePath(null)}
                                className="rounded-lg border border-[var(--border-subtle)] px-2 py-1 text-[11px] text-[var(--text-secondary)]"
                              >
                                {t("settings.backupsRestoreCancel")}
                              </button>
                            </div>
                          ) : (
                            <button
                              type="button"
                              onClick={() => setConfirmRestorePath(b.path)}
                              className="rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
                            >
                              {t("settings.backupsRestoreBtn")}
                            </button>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>

              <div className="space-y-1.5 rounded-2xl border border-[var(--accent-warn)]/40 bg-[var(--accent-warn)]/10 p-4 text-xs">
                <p className="font-semibold text-[var(--text-primary)]">
                  {t("settings.syncthingTitle")}
                </p>
                <p className="text-[11px] leading-relaxed text-[var(--text-secondary)]">
                  {t("settings.syncthingWarning")}
                </p>
              </div>

              <SyncSettingsPanel />
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

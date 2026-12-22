import { useEffect, useMemo, useRef, useState } from "react";
import {
  AppWindow,
  Check,
  Copy,
  Globe,
  Layers,
  RefreshCw,
  RotateCw,
  Search,
  Trash2,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import { trimTrailingChar } from "../lib/stringUtils";
import type { BlockRuleType } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { SessionSelect } from "./SessionSelect";

const GLOBAL_SCOPE = "__global__";
const FILTER_ALL = "__all__";

interface BlockerSettingsPanelProps {
  savePatch: (patch: {
    blocker_enabled?: boolean;
    dnd_enabled?: boolean;
  }) => void;
}

export function BlockerSettingsPanel({ savePatch }: BlockerSettingsPanelProps) {
  const preferences = usePomodorumStore((s) => s.preferences);
  const categories = usePomodorumStore((s) => s.categories);
  const blockRules = usePomodorumStore((s) => s.blockRules);
  const blockPacks = usePomodorumStore((s) => s.blockPacks);
  const discoveredApps = usePomodorumStore((s) => s.discoveredApps);
  const loadingDiscoveredApps = usePomodorumStore(
    (s) => s.loadingDiscoveredApps,
  );
  const extensionBridgeStatus = usePomodorumStore(
    (s) => s.extensionBridgeStatus,
  );
  const capabilities = usePomodorumStore((s) => s.capabilities);
  const upsertBlockRule = usePomodorumStore((s) => s.upsertBlockRule);
  const deleteBlockRule = usePomodorumStore((s) => s.deleteBlockRule);
  const applyBlockPack = usePomodorumStore((s) => s.applyBlockPack);
  const loadDiscoveredApps = usePomodorumStore((s) => s.loadDiscoveredApps);
  const loadExtensionBridgeStatus = usePomodorumStore(
    (s) => s.loadExtensionBridgeStatus,
  );
  const rotateExtensionBridgeToken = usePomodorumStore(
    (s) => s.rotateExtensionBridgeToken,
  );
  const { t, lang } = useI18n();

  const [targetScope, setTargetScope] = useState<string>(GLOBAL_SCOPE);
  const [ruleFilter, setRuleFilter] = useState<string>(FILTER_ALL);
  const [newRuleType, setNewRuleType] = useState<BlockRuleType>("website");
  const [newPattern, setNewPattern] = useState("");
  const [appQuery, setAppQuery] = useState("");
  const [busyPackId, setBusyPackId] = useState<string | null>(null);
  const [copiedPairUri, setCopiedPairUri] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    void loadExtensionBridgeStatus();
    const timer = window.setInterval(() => {
      void loadExtensionBridgeStatus();
    }, 3000);
    return () => {
      window.clearInterval(timer);
    };
  }, [loadExtensionBridgeStatus]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const targetCategoryId =
    targetScope === GLOBAL_SCOPE ? null : targetScope;

  const categoryById = useMemo(
    () => new Map(categories.map((c) => [c.id, c])),
    [categories],
  );

  const scopeOptions = useMemo(
    () => [
      { value: GLOBAL_SCOPE, label: t("settings.blockerScopeGlobal") },
      ...categories.map((cat) => ({
        value: cat.id,
        label: `${t("settings.blockerScopeCategory")}: ${cat.name}`,
      })),
    ],
    [categories, t],
  );

  const filteredApps = useMemo(() => {
    const q = appQuery.trim().toLowerCase();
    if (!q) return discoveredApps;
    return discoveredApps.filter(
      (app) =>
        app.display_name.toLowerCase().includes(q) ||
        app.process_name.toLowerCase().includes(q),
    );
  }, [appQuery, discoveredApps]);

  const filteredRules = useMemo(() => {
    if (ruleFilter === FILTER_ALL) return blockRules;
    if (ruleFilter === GLOBAL_SCOPE) {
      return blockRules.filter((r) => (r.category_id ?? null) === null);
    }
    return blockRules.filter((r) => r.category_id === ruleFilter);
  }, [blockRules, ruleFilter]);

  if (!preferences) return null;

  const handleTogglePack = async (packId: string, enable: boolean) => {
    setBusyPackId(packId);
    try {
      await applyBlockPack(packId, enable, targetCategoryId);
    } finally {
      setBusyPackId(null);
    }
  };

  return (
    <div className="space-y-4">
      {/* 1. Control maestro + Modo + DND */}
      <div className="space-y-4 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-sm font-medium">
              {t("settings.blockerMaster")}
            </div>
            <div className="text-xs text-[var(--text-secondary)]">
              {t("settings.blockerMasterDesc")}
            </div>
          </div>
          <input
            type="checkbox"
            aria-label={t("settings.blockerMaster")}
            checked={Boolean(preferences.blocker_enabled)}
            onChange={(e) => savePatch({ blocker_enabled: e.target.checked })}
            className="h-4 w-4 accent-[var(--accent-focus)]"
          />
        </div>

        <div className="flex items-center justify-between gap-4 border-t border-[var(--border-subtle)] pt-4">
          <div>
            <div className="text-sm font-medium">{t("settings.dndMaster")}</div>
            <div className="text-xs text-[var(--text-secondary)]">
              {t("settings.dndMasterDesc")}
            </div>
            {capabilities && !capabilities.system_dnd && (
              <div className="mt-1 text-[11px] text-[var(--accent-warn)]">
                {t("settings.dndUnsupportedNote")}
              </div>
            )}
          </div>
          <input
            type="checkbox"
            aria-label={t("settings.dndMaster")}
            disabled={Boolean(capabilities && !capabilities.system_dnd)}
            checked={
              capabilities && !capabilities.system_dnd
                ? false
                : Boolean(preferences.dnd_enabled)
            }
            onChange={(e) => savePatch({ dnd_enabled: e.target.checked })}
            className="h-4 w-4 accent-[var(--accent-focus)] disabled:cursor-not-allowed disabled:opacity-45"
          />
        </div>
      </div>

      {capabilities && !capabilities.web_blocker && (
        <div className="rounded-xl border border-[var(--accent-warn)]/40 bg-[var(--accent-warn)]/10 p-3 text-xs text-[var(--text-primary)]">
          {t("settings.blockerNote")}
        </div>
      )}

      {/* 2B. Extensión de navegador */}
      {extensionBridgeStatus &&
        (() => {
          const lastHb = extensionBridgeStatus.last_heartbeat_ms;
          const isExtensionConnected = Boolean(
            extensionBridgeStatus.running &&
              lastHb &&
              Date.now() - lastHb < 35_000,
          );
          return (
            <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <h3 className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
                    <Globe className="h-4 w-4 text-[var(--text-secondary)]" />
                    <span>{t("settings.blockerExtTitle")}</span>
                  </h3>
                  <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
                    {t("settings.blockerExtDesc")}
                  </p>
                </div>
                <span
                  className={`rounded-full px-2.5 py-0.5 text-[10px] font-semibold ${
                    isExtensionConnected
                      ? "bg-emerald-500/15 text-emerald-400"
                      : "bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                  }`}
                >
                  {isExtensionConnected
                    ? t("settings.blockerExtConnected")
                    : extensionBridgeStatus.running
                      ? t("settings.blockerExtPending")
                      : t("settings.blockerExtOffline")}
                </span>
              </div>

              {extensionBridgeStatus.pairing_uri && (
                <div className="flex flex-wrap items-center gap-2">
                  <code className="min-w-[200px] flex-1 truncate rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/40 px-3 py-2 text-[11px] text-[var(--text-primary)]">
                    {extensionBridgeStatus.pairing_uri}
                  </code>
                  <button
                    type="button"
                    onClick={() => {
                      const uri = extensionBridgeStatus.pairing_uri;
                      if (!uri) return;
                      if (navigator.clipboard?.writeText) {
                        void navigator.clipboard.writeText(uri);
                      }
                      setCopiedPairUri(true);
                      if (copyTimerRef.current !== null) {
                        window.clearTimeout(copyTimerRef.current);
                      }
                      copyTimerRef.current = window.setTimeout(() => {
                        setCopiedPairUri(false);
                      }, 2000);
                    }}
                    className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:brightness-110"
                  >
                    {copiedPairUri ? (
                      <Check className="h-3.5 w-3.5 text-emerald-400" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" />
                    )}
                    <span>
                      {copiedPairUri
                        ? t("settings.blockerExtCopied")
                        : t("settings.blockerExtCopy")}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void rotateExtensionBridgeToken()}
                    className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:brightness-110"
                  >
                    <RotateCw className="h-3.5 w-3.5" />
                    <span>{t("settings.blockerExtRotate")}</span>
                  </button>
                </div>
              )}

              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--text-secondary)]">
                <span>
                  {isExtensionConnected && lastHb
                    ? t("settings.blockerExtHeartbeat", {
                        time: new Date(lastHb).toLocaleTimeString(),
                      })
                    : t("settings.blockerExtNoHeartbeat")}
                </span>
              </div>
            </div>
          );
        })()}

      {/* 3. Perfil objetivo */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-5 py-3.5">
        <div className="flex items-center gap-2 text-xs font-medium text-[var(--text-primary)]">
          <Layers className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
          <span>{t("settings.blockerProfileLabel")}</span>
        </div>
        <SessionSelect<string>
          ariaLabel={t("settings.blockerProfileLabel")}
          value={targetScope}
          onChange={setTargetScope}
          align="right"
          buttonClassName="h-9 min-w-[200px] px-3 text-xs"
          menuClassName="w-60"
          options={scopeOptions}
        />
      </div>

      {/* 4. Packs de 1 clic */}
      {blockPacks.length > 0 && (
        <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              {t("settings.blockerPacksTitle")}
            </h3>
            <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
              {t("settings.blockerPacksDesc")}
            </p>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            {blockPacks.map((pack) => {
              const matchedCount = pack.domains.filter((domain) =>
                blockRules.some(
                  (r) =>
                    r.enabled &&
                    r.rule_type === "website" &&
                    (r.category_id ?? null) === targetCategoryId &&
                    r.pattern.trim().toLowerCase() === domain,
                ),
              ).length;
              const isAllActive = matchedCount === pack.domains.length;
              const isPartial = matchedCount > 0 && !isAllActive;
              const packName = lang === "en" ? pack.name_en : pack.name_es;
              const packDesc =
                lang === "en" ? pack.description_en : pack.description_es;

              return (
                <div
                  key={pack.id}
                  className="flex flex-col justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/40 p-3.5"
                >
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-semibold text-[var(--text-primary)]">
                        {packName}
                      </span>
                      {isAllActive && (
                        <span className="rounded-full bg-[var(--accent-focus)]/15 px-2 py-0.5 text-[10px] font-medium text-[var(--accent-focus)]">
                          {t("settings.blockerPackActive")}
                        </span>
                      )}
                      {isPartial && (
                        <span className="rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] text-[var(--text-secondary)]">
                          {t("settings.blockerPackPartial", {
                            active: matchedCount,
                            total: pack.domains.length,
                          })}
                        </span>
                      )}
                    </div>
                    <p className="text-[11px] text-[var(--text-secondary)]">
                      {packDesc}
                    </p>
                    <div className="flex flex-wrap gap-1 pt-0.5">
                      {pack.domains.slice(0, 4).map((d) => (
                        <span
                          key={d}
                          className="rounded bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]"
                        >
                          {d}
                        </span>
                      ))}
                      {pack.domains.length > 4 && (
                        <span className="rounded bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                          +{pack.domains.length - 4}
                        </span>
                      )}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={busyPackId === pack.id}
                    onClick={() => void handleTogglePack(pack.id, !isAllActive)}
                    className={`h-8 w-full rounded-lg text-xs font-semibold transition ${
                      isAllActive
                        ? "border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:brightness-110"
                        : "bg-[var(--accent-focus)] text-white hover:brightness-110"
                    } disabled:opacity-60`}
                  >
                    {isAllActive
                      ? t("settings.blockerPackDeactivate")
                      : t("settings.blockerPackActivate")}
                  </button>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* 5. App Picker visual */}
      <div className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
              <AppWindow className="h-4 w-4 text-[var(--text-secondary)]" />
              <span>{t("settings.blockerAppPickerTitle")}</span>
            </h3>
            <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
              {t("settings.blockerAppPickerDesc")}
            </p>
          </div>
          <button
            type="button"
            disabled={loadingDiscoveredApps}
            onClick={() => void loadDiscoveredApps()}
            className="flex h-8 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:brightness-110 disabled:opacity-60"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${loadingDiscoveredApps ? "animate-spin" : ""}`}
            />
            <span>
              {loadingDiscoveredApps
                ? t("settings.blockerAppScanning")
                : t("settings.blockerAppScan")}
            </span>
          </button>
        </div>

        {discoveredApps.length > 0 ? (
          <div className="space-y-2.5">
            <div className="relative">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-secondary)]" />
              <input
                type="text"
                value={appQuery}
                onChange={(e) => setAppQuery(e.target.value)}
                placeholder={t("settings.blockerAppSearch")}
                className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/40 pl-8 pr-3 text-xs text-[var(--text-primary)]"
              />
            </div>
            <div className="max-h-56 divide-y divide-[var(--border-subtle)] overflow-y-auto rounded-xl border border-[var(--border-subtle)]">
              {filteredApps.map((app) => {
                const existingRule = blockRules.find(
                  (r) =>
                    r.rule_type === "app" &&
                    (r.category_id ?? null) === targetCategoryId &&
                    r.pattern.trim().toLowerCase() ===
                      app.process_name.trim().toLowerCase(),
                );
                const isBlocked = Boolean(existingRule?.enabled);
                return (
                  <div
                    key={`${app.process_name}-${app.identifier}`}
                    className="flex items-center justify-between gap-3 px-3 py-2 text-xs"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="truncate font-medium text-[var(--text-primary)]">
                          {app.display_name}
                        </span>
                        {app.is_running && (
                          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-400">
                            <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                            {t("settings.blockerAppRunning")}
                          </span>
                        )}
                      </div>
                      <div className="truncate text-[11px] text-[var(--text-secondary)]">
                        {app.process_name}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        if (existingRule && existingRule.enabled) {
                          void deleteBlockRule(existingRule.id);
                        } else if (existingRule) {
                          void upsertBlockRule(
                            existingRule.id,
                            "app",
                            existingRule.pattern,
                            true,
                            targetCategoryId,
                          );
                        } else {
                          void upsertBlockRule(
                            null,
                            "app",
                            app.process_name,
                            true,
                            targetCategoryId,
                          );
                        }
                      }}
                      className={`inline-flex h-7 shrink-0 items-center gap-1 rounded-lg px-2.5 text-[11px] font-semibold transition ${
                        isBlocked
                          ? "border border-[var(--accent-focus)]/40 bg-[var(--accent-focus)]/15 text-[var(--accent-focus)]"
                          : "border border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-primary)] hover:brightness-110"
                      }`}
                    >
                      {isBlocked && <Check className="h-3 w-3" />}
                      <span>
                        {isBlocked
                          ? t("settings.blockerAppBlocked")
                          : t("settings.blockerAppBlock")}
                      </span>
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        ) : (
          <p className="text-xs text-[var(--text-secondary)]">
            {t("settings.blockerAppEmpty")}
          </p>
        )}
      </div>

      {/* 6. Reglas manuales + listado por perfil */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (!newPattern.trim()) return;
          void upsertBlockRule(
            null,
            newRuleType,
            newPattern,
            true,
            targetCategoryId,
          );
          setNewPattern("");
        }}
        className="flex flex-wrap gap-2"
      >
        <SessionSelect<BlockRuleType>
          ariaLabel={t("settings.blocker")}
          value={newRuleType}
          onChange={setNewRuleType}
          align="left"
          buttonClassName="h-10 min-w-[124px] px-3 text-xs"
          menuClassName="w-40"
          options={[
            { value: "website", label: t("settings.website") },
            { value: "app", label: t("settings.app") },
          ]}
        />
        <input
          type="text"
          value={newPattern}
          onChange={(e) => setNewPattern(e.target.value)}
          placeholder="x.com, youtube.com, Slack..."
          className="h-10 min-w-[180px] flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs"
        />
        <button
          type="submit"
          className="h-10 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white"
        >
          {t("settings.add")}
        </button>
      </form>
      <p className="px-1 text-[11px] text-[var(--text-secondary)]">
        {t("settings.blockerSyntaxHint")}
      </p>

      <div className="space-y-2 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
        <div className="flex flex-wrap items-center justify-between gap-2 pb-1">
          <span className="text-xs font-semibold text-[var(--text-primary)]">
            {t("settings.blockerRulesTitle")} ({filteredRules.length})
          </span>
          <div className="flex flex-wrap gap-1.5">
            {[
              { id: FILTER_ALL, label: t("settings.blockerFilterAll") },
              { id: GLOBAL_SCOPE, label: t("settings.blockerScopeGlobal") },
              ...categories
                .filter((cat) =>
                  blockRules.some((r) => r.category_id === cat.id),
                )
                .map((cat) => ({ id: cat.id, label: cat.name })),
            ].map((tab) => (
              <button
                key={tab.id}
                type="button"
                onClick={() => setRuleFilter(tab.id)}
                className={`rounded-lg px-2.5 py-1 text-[11px] font-medium transition ${
                  ruleFilter === tab.id
                    ? "bg-[var(--accent-focus)] text-white"
                    : "bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {tab.label}
              </button>
            ))}
          </div>
        </div>

        {filteredRules.length === 0 ? (
          <p className="py-3 text-center text-xs text-[var(--text-secondary)]">
            {t("settings.blockerRulesEmpty")}
          </p>
        ) : (
          <ul className="divide-y divide-[var(--border-subtle)]">
            {filteredRules.map((rule) => {
              const cat = rule.category_id
                ? categoryById.get(rule.category_id)
                : null;
              const trimmedPat = rule.pattern.trim().toLowerCase();
              const isAllow =
                rule.rule_type === "website" &&
                (trimmedPat.startsWith("!") || trimmedPat.startsWith("allow:"));
              const strippedPat = trimmedPat
                .replace(/^!/, "")
                .replace(/^allow:/, "")
                .trim()
                .replace(/^https?:\/\//, "")
                .split(/[?#]/)[0];
              const slashIdx = strippedPat.indexOf("/");
              const isPath =
                rule.rule_type === "website" &&
                slashIdx >= 0 &&
                trimTrailingChar(strippedPat.slice(slashIdx + 1), "/").length >
                  0;
              return (
                <li
                  key={rule.id}
                  className="flex items-center justify-between py-2.5 text-xs"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      type="checkbox"
                      aria-label={`${rule.pattern} enabled`}
                      checked={rule.enabled}
                      onChange={() =>
                        void upsertBlockRule(
                          rule.id,
                          rule.rule_type,
                          rule.pattern,
                          !rule.enabled,
                          rule.category_id ?? null,
                        )
                      }
                      className="h-4 w-4 accent-[var(--accent-focus)]"
                    />
                    <span className="rounded bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] uppercase text-[var(--text-secondary)]">
                      {rule.rule_type}
                    </span>
                    {isAllow && (
                      <span className="rounded bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium uppercase text-emerald-400">
                        {t("settings.blockerRuleAllow")}
                      </span>
                    )}
                    {isPath && (
                      <span className="rounded bg-amber-500/15 px-2 py-0.5 text-[10px] font-medium uppercase text-amber-300">
                        {t("settings.blockerRulePath")}
                      </span>
                    )}
                    <span
                      className={`font-medium ${
                        rule.enabled
                          ? "text-[var(--text-primary)]"
                          : "text-[var(--text-secondary)] line-through"
                      }`}
                    >
                      {rule.pattern}
                    </span>
                    {cat ? (
                      <span className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 px-2 py-0.5 text-[10px] text-[var(--text-secondary)]">
                        <span
                          className="h-2 w-2 rounded-full"
                          style={{ backgroundColor: cat.color_hex }}
                        />
                        {cat.name}
                      </span>
                    ) : (
                      <span className="rounded-full bg-[var(--bg-elevated)]/40 px-2 py-0.5 text-[10px] text-[var(--text-secondary)]">
                        {t("settings.blockerScopeGlobal")}
                      </span>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={() => void deleteBlockRule(rule.id)}
                    aria-label={`${t("editSession.delete")} ${rule.pattern}`}
                    className="text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}

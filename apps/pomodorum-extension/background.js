import { evaluateUrl, formatRuleLabel, parsePairUri } from "./matcher.js";

const api = globalThis.browser ?? globalThis.chrome;
const STORAGE_KEY_CONFIG = "pomodorum_ext_config_v1";
const STORAGE_KEY_STATE = "pomodorum_ext_state_v1";
const DEFAULT_PORT = 47821;
const KEEPALIVE_ALARM = "pomodorum-sync-keepalive";

let cachedConfig = null;
let cachedState = null;
let connected = false;
let lastError = null;
let pollTimer = null;
let lastRulesSignature = "";

async function storageGet(key) {
  return new Promise((resolve) => {
    api.storage.local.get([key], (res) => resolve(res?.[key] ?? null));
  });
}

async function storageSet(obj) {
  return new Promise((resolve) => {
    api.storage.local.set(obj, () => resolve());
  });
}

async function loadConfig() {
  if (cachedConfig) return cachedConfig;
  const saved = await storageGet(STORAGE_KEY_CONFIG);
  cachedConfig = saved && typeof saved === "object"
    ? {
        port: Number(saved.port) || DEFAULT_PORT,
        token: typeof saved.token === "string" ? saved.token : "",
      }
    : { port: DEFAULT_PORT, token: "" };
  return cachedConfig;
}

async function saveConfig(next) {
  cachedConfig = {
    port: Number(next.port) || DEFAULT_PORT,
    token: String(next.token || "").trim(),
  };
  await storageSet({ [STORAGE_KEY_CONFIG]: cachedConfig });
  return cachedConfig;
}

function formatBadgeRemaining(state) {
  const raw = typeof state?.formatted_remaining === "string"
    ? state.formatted_remaining.trim()
    : "";
  if (!raw) return "ON";
  const parts = raw.split(":").map((n) => Number(n));
  if (parts.some((n) => Number.isNaN(n))) return "ON";
  let totalSecs = 0;
  if (parts.length === 2) {
    totalSecs = parts[0] * 60 + parts[1];
  } else if (parts.length === 3) {
    totalSecs = parts[0] * 3600 + parts[1] * 60 + parts[2];
  } else {
    return "ON";
  }
  if (totalSecs <= 0) return "0m";
  if (totalSecs < 60) return "<1m";
  const mins = Math.ceil(totalSecs / 60);
  return mins >= 100 ? "99m" : `${mins}m`;
}

async function updateBadge(state, isConnected) {
  if (!api.action) return;
  try {
    if (!isConnected) {
      await api.action.setBadgeText({ text: "!" });
      await api.action.setBadgeBackgroundColor({ color: "#686262" });
      await api.action.setTitle?.({ title: "Pomodorum — Sin conexión con Desktop" });
    } else if (state?.active) {
      await api.action.setBadgeText({ text: formatBadgeRemaining(state) });
      await api.action.setBadgeBackgroundColor({ color: "#DF4848" });
      const rem = state.formatted_remaining ? ` (${state.formatted_remaining})` : "";
      await api.action.setTitle?.({ title: `Pomodorum — Focus activo${rem}` });
    } else {
      await api.action.setBadgeText({ text: "" });
      await api.action.setTitle?.({ title: "Pomodorum Focus Shield — Conectado" });
    }
  } catch {
    // Ignore badge API quirks
  }
}

async function resetDisconnectedState() {
  connected = false;
  cachedState = null;
  lastRulesSignature = "";
  await storageSet({ [STORAGE_KEY_STATE]: null });
}

function formatBridgeError(err) {
  const msg = err instanceof Error ? err.message : String(err || "");
  if (
    err instanceof TypeError ||
    /networkerror|failed to fetch|load failed|connection refused/i.test(msg)
  ) {
    return "Pomodorum Desktop cerrado o sin conexión";
  }
  return msg || "Pomodorum Desktop no responde";
}

function shieldUrlFor(targetUrl, match) {
  const base = api.runtime.getURL("shield.html");
  const params = new URLSearchParams({
    url: targetUrl,
    host: match.host || "",
    rule: formatRuleLabel(match.matchedRule),
  });
  return `${base}?${params.toString()}`;
}

async function maybeRedirectTab(tabId, urlString) {
  if (!urlString || typeof tabId !== "number" || tabId < 0) return;
  if (urlString.startsWith(api.runtime.getURL(""))) return;
  if (!connected || !cachedState?.active) return;

  const res = evaluateUrl(urlString, cachedState);
  if (!res.blocked) return;

  const target = shieldUrlFor(urlString, res);
  try {
    await api.tabs.update(tabId, { url: target });
    void postBridge("/v1/blocked-alert", { host: res.host || "" }).catch(() => {});
  } catch {
    // Tab might already be closed
  }
}

async function sweepOpenTabs() {
  if (!connected || !cachedState?.active) return;
  try {
    const tabs = await api.tabs.query({});
    for (const tab of tabs) {
      if (tab.id != null && tab.url) {
        await maybeRedirectTab(tab.id, tab.url);
      }
    }
  } catch {
    // Ignore query errors
  }
}

async function fetchBridgeState() {
  const cfg = await loadConfig();
  if (!cfg.token) {
    lastError = "No emparejado";
    await resetDisconnectedState();
    await updateBadge(null, false);
    scheduleNextPoll(10000);
    return null;
  }

  try {
    const resp = await fetch(`http://127.0.0.1:${cfg.port}/v1/state`, {
      method: "GET",
      headers: {
        "X-Pomodorum-Token": cfg.token,
      },
      cache: "no-store",
    });

    if (resp.status === 401 || resp.status === 403) {
      lastError = "Token inválido o rotado";
      await resetDisconnectedState();
      await updateBadge(null, false);
      scheduleNextPoll(10000);
      return null;
    }

    if (!resp.ok) {
      throw new Error(`HTTP ${resp.status}`);
    }

    const nextState = await resp.json();
    const signature = JSON.stringify({
      active: Boolean(nextState.active),
      rules: nextState.rules || [],
    });
    const changed = signature !== lastRulesSignature;
    lastRulesSignature = signature;

    cachedState = nextState;
    connected = true;
    lastError = null;
    await storageSet({ [STORAGE_KEY_STATE]: nextState });
    await updateBadge(nextState, true);

    if (changed && nextState.active) {
      await sweepOpenTabs();
    }

    scheduleNextPoll(nextState.active ? 2000 : 5000);
    return nextState;
  } catch (err) {
    lastError = formatBridgeError(err);
    await resetDisconnectedState();
    await updateBadge(null, false);
    scheduleNextPoll(10000);
    return null;
  }
}

function scheduleNextPoll(delayMs) {
  if (pollTimer) {
    clearTimeout(pollTimer);
  }
  pollTimer = setTimeout(() => {
    void fetchBridgeState();
  }, delayMs);
}

async function postBridge(path, payload) {
  const cfg = await loadConfig();
  if (!cfg.token) {
    throw new Error("Extensión no emparejada con Pomodorum Desktop");
  }
  const resp = await fetch(`http://127.0.0.1:${cfg.port}${path}`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "X-Pomodorum-Token": cfg.token,
    },
    body: JSON.stringify(payload || {}),
  });
  const data = await resp.json().catch(() => ({}));
  if (!resp.ok) {
    throw new Error(data.error || `Error HTTP ${resp.status}`);
  }
  return data;
}

if (api.webNavigation?.onBeforeNavigate) {
  api.webNavigation.onBeforeNavigate.addListener((details) => {
    if (details.frameId !== 0) return;
    void maybeRedirectTab(details.tabId, details.url);
  });
}

if (api.tabs?.onUpdated) {
  api.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
    const candidateUrl = changeInfo.url || (changeInfo.status === "loading" ? tab?.url : null);
    if (candidateUrl) {
      void maybeRedirectTab(tabId, candidateUrl);
    }
  });
}

if (api.alarms) {
  api.alarms.create(KEEPALIVE_ALARM, { periodInMinutes: 0.5 });
  api.alarms.onAlarm.addListener((alarm) => {
    if (alarm?.name === KEEPALIVE_ALARM) {
      void fetchBridgeState();
    }
  });
}

api.runtime.onInstalled.addListener(() => {
  void fetchBridgeState();
});

api.runtime.onStartup?.addListener(() => {
  void fetchBridgeState();
});

api.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  (async () => {
    switch (msg?.type) {
      case "GET_BRIDGE_STATUS": {
        const cfg = await loadConfig();
        return {
          ok: true,
          connected,
          lastError,
          config: { port: cfg.port, hasToken: Boolean(cfg.token) },
          state: connected ? cachedState : null,
        };
      }
      case "SYNC_NOW": {
        const state = await fetchBridgeState();
        return {
          ok: Boolean(state),
          connected,
          lastError,
          state: cachedState,
        };
      }
      case "SAVE_PAIRING": {
        const parsed = parsePairUri(msg.pairUri || "");
        if (!parsed) {
          return {
            ok: false,
            error: "Código inválido. Usa el formato pomodorum-ext://127.0.0.1:PUERTO?token=...",
          };
        }
        await saveConfig(parsed);
        const state = await fetchBridgeState();
        return {
          ok: true,
          connected,
          lastError,
          state,
        };
      }
      case "QUICK_BLOCK": {
        const rule = await postBridge("/v1/rules/quick-block", {
          pattern: msg.pattern,
          use_active_category: Boolean(msg.useActiveCategory),
        });
        await fetchBridgeState();
        return { ok: true, rule, state: cachedState };
      }
      case "FOCUS_POMODORUM": {
        await postBridge("/v1/focus-window", {});
        return { ok: true };
      }
      case "SYNC_BACKEND_NOW": {
        const report = await postBridge("/v1/sync/now", {});
        await fetchBridgeState();
        return { ok: true, report, state: cachedState };
      }
      default:
        return { ok: false, error: "Mensaje desconocido" };
    }
  })()
    .then((res) => sendResponse(res))
    .catch((err) =>
      sendResponse({
        ok: false,
        error: err instanceof Error ? err.message : String(err),
      }),
    );
  return true;
});

void fetchBridgeState();

import { normalizeHost, trimTrailingChar } from "./matcher.js";

const api = globalThis.browser ?? globalThis.chrome;

const connDot = document.getElementById("conn-dot");
const connLabel = document.getElementById("conn-label");
const sessionPhase = document.getElementById("session-phase");
const sessionTimer = document.getElementById("session-timer");
const sessionIntention = document.getElementById("session-intention");
const telemetrySection = document.getElementById("telemetry-section");
const todaySummaryEl = document.getElementById("today-summary");
const rulesCountEl = document.getElementById("rules-count");
const todayProgressEl = document.getElementById("today-progress");
const syncDotEl = document.getElementById("sync-dot");
const syncLabelEl = document.getElementById("sync-label");
const syncE2eeEl = document.getElementById("sync-e2ee");
const btnSyncBackend = document.getElementById("btn-sync-backend");
const syncMetaEl = document.getElementById("sync-meta");
const syncFeedbackEl = document.getElementById("sync-feedback");
const tabActions = document.getElementById("tab-actions");
const tabHostEl = document.getElementById("tab-host");
const chkActiveCat = document.getElementById("chk-active-cat");
const btnBlockSite = document.getElementById("btn-block-site");
const btnBlockPath = document.getElementById("btn-block-path");
const actionFeedback = document.getElementById("action-feedback");
const pairingSection = document.getElementById("pairing-section");
const pairInput = document.getElementById("pair-input");
const btnPair = document.getElementById("btn-pair");
const btnSync = document.getElementById("btn-sync");
const pairFeedback = document.getElementById("pair-feedback");

let currentHost = null;
let currentPathPattern = null;
let isConnected = false;

function sendMsg(msg) {
  return new Promise((resolve) => {
    api.runtime.sendMessage(msg, (resp) => resolve(resp || { ok: false }));
  });
}

function formatSyncMode(mode) {
  switch (mode) {
    case "http_server":
      return "Servidor propio";
    case "folder":
      return "Carpeta";
    case "p2p":
      return "P2P directo";
    default:
      return "Desactivada";
  }
}

function formatRelativeTime(tsMs, nowMs) {
  if (!tsMs) return "Nunca";
  const diffSec = Math.max(0, Math.floor((nowMs - tsMs) / 1000));
  if (diffSec < 10) return "Hace unos segundos";
  if (diffSec < 60) return `Hace ${diffSec} s`;
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `Hace ${diffMin} min`;
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return `Hace ${diffHours} h`;
  return `Hace ${Math.floor(diffHours / 24)} d`;
}

function renderTelemetry(st, connected) {
  if (!connected || !st) {
    telemetrySection.hidden = true;
    return;
  }
  telemetrySection.hidden = false;

  const today = st.today;
  if (today) {
    const done = today.completed_focus_sessions ?? 0;
    const goal = today.daily_goal_sessions || 8;
    const mins = today.total_focus_mins ?? 0;
    todaySummaryEl.textContent = `${done}/${goal} sesiones · ${mins} min`;
    const pct = goal > 0 ? Math.min(100, Math.round((done / goal) * 100)) : 0;
    todayProgressEl.style.width = `${pct}%`;
  } else {
    todaySummaryEl.textContent = "Hoy";
    todayProgressEl.style.width = "0%";
  }

  const rulesCount = st.blocked_rules_count ?? 0;
  rulesCountEl.textContent = `${rulesCount} ${rulesCount === 1 ? "regla" : "reglas"}`;

  const sync = st.sync;
  if (!sync) {
    syncDotEl.className = "status-dot dot-off";
    syncLabelEl.textContent = "Sync no disponible";
    syncE2eeEl.hidden = true;
    btnSyncBackend.hidden = true;
    syncMetaEl.textContent = "";
    return;
  }

  syncE2eeEl.hidden = !sync.e2ee_enabled;
  btnSyncBackend.hidden = sync.mode === "disabled";
  btnSyncBackend.disabled = Boolean(sync.syncing);

  const nowMs = st.server_time_ms || Date.now();
  const modeLabel = formatSyncMode(sync.mode);

  if (sync.mode === "disabled") {
    syncDotEl.className = "status-dot dot-idle";
    syncLabelEl.textContent = "Sync desactivada";
    syncMetaEl.textContent = "Configura Carpeta, Servidor o P2P en Ajustes.";
  } else if (sync.syncing) {
    syncDotEl.className = "status-dot dot-warn";
    syncLabelEl.textContent = "Sincronizando...";
    syncMetaEl.textContent = `${modeLabel} · ${sync.device_name}`;
  } else if (sync.last_error) {
    syncDotEl.className = "status-dot dot-off";
    syncLabelEl.textContent = "Error de sincronización";
    syncMetaEl.textContent = `${modeLabel} · ${sync.last_error}`;
  } else if (sync.pending_outbox_count > 0) {
    syncDotEl.className = "status-dot dot-warn";
    syncLabelEl.textContent = `${sync.pending_outbox_count} pendientes`;
    syncMetaEl.textContent = `${modeLabel} · Última: ${formatRelativeTime(sync.last_sync_at_ms, nowMs)}`;
  } else {
    syncDotEl.className = "status-dot dot-ok";
    syncLabelEl.textContent = "Al día";
    syncMetaEl.textContent = `${modeLabel} · Última: ${formatRelativeTime(sync.last_sync_at_ms, nowMs)}`;
  }
}

function renderStatus(resp) {
  const connected = Boolean(resp?.connected);
  isConnected = connected;
  connDot.className = `status-dot ${connected ? "dot-ok" : "dot-off"}`;
  connLabel.textContent = connected
    ? "Conectado"
    : resp?.lastError || "Sin conexión";
  pairingSection.hidden = connected;
  tabActions.hidden = !connected || !currentHost;

  const st = resp?.state;
  renderTelemetry(st, connected);
  if (!connected || !st) {
    sessionPhase.textContent = "Bloqueo desactivado";
    sessionTimer.textContent = "--:--";
    sessionIntention.textContent =
      "Pomodorum Desktop no está abierto; el acceso web está libre.";
    return;
  }

  if (st.active) {
    sessionPhase.textContent = "Focus activo";
    sessionTimer.textContent = st.formatted_remaining || "00:00";
    sessionIntention.textContent = st.intention?.trim() || "Sesión de enfoque en curso";
  } else {
    sessionPhase.textContent = st.phase === "paused" ? "En pausa" : "En reposo";
    sessionTimer.textContent = st.formatted_remaining || "00:00";
    sessionIntention.textContent =
      "Inicia una sesión con el bloqueador activado para proteger tu atención.";
  }
}

async function detectActiveTab() {
  try {
    const tabs = await api.tabs.query({ active: true, currentWindow: true });
    const tab = tabs?.[0];
    if (!tab?.url) return;
    const parsed = new URL(tab.url);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return;
    const host = normalizeHost(parsed.hostname);
    if (!host) return;

    currentHost = host;
    tabHostEl.textContent = host;
    tabActions.hidden = !isConnected;

    const cleanPath = trimTrailingChar(parsed.pathname, "/");
    if (cleanPath && cleanPath !== "/") {
      currentPathPattern = `${host}${cleanPath.toLowerCase()}`;
      btnBlockPath.textContent = `Bloquear ruta ${cleanPath}`;
      btnBlockPath.hidden = false;
    }
  } catch {
    // Ignore non-web tabs
  }
}

async function blockPattern(pattern) {
  actionFeedback.hidden = true;
  const resp = await sendMsg({
    type: "QUICK_BLOCK",
    pattern,
    useActiveCategory: chkActiveCat.checked,
  });
  actionFeedback.hidden = false;
  if (resp?.ok) {
    actionFeedback.textContent = `Regla guardada: ${pattern}`;
    actionFeedback.style.color = "#3da68a";
    renderStatus({ connected: true, state: resp.state });
  } else {
    actionFeedback.textContent = resp?.error || "No se pudo guardar la regla";
    actionFeedback.style.color = "#ff8e8e";
  }
}

btnBlockSite.addEventListener("click", () => {
  if (currentHost) void blockPattern(currentHost);
});

btnBlockPath.addEventListener("click", () => {
  if (currentPathPattern) void blockPattern(currentPathPattern);
});

btnPair.addEventListener("click", async () => {
  pairFeedback.hidden = true;
  const resp = await sendMsg({
    type: "SAVE_PAIRING",
    pairUri: pairInput.value,
  });
  pairFeedback.hidden = false;
  if (resp?.ok) {
    pairInput.value = "";
    pairFeedback.textContent = resp.connected
      ? "Emparejado y conectado con Pomodorum Desktop."
      : "Código guardado; abre Pomodorum Desktop para sincronizar.";
    pairFeedback.style.color = "#3da68a";
    renderStatus(resp);
  } else {
    pairFeedback.textContent = resp?.error || "Código inválido.";
    pairFeedback.style.color = "#ff8e8e";
  }
});

btnSync.addEventListener("click", async () => {
  const resp = await sendMsg({ type: "SYNC_NOW" });
  renderStatus(resp);
});

btnSyncBackend.addEventListener("click", async () => {
  syncFeedbackEl.hidden = true;
  btnSyncBackend.disabled = true;
  const resp = await sendMsg({ type: "SYNC_BACKEND_NOW" });
  btnSyncBackend.disabled = false;
  syncFeedbackEl.hidden = false;
  if (resp?.ok) {
    const pushed = resp.report?.pushed_ops ?? 0;
    const applied = resp.report?.applied ?? 0;
    syncFeedbackEl.textContent = `Sincronizado (↑${pushed} ↓${applied})`;
    syncFeedbackEl.style.color = "#3da68a";
    renderStatus({ connected: true, state: resp.state });
  } else {
    syncFeedbackEl.textContent = resp?.error || "No se pudo sincronizar";
    syncFeedbackEl.style.color = "#ff8e8e";
  }
});

void Promise.all([
  sendMsg({ type: "SYNC_NOW" }).then(renderStatus),
  detectActiveTab(),
]);

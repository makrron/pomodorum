import { evaluateUrl, formatRemaining } from "./matcher.js";

const api = globalThis.browser ?? globalThis.chrome;
const params = new URLSearchParams(window.location.search);
const targetUrl = params.get("url") || "";
const blockedHost = params.get("host") || "";
const blockedRule = params.get("rule") || blockedHost || "regla activa";

const modePillEl = document.getElementById("mode-pill");
const timerEl = document.getElementById("timer-readout");
const intentionEl = document.getElementById("intention-title");
const categoryEl = document.getElementById("category-line");
const ruleEl = document.getElementById("blocked-rule");
const urlEl = document.getElementById("blocked-url");
const btnReturn = document.getElementById("btn-return-focus");

ruleEl.textContent = blockedRule;
urlEl.textContent = targetUrl;

let latestState = null;
let syncedAtMs = Date.now();

function sendMsg(msg) {
  return new Promise((resolve) => {
    api.runtime.sendMessage(msg, (resp) => resolve(resp || { ok: false }));
  });
}

function renderState(state, connected) {
  latestState = state;
  syncedAtMs = Date.now();

  if (!connected || !state || !state.active) {
    if (targetUrl && (targetUrl.startsWith("http://") || targetUrl.startsWith("https://"))) {
      window.location.replace(targetUrl);
      return;
    }
    modePillEl.textContent = !connected || !state ? "Sin conexión" : "Sesión finalizada";
    timerEl.textContent = "00:00";
    return;
  }

  if (targetUrl) {
    const check = evaluateUrl(targetUrl, state);
    if (!check.blocked) {
      window.location.replace(targetUrl);
      return;
    }
  }

  modePillEl.textContent = "Focus activo";
  intentionEl.textContent = state.intention?.trim() || "Sesión de enfoque profundo";
  categoryEl.textContent = state.category_name
    ? `Categoría: ${state.category_name}`
    : "Perfil global";
  updateCountdown();
}

function updateCountdown() {
  if (!latestState || !latestState.active) return;
  const elapsed = Math.max(0, Date.now() - syncedAtMs);
  const rem = Math.max(0, (latestState.remaining_ms || 0) - elapsed);
  timerEl.textContent = formatRemaining(rem);
}

async function refresh() {
  const resp = await sendMsg({ type: "GET_BRIDGE_STATUS" });
  renderState(resp?.state ?? null, Boolean(resp?.connected));
}

btnReturn.addEventListener("click", async () => {
  await sendMsg({ type: "FOCUS_POMODORUM" });
  if (window.history.length > 1) {
    window.history.back();
  }
});

void refresh();
setInterval(() => {
  updateCountdown();
}, 1000);
setInterval(() => {
  void sendMsg({ type: "SYNC_NOW" }).then((r) => {
    renderState(r?.state ?? null, Boolean(r?.connected));
  });
}, 2500);

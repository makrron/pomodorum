/**
 * Pure URL matching and pairing helpers for Pomodorum Focus Shield (MV3).
 * Zero browser globals so it runs identically in Chromium/Firefox and Vitest.
 */

/**
 * Removes all consecutive trailing occurrences of a single character in O(n) time
 * without regular-expression backtracking.
 *
 * @param {string} value
 * @param {string} char
 * @returns {string}
 */
export function trimTrailingChar(value, char) {
  const str = String(value || "");
  if (!char || str.length === 0) return str;
  const code = char.charCodeAt(0);
  let end = str.length;
  while (end > 0 && str.charCodeAt(end - 1) === code) {
    end -= 1;
  }
  return end === str.length ? str : str.slice(0, end);
}

/**
 * @param {string} raw
 * @returns {{ port: number, token: string } | null}
 */
export function parsePairUri(raw) {
  const trimmed = String(raw || "").trim();
  if (!trimmed) return null;
  if (!trimmed.toLowerCase().startsWith("pomodorum-ext://")) {
    return null;
  }
  const rest = trimmed.slice("pomodorum-ext://".length);
  const [authority, query = ""] = rest.split("?");
  const [host, portStr] = authority.split(":");
  if (host !== "127.0.0.1") {
    return null;
  }
  const port = Number(portStr);
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    return null;
  }
  const params = new URLSearchParams(query);
  const token = (params.get("token") || "").trim();
  if (!token || token.length < 16) {
    return null;
  }
  return { port, token };
}

/**
 * @param {string} pattern
 * @returns {string | null}
 */
export function normalizeHost(pattern) {
  let host = String(pattern || "").trim().toLowerCase();
  if (host.startsWith("https://")) host = host.slice(8);
  else if (host.startsWith("http://")) host = host.slice(7);
  host = host.split(/[/?#]/)[0].trim();
  host = host.split(":")[0];
  if (host.startsWith("*.")) host = host.slice(2);
  host = trimTrailingChar(host, ".");
  if (
    !host ||
    !host.includes(".") ||
    host.length > 253 ||
    /[^a-z0-9.-]/.test(host)
  ) {
    return null;
  }
  if (host === "localhost" || host === "127.0.0.1" || host.endsWith(".local")) {
    return null;
  }
  return host;
}

/**
 * @param {string} urlHost
 * @param {string} ruleHost
 * @returns {boolean}
 */
function hostMatches(urlHost, ruleHost) {
  if (urlHost === ruleHost || urlHost.endsWith(`.${ruleHost}`)) {
    return true;
  }
  if (ruleHost.startsWith("www.")) {
    return urlHost === ruleHost.slice(4);
  }
  return false;
}

/**
 * @param {string} urlPath
 * @param {string | null | undefined} prefix
 * @returns {boolean}
 */
function pathMatches(urlPath, prefix) {
  if (!prefix) return true;
  return urlPath === prefix || urlPath.startsWith(`${prefix}/`);
}

/**
 * @param {string} urlString
 * @param {{ active?: boolean, rules?: Array<{ host: string, path_prefix?: string | null, allow?: boolean }> } | null | undefined} state
 * @returns {{ blocked: boolean, matchedRule: { host: string, path_prefix?: string | null, allow?: boolean } | null, host: string | null }}
 */
export function evaluateUrl(urlString, state) {
  if (!state || !state.active) {
    return { blocked: false, matchedRule: null, host: null };
  }

  let parsed;
  try {
    parsed = new URL(urlString);
  } catch {
    return { blocked: false, matchedRule: null, host: null };
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return { blocked: false, matchedRule: null, host: null };
  }

  const host = trimTrailingChar(parsed.hostname.toLowerCase(), ".");
  if (
    !host ||
    host === "localhost" ||
    host === "127.0.0.1" ||
    host.endsWith(".local")
  ) {
    return { blocked: false, matchedRule: null, host };
  }

  const trimmedPath = trimTrailingChar(parsed.pathname.toLowerCase(), "/");
  const urlPath = trimmedPath || "/";

  const rules = Array.isArray(state.rules) ? state.rules : [];

  const allowRule = rules.find(
    (r) =>
      r &&
      r.allow === true &&
      hostMatches(host, r.host.toLowerCase()) &&
      pathMatches(urlPath, r.path_prefix ? r.path_prefix.toLowerCase() : null),
  );
  if (allowRule) {
    return { blocked: false, matchedRule: allowRule, host };
  }

  const blockRule = rules.find(
    (r) =>
      r &&
      !r.allow &&
      hostMatches(host, r.host.toLowerCase()) &&
      pathMatches(urlPath, r.path_prefix ? r.path_prefix.toLowerCase() : null),
  );
  if (blockRule) {
    return { blocked: true, matchedRule: blockRule, host };
  }

  return { blocked: false, matchedRule: null, host };
}

/**
 * @param {number} ms
 * @returns {string}
 */
export function formatRemaining(ms) {
  const totalSecs = Math.max(0, Math.ceil((ms || 0) / 1000));
  const mins = Math.floor(totalSecs / 60);
  const secs = totalSecs % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

/**
 * @param {{ host: string, path_prefix?: string | null, allow?: boolean } | null | undefined} rule
 * @returns {string}
 */
export function formatRuleLabel(rule) {
  if (!rule) return "";
  const prefix = rule.allow ? "!" : "";
  const path = rule.path_prefix || "";
  return `${prefix}${rule.host}${path}`;
}

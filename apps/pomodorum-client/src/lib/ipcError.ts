const ENGLISH_DOMAIN_ERROR_MAP: ReadonlyArray<readonly [string, string]> = [
  [
    "no se puede restaurar una copia de seguridad mientras hay una sesión activa",
    "Cannot restore a backup while a session is active.",
  ],
  [
    "no se puede modificar el horario de la sesión actualmente activa",
    "Cannot edit the schedule of the currently active session.",
  ],
];

function localizeDomainMessage(raw: string): string {
  const isEnglish =
    typeof document !== "undefined" &&
    document.documentElement.lang.toLowerCase().startsWith("en");
  if (!isEnglish) {
    return raw;
  }
  const lower = raw.toLowerCase();
  for (const [esNeedle, enText] of ENGLISH_DOMAIN_ERROR_MAP) {
    if (lower.includes(esNeedle)) {
      return enText;
    }
  }
  return raw;
}

/**
 * Extrae un mensaje legible desde cualquier error devuelto por Tauri IPC
 * (incluidos objetos planos `{ message: string }` de `IpcError`) o JS.
 */
export function formatIpcError(err: unknown): string {
  if (err instanceof Error && err.message.trim().length > 0) {
    return localizeDomainMessage(err.message);
  }
  if (typeof err === "string" && err.trim().length > 0) {
    return localizeDomainMessage(err);
  }
  if (typeof err === "object" && err !== null) {
    if ("message" in err) {
      const msg = (err as { message?: unknown }).message;
      if (typeof msg === "string" && msg.trim().length > 0) {
        return localizeDomainMessage(msg);
      }
    }
    if ("error" in err) {
      const msg = (err as { error?: unknown }).error;
      if (typeof msg === "string" && msg.trim().length > 0) {
        return localizeDomainMessage(msg);
      }
    }
    try {
      const serialized = JSON.stringify(err);
      if (serialized && serialized !== "{}" && serialized !== "[]") {
        return serialized;
      }
    } catch {
      // Ignorar errores de serialización circular
    }
  }
  const text = String(err);
  return text && text !== "[object Object]" ? text : "Error desconocido";
}

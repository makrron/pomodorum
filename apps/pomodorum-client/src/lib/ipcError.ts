/**
 * Extrae un mensaje legible desde cualquier error devuelto por Tauri IPC
 * (incluidos objetos planos `{ message: string }` de `IpcError`) o JS.
 */
export function formatIpcError(err: unknown): string {
  if (err instanceof Error && err.message.trim().length > 0) {
    return err.message;
  }
  if (typeof err === "string" && err.trim().length > 0) {
    return err;
  }
  if (typeof err === "object" && err !== null) {
    if ("message" in err) {
      const msg = (err as { message?: unknown }).message;
      if (typeof msg === "string" && msg.trim().length > 0) {
        return msg;
      }
    }
    if ("error" in err) {
      const msg = (err as { error?: unknown }).error;
      if (typeof msg === "string" && msg.trim().length > 0) {
        return msg;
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

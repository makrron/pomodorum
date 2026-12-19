import { formatIpcError } from "./ipcError";

/**
 * Detecta si la UI se está ejecutando servida por `pomodorum-web`.
 * Se apoya en la meta tag inyectada en runtime por el servidor Axum
 * (o en `window.__POMODORUM_WEB__` para tests/embebido).
 */
export function isWebServerRuntime(): boolean {
  if (typeof window === "undefined" || typeof document === "undefined") {
    return false;
  }
  if ("__TAURI_INTERNALS__" in (window as unknown as Record<string, unknown>)) {
    return false;
  }
  const winFlag = (window as unknown as { __POMODORUM_WEB__?: unknown })
    .__POMODORUM_WEB__;
  if (winFlag === true) {
    return true;
  }
  return (
    document.querySelector('meta[name="pomodorum-runtime"][content="web"]') !==
    null
  );
}

/**
 * Invoca un comando del contrato IPC contra `POST /api/v1/invoke/{command}`.
 */
export async function webInvoke<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  const response = await fetch(
    `/api/v1/invoke/${encodeURIComponent(command)}`,
    {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
      },
      body: JSON.stringify(args ?? {}),
    },
  );

  if (!response.ok) {
    let parsed: unknown = null;
    try {
      parsed = await response.json();
    } catch {
      parsed = await response.text().catch(() => null);
    }
    const msg =
      parsed !== null
        ? formatIpcError(parsed)
        : `HTTP ${response.status} ${response.statusText}`;
    throw new Error(msg);
  }

  if (response.status === 204) {
    return undefined as T;
  }

  const text = await response.text();
  if (!text) {
    return undefined as T;
  }
  return JSON.parse(text) as T;
}

type EventCallback = (payload: unknown) => void;

/**
 * Bus singleton sobre un único `EventSource("/api/v1/events")` compartido
 * entre todas las suscripciones activas del frontend web.
 */
export class WebEventBus {
  private source: EventSource | null = null;
  private listeners = new Map<string, Set<EventCallback>>();
  private boundEvents = new Set<string>();
  private subscriberCount = 0;

  subscribe<T>(eventName: string, cb: (payload: T) => void): () => void {
    let set = this.listeners.get(eventName);
    if (!set) {
      set = new Set();
      this.listeners.set(eventName, set);
    }
    const wrapped: EventCallback = (payload) => cb(payload as T);
    set.add(wrapped);
    this.subscriberCount += 1;

    this.ensureConnected();
    this.ensureEventBound(eventName);

    let active = true;
    return () => {
      if (!active) return;
      active = false;
      const current = this.listeners.get(eventName);
      if (current) {
        current.delete(wrapped);
        if (current.size === 0) {
          this.listeners.delete(eventName);
        }
      }
      this.subscriberCount = Math.max(0, this.subscriberCount - 1);
      if (this.subscriberCount === 0 && this.source) {
        this.source.close();
        this.source = null;
        this.boundEvents.clear();
      }
    };
  }

  private ensureConnected(): void {
    if (this.source || typeof EventSource === "undefined") {
      return;
    }
    this.source = new EventSource("/api/v1/events");
    this.boundEvents.clear();
    for (const eventName of this.listeners.keys()) {
      this.ensureEventBound(eventName);
    }
  }

  private ensureEventBound(eventName: string): void {
    if (!this.source || this.boundEvents.has(eventName)) {
      return;
    }
    this.boundEvents.add(eventName);
    this.source.addEventListener(eventName, (ev: Event) => {
      const msg = ev as MessageEvent<string>;
      let payload: unknown = null;
      if (typeof msg.data === "string" && msg.data.length > 0) {
        try {
          payload = JSON.parse(msg.data);
        } catch {
          payload = msg.data;
        }
      }
      const cbs = this.listeners.get(eventName);
      if (!cbs) return;
      for (const fn of Array.from(cbs)) {
        fn(payload);
      }
    });
  }
}

export const webEventBus = new WebEventBus();

export async function webListen<T>(
  eventName: string,
  cb: (payload: T) => void,
): Promise<() => void> {
  return webEventBus.subscribe<T>(eventName, cb);
}

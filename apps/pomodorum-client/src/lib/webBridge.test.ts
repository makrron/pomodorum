import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { WebEventBus, isWebServerRuntime, webInvoke } from "./webBridge";

describe("webBridge", () => {
  beforeEach(() => {
    document.head.innerHTML = "";
    delete (window as unknown as Record<string, unknown>).__POMODORUM_WEB__;
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("detecta runtime web únicamente cuando existe meta tag o flag y no es Tauri", () => {
    expect(isWebServerRuntime()).toBe(false);

    const meta = document.createElement("meta");
    meta.setAttribute("name", "pomodorum-runtime");
    meta.setAttribute("content", "web");
    document.head.appendChild(meta);
    expect(isWebServerRuntime()).toBe(true);

    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    expect(isWebServerRuntime()).toBe(false);
  });

  it("webInvoke envía POST JSON y propaga errores del servidor", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        new Response(JSON.stringify({ phase: "idle" }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        }),
      )
      .mockResolvedValueOnce(
        new Response(JSON.stringify({ message: "No autorizado" }), {
          status: 401,
          headers: { "Content-Type": "application/json" },
        }),
      );
    vi.stubGlobal("fetch", fetchMock);

    const res = await webInvoke<{ phase: string }>("get_timer_snapshot");
    expect(res).toEqual({ phase: "idle" });
    expect(fetchMock).toHaveBeenCalledWith(
      "/api/v1/invoke/get_timer_snapshot",
      expect.objectContaining({
        method: "POST",
      }),
    );

    await expect(webInvoke("pause_session")).rejects.toThrow("No autorizado");
  });

  it("WebEventBus comparte EventSource, despacha eventos y cierra al desuscribir", () => {
    const listeners = new Map<string, Array<(ev: MessageEvent<string>) => void>>();
    const closeSpy = vi.fn();
    class MockEventSource {
      constructor(public url: string) {}
      addEventListener(type: string, cb: (ev: MessageEvent<string>) => void) {
        const list = listeners.get(type) ?? [];
        list.push(cb);
        listeners.set(type, list);
      }
      close() {
        closeSpy();
      }
    }
    vi.stubGlobal("EventSource", MockEventSource);

    const bus = new WebEventBus();
    const received: unknown[] = [];
    const unsub = bus.subscribe("timer:state", (p) => received.push(p));

    const handlers = listeners.get("timer:state") ?? [];
    expect(handlers).toHaveLength(1);
    handlers[0]({ data: JSON.stringify({ phase: "focusing" }) } as MessageEvent<string>);
    expect(received).toEqual([{ phase: "focusing" }]);

    unsub();
    expect(closeSpy).toHaveBeenCalledTimes(1);
  });
});

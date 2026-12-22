import { render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { App } from "./App";
import { usePomodorumStore } from "./store/usePomodorumStore";

describe("App initialization lifecycle", () => {
  const originalInitialize = usePomodorumStore.getState().initialize;

  beforeEach(() => {
    usePomodorumStore.setState({
      initialized: true,
      error: null,
      recoveryNotice: null,
      activeView: "focus",
      categoriesModalOpen: false,
      quickCaptureOpen: false,
      commandPaletteOpen: false,
      importPlanModalOpen: false,
      darkMode: true,
    });
  });

  afterEach(() => {
    usePomodorumStore.setState({ initialize: originalInitialize });
    vi.restoreAllMocks();
  });

  it("initializes the store and cleans up listener on unmount", async () => {
    const unlisten = vi.fn();
    const initSpy = vi.fn().mockResolvedValue(unlisten);
    usePomodorumStore.setState({ initialize: initSpy });

    const { unmount } = render(<App />);

    await waitFor(() => {
      expect(initSpy).toHaveBeenCalledWith(undefined, {
        enableAudio: true,
        lightweight: false,
      });
    });

    unmount();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it("cleans up late initialization resolution after unmount and handles rejections", async () => {
    const unlisten = vi.fn();
    let resolveLate: ((fn: () => void) => void) | undefined;
    const latePromise = new Promise<() => void>((resolve) => {
      resolveLate = resolve;
    });
    usePomodorumStore.setState({
      initialize: vi.fn().mockReturnValue(latePromise),
    });

    const { unmount } = render(<App />);
    unmount();
    resolveLate?.(unlisten);

    await waitFor(() => {
      expect(unlisten).toHaveBeenCalledTimes(1);
    });

    const errSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    usePomodorumStore.setState({
      initialize: vi.fn().mockRejectedValue(new Error("init boom")),
    });

    const view2 = render(<App />);
    await waitFor(() => {
      expect(errSpy).toHaveBeenCalledWith(
        "Failed to initialize Pomodorum store",
        expect.any(Error),
      );
    });
    view2.unmount();
  });
});

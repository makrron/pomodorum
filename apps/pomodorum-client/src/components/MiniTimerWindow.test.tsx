import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { MiniTimerWindow } from "./MiniTimerWindow";
import { createPomodorumApi } from "../lib/ipc";
import type { TimerSnapshot } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";

const IDLE_SNAPSHOT: TimerSnapshot = {
  phase: "idle",
  session_id: null,
  category_id: null,
  intention: "",
  notes: "",
  remaining_ms: 0,
  overtime_ms: 0,
  planned_duration_ms: 0,
  started_at_utc_ms: null,
  formatted_remaining: "00:00",
  suggested_break: null,
  active_break_kind: null,
  completed_focus_count: 0,
};

describe("MiniTimerWindow", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      darkMode: true,
      selectedDurationMins: 25,
      selectedCategoryId: null,
      categories: [],
      snapshot: { ...IDLE_SNAPSHOT },
    });
  });

  it("renders selected duration in idle and starts focus on click", () => {
    const startSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ startFocus: startSpy });

    render(<MiniTimerWindow />);
    expect(screen.getByText("25:00")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "INICIAR SESIÓN" }));
    expect(startSpy).toHaveBeenCalledWith(false);
  });

  it("pauses during focusing and shows +prefix during focus overflow", () => {
    const pauseSpy = vi.fn().mockResolvedValue(undefined);
    const expandSpy = vi.fn().mockResolvedValue(undefined);
    const closeSpy = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      pause: pauseSpy,
      focusMainWindow: expandSpy,
      toggleMiniTimer: closeSpy,
      snapshot: {
        ...IDLE_SNAPSHOT,
        phase: "focusing",
        intention: "Deep Rust",
        formatted_remaining: "18:42",
        remaining_ms: 1_122_000,
        planned_duration_ms: 1_500_000,
      },
    });

    const { rerender } = render(<MiniTimerWindow inAppFloating />);
    expect(screen.getByText("18:42")).toBeInTheDocument();
    expect(screen.getByText("Deep Rust")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Pausar" }));
    expect(pauseSpy).toHaveBeenCalled();

    fireEvent.click(
      screen.getByRole("button", { name: "Expandir ventana principal" }),
    );
    expect(expandSpy).toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Cerrar" }));
    expect(closeSpy).toHaveBeenCalled();

    act(() => {
      usePomodorumStore.setState({
        snapshot: {
          ...IDLE_SNAPSHOT,
          phase: "focus_overflow",
          intention: "Deep Rust",
          formatted_remaining: "02:15",
        },
      });
    });
    rerender(<MiniTimerWindow inAppFloating />);
    expect(screen.getByText("+02:15")).toBeInTheDocument();
  });

  it("lightweight initialize syncs snapshot and preferences without invoking platformCapabilities", async () => {
    const api = createPomodorumApi();
    const capSpy = vi.spyOn(api, "platformCapabilities");

    const unlisten = await usePomodorumStore
      .getState()
      .initialize(api, { enableAudio: false, lightweight: true });

    expect(capSpy).not.toHaveBeenCalled();
    expect(usePomodorumStore.getState().initialized).toBe(true);
    expect(usePomodorumStore.getState().audioEnabled).toBe(false);

    render(<MiniTimerWindow />);
    expect(screen.getByText(/\d{2}:\d{2}/)).toBeInTheDocument();
    unlisten();
  });
});

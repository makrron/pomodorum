import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AnalyticsView } from "./AnalyticsView";
import { FocusSplitView } from "./FocusSplitView";
import type { Preferences } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";

const BASE_PREFS: Preferences = {
  focus_duration_mins: 25,
  short_break_mins: 5,
  long_break_mins: 15,
  sessions_before_long_break: 4,
  daily_goal_sessions: 8,
  snap_interval_mins: 5,
  breathing_enabled: true,
  breathing_duration_secs: 10,
  overflow_enabled: true,
  auto_start_break: false,
  ask_for_reflection: true,
  ending_soon_enabled: true,
  ending_soon_mins: 2,
  presence_interval_mins: 10,
  sound_enabled: true,
  sound_volume: 70,
  background_sound: "none",
  theme: "dark",
  language: "es",
  calendar_auto_export_focus: false,
  calendar_export_include_notes: true,
  calendar_export_include_breaks: false,
  calendar_refresh_interval_mins: 10,
  updated_at_ms: 0,
};

describe("Session UI Replication", () => {
  beforeEach(() => {
    if (typeof globalThis.PointerEvent === "undefined") {
      globalThis.PointerEvent =
        MouseEvent as unknown as typeof globalThis.PointerEvent;
    }
    usePomodorumStore.setState({
      initialized: true,
      error: null,
      activeView: "focus",
      rightPaneMode: "calendar",
      categoriesModalOpen: false,
      dialMode: "focus",
      selectedCategoryId: "cat-1",
      selectedDurationMins: 25,
      selectedBreakMins: 5,
      intentionDraft: "",
      notesDraft: "",
      darkMode: true,
      preferences: { ...BASE_PREFS },
      categories: [
        {
          id: "cat-1",
          name: "Session",
          color_hex: "#DF4848",
          default_duration_mins: 25,
          sort_order: 0,
          created_at_ms: 0,
          updated_at_ms: 0,
          deleted_at_ms: null,
        },
      ],
      snapshot: {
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
        completed_focus_count: 1,
      },
      todaySummary: {
        completed_focus_sessions: 2,
        total_focus_ms: 3_000_000,
        abandoned_sessions: 0,
        focused_count: 2,
        neutral_count: 0,
        distracted_count: 0,
      },
      recentIntentions: [
        {
          intention: "Write article",
          category_id: "cat-1",
          last_used_at_ms: 1000,
        },
      ],
      calendarSessions: [],
      recentNotesSessions: [],
      analyticsReport: {
        total_focus_ms: 3_600_000,
        total_break_ms: 300_000,
        completed_focus_sessions: 2,
        avg_focus_per_day_ms: 3_600_000,
        most_focused_slot: "Morning",
        focused_count: 2,
        neutral_count: 0,
        distracted_count: 0,
        daily_buckets: [],
        category_breakdown: [],
        sessions: [],
      },
    });
  });

  it("renders Session dial, tabular counter, daily goal dots, and starts focus", () => {
    const startSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ startFocus: startSpy });

    render(<FocusSplitView />);

    const timer = screen.getByTestId("timer-display");
    expect(timer).toHaveTextContent("25:00");
    expect(timer).toHaveClass("tabular-nums");
    expect(screen.getByText("0H 50MIN ENFOQUE")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "INICIAR SESIÓN" }));
    expect(startSpy).toHaveBeenCalledWith(false);
  });

  it("supports keyboard navigation and quick presets on SessionDial", () => {
    render(<FocusSplitView />);

    const slider = screen.getByRole("slider", {
      name: "Selector de duración del temporizador",
    });
    fireEvent.keyDown(slider, { key: "ArrowUp" });
    expect(screen.getByTestId("timer-display")).toHaveTextContent("30:00");

    fireEvent.click(screen.getByRole("button", { name: "50m" }));
    expect(screen.getByTestId("timer-display")).toHaveTextContent("50:00");
  });

  it("switches to break CTA when dialMode is break", () => {
    const breakSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ dialMode: "break", startBreak: breakSpy });

    render(<FocusSplitView />);

    expect(screen.getByTestId("timer-display")).toHaveTextContent("05:00");
    fireEvent.click(screen.getByRole("button", { name: "INICIAR DESCANSO" }));
    expect(breakSpy).toHaveBeenCalledWith(5);
  });

  it("shows overflow controls, Finish/Abandon popover, and dismisses with Escape", () => {
    usePomodorumStore.setState({
      snapshot: {
        phase: "focus_overflow",
        session_id: "s-1",
        category_id: "cat-1",
        intention: "Research Pomodoro",
        notes: "",
        remaining_ms: 0,
        overtime_ms: 12_000,
        planned_duration_ms: 1_500_000,
        started_at_utc_ms: Date.now() - 1_512_000,
        formatted_remaining: "00:12",
        suggested_break: "short",
        active_break_kind: null,
        completed_focus_count: 2,
      },
    });

    render(<FocusSplitView />);
    expect(screen.getByTestId("timer-display")).toHaveTextContent("+00:12");

    fireEvent.click(
      screen.getByRole("button", { name: "Finalizar o abandonar sesión" }),
    );
    expect(screen.getByText("Finalizar sesión")).toBeInTheDocument();
    expect(screen.getByText("Abandonar sesión")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByText("Finalizar sesión")).not.toBeInTheDocument();
  });

  it("renders AnalyticsView KPIs and mood counters in English when language is en", async () => {
    const loadSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      preferences: { ...BASE_PREFS, language: "en" },
      loadAnalyticsRange: loadSpy,
    });

    render(<AnalyticsView />);
    await waitFor(() => expect(loadSpy).toHaveBeenCalled());
    expect(screen.getByText("TOTAL FOCUS")).toBeInTheDocument();
    expect(screen.getByText("Morning")).toBeInTheDocument();
    expect(screen.getByText("Focused ↑")).toBeInTheDocument();
  });

  it("keeps focus mode and adds minutes when dragging clockwise past 50m", () => {
    usePomodorumStore.setState({ selectedDurationMins: 45, dialMode: "focus" });
    render(<FocusSplitView />);

    const slider = screen.getByRole("slider", {
      name: "Selector de duración del temporizador",
    });
    vi.spyOn(slider, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 200,
      height: 200,
      right: 200,
      bottom: 200,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });

    const pointAt = (deg: number) => {
      const rad = (deg * Math.PI) / 180;
      return {
        clientX: 100 + 80 * Math.sin(rad),
        clientY: 100 - 80 * Math.cos(rad),
      };
    };

    // 45m = 270° -> 50m (300°) -> 55m (330°) -> 60m (0°) -> 65m (30°)
    fireEvent.pointerDown(slider, { pointerId: 1, ...pointAt(270) });
    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(300) });
    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(330) });
    expect(usePomodorumStore.getState().dialMode).toBe("focus");
    expect(screen.getByTestId("timer-display")).toHaveTextContent("55:00");

    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(0) });
    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(30) });
    fireEvent.pointerUp(slider, { pointerId: 1 });

    expect(usePomodorumStore.getState().dialMode).toBe("focus");
    expect(screen.getByTestId("timer-display")).toHaveTextContent("65:00");
  });

  it("switches to break mode when dragging counter-clockwise across 12h and uses adaptive dial tokens", () => {
    usePomodorumStore.setState({ selectedDurationMins: 10, dialMode: "focus" });
    render(<FocusSplitView />);

    const slider = screen.getByRole("slider", {
      name: "Selector de duración del temporizador",
    });
    const lines = slider.querySelectorAll("line");
    expect(lines[0]).toHaveAttribute("stroke", "var(--dial-tick-major)");
    expect(lines[1]).toHaveAttribute("stroke", "var(--dial-tick)");

    vi.spyOn(slider, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      width: 200,
      height: 200,
      right: 200,
      bottom: 200,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });

    const pointAt = (deg: number) => {
      const rad = (deg * Math.PI) / 180;
      return {
        clientX: 100 + 80 * Math.sin(rad),
        clientY: 100 - 80 * Math.cos(rad),
      };
    };

    // 10m (60°) -> 5m (30°) -> 0° -> -5m (330°) -> -10m (300°)
    fireEvent.pointerDown(slider, { pointerId: 1, ...pointAt(60) });
    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(30) });
    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(0) });
    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(330) });
    fireEvent.pointerMove(slider, { pointerId: 1, ...pointAt(300) });
    fireEvent.pointerUp(slider, { pointerId: 1 });

    expect(usePomodorumStore.getState().dialMode).toBe("break");
    expect(screen.getByTestId("timer-display")).toHaveTextContent("10:00");
  });

  it("muestra píldora de sesión en vivo y banner de conflicto no destructivo", async () => {
    render(<FocusSplitView />);
    const prev = usePomodorumStore.getState().snapshot;
    act(() => {
      usePomodorumStore.setState({
        snapshot: {
          ...prev,
          phase: "focusing",
          session_id: "sess-live-1",
          intention: "Trabajo remoto",
          remaining_ms: 900_000,
          planned_duration_ms: 1_500_000,
          formatted_remaining: "15:00",
          live_source_device: "PC Casa",
        },
        liveSyncConflict: {
          remote_session_id: "sess-live-2",
          owner_device_name: "Portátil",
          phase: "Focusing",
          intention: "Otra tarea",
          remaining_ms: 1_200_000,
        },
      });
    });

    expect(screen.getByTestId("live-sync-pill")).toHaveTextContent("PC Casa");
    const banner = screen.getByTestId("live-sync-conflict-banner");
    expect(banner).toHaveTextContent("Portátil");

    fireEvent.click(screen.getByRole("button", { name: /Mantener local|Keep local/i }));
    await waitFor(() => {
      expect(usePomodorumStore.getState().liveSyncConflict).toBeNull();
    });
  });

  it("focuses the inline active intention input programmatically and submits updates", async () => {
    const updateDetailsSpy = vi.fn().mockResolvedValue(undefined);
    const prev = usePomodorumStore.getState().snapshot;
    usePomodorumStore.setState({
      updateActiveDetails: updateDetailsSpy,
      snapshot: {
        ...prev,
        phase: "focusing",
        session_id: "sess-edit-1",
        category_id: "cat-1",
        intention: "Borrador inicial",
        remaining_ms: 1_200_000,
        planned_duration_ms: 1_500_000,
        formatted_remaining: "20:00",
      },
    });

    render(<FocusSplitView />);
    fireEvent.click(
      screen.getByRole("button", { name: /Editar sesión|Edit session/i }),
    );

    const input = screen.getByDisplayValue("Borrador inicial");
    expect(document.activeElement).toBe(input);

    fireEvent.change(input, { target: { value: "Intención refinada" } });
    fireEvent.click(screen.getByRole("button", { name: "OK" }));

    expect(updateDetailsSpy).toHaveBeenCalledWith(
      "cat-1",
      "Intención refinada",
      null,
    );
  });

  it("shows Paused heading when paused and localized break title in English", () => {
    const prev = usePomodorumStore.getState().snapshot;
    usePomodorumStore.setState({
      preferences: { ...BASE_PREFS, language: "es" },
      snapshot: {
        ...prev,
        phase: "paused",
        session_id: "sess-paused-1",
        category_id: "cat-1",
        intention: "Deep focus",
        remaining_ms: 900_000,
        planned_duration_ms: 1_500_000,
        formatted_remaining: "15:00",
        active_break_kind: null,
      },
    });

    const { rerender } = render(<FocusSplitView />);
    expect(screen.getByText("En pausa")).toBeInTheDocument();
    expect(screen.queryByText("Enfocando")).not.toBeInTheDocument();

    usePomodorumStore.setState({
      preferences: { ...BASE_PREFS, language: "en" },
      snapshot: {
        ...prev,
        phase: "on_break",
        session_id: "brk-1",
        category_id: null,
        intention: "Descanso corto",
        remaining_ms: 300_000,
        planned_duration_ms: 300_000,
        formatted_remaining: "05:00",
        active_break_kind: "short",
      },
    });

    rerender(<FocusSplitView />);
    expect(screen.getByRole("heading", { name: "Short break" })).toBeInTheDocument();
  });
});

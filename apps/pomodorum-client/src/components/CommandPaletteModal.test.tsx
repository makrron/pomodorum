import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";

import { CommandPaletteModal } from "./CommandPaletteModal";
import { IdleDetectedBanner } from "./IdleDetectedBanner";
import { usePomodorumStore } from "../store/usePomodorumStore";

describe("CommandPaletteModal & IdleDetectedBanner (Phase 7C)", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      commandPaletteOpen: true,
      selectedAgendaDate: "2026-12-15",
      requestedRitualMode: null,
      pendingIdle: null,
      preferences: {
        focus_duration_mins: 25,
        short_break_mins: 5,
        long_break_mins: 15,
        sessions_before_long_break: 4,
        daily_goal_sessions: 8,
        snap_interval_mins: 5,
        breathing_enabled: false,
        breathing_duration_secs: 0,
        overflow_enabled: true,
        auto_start_break: false,
        ask_for_reflection: false,
        ending_soon_enabled: false,
        ending_soon_mins: 2,
        presence_interval_mins: 10,
        sound_enabled: false,
        sound_volume: 50,
        background_sound: "none",
        theme: "dark",
        language: "es",
        calendar_auto_export_focus: false,
        calendar_export_include_notes: true,
        calendar_export_include_breaks: false,
        calendar_refresh_interval_mins: 10,
        updated_at_ms: 0,
      },
      tasks: [
        {
          task: {
            id: "task-1",
            title: "Revisar arquitectura Rust",
            description: "",
            category_id: null,
            status: "todo",
            priority: "high",
            estimated_mins: 50,
            due_at_ms: null,
            pinned_for_date: null,
            sort_order: 0,
            completed_at_ms: null,
            created_at_ms: 1000,
            updated_at_ms: 1000,
            deleted_at_ms: null,
          },
          category_name: "Deep Work",
          category_color_hex: "#DF4848",
          actual_focus_ms: 0,
          session_count: 0,
        },
      ],
    });
  });

  it("captures agenda item inline using '+ text' prefix on Enter", async () => {
    const captureSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ captureAgendaItem: captureSpy });

    render(<CommandPaletteModal />);
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "+ Llamar al cliente" } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() =>
      expect(captureSpy).toHaveBeenCalledWith({
        agenda_date: "2026-12-15",
        raw_text: "Llamar al cliente",
        notes: "",
        kind: "task_draft",
      }),
    );
    expect(usePomodorumStore.getState().commandPaletteOpen).toBe(false);
  });

  it("searches and focuses a task and triggers daily ritual", async () => {
    const focusSpy = vi.fn();
    const ritualSpy = vi.fn();
    const viewSpy = vi.fn();
    usePomodorumStore.setState({
      focusOnTask: focusSpy,
      requestRitual: ritualSpy,
      setActiveView: viewSpy,
    });

    render(<CommandPaletteModal />);
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "arquitectura" } });
    fireEvent.click(
      screen.getByRole("option", { name: /Enfocar: Revisar arquitectura Rust/i }),
    );
    expect(focusSpy).toHaveBeenCalledTimes(1);

    act(() => {
      usePomodorumStore.setState({ commandPaletteOpen: true });
    });
    const input2 = await screen.findByRole("textbox");
    fireEvent.change(input2, { target: { value: "Ritual de Inicio" } });
    fireEvent.click(
      screen.getByRole("option", { name: /Ritual de Inicio del día/i }),
    );
    expect(ritualSpy).toHaveBeenCalledWith("startup");
    expect(viewSpy).toHaveBeenCalledWith("agenda");
  });

  it("prioritizes matching command over capture fallback when '+' prefix is omitted", async () => {
    const captureSpy = vi.fn().mockResolvedValue(undefined);
    const viewSpy = vi.fn();
    usePomodorumStore.setState({
      captureAgendaItem: captureSpy,
      setActiveView: viewSpy,
    });

    render(<CommandPaletteModal />);
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "Agenda" } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => expect(viewSpy).toHaveBeenCalledWith("agenda"));
    expect(captureSpy).not.toHaveBeenCalled();
  });

  it("closes via accessible backdrop button", () => {
    render(<CommandPaletteModal />);
    fireEvent.click(screen.getByRole("button", { name: "Cerrar" }));
    expect(usePomodorumStore.getState().commandPaletteOpen).toBe(false);
  });

  it("renders IdleDetectedBanner and dispatches all three idle resolutions", async () => {
    const resolveSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      resolveIdle: resolveSpy,
      pendingIdle: {
        session_id: "ses-idle-1",
        idle_ms: 420_000,
        detected_at_ms: 2_000_000,
      },
    });

    render(<IdleDetectedBanner />);
    expect(screen.getByText(/Estuviste ausente 7 min/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Mantener como foco/i }));
    expect(resolveSpy).toHaveBeenCalledWith(420_000, "keep_as_focus");

    fireEvent.click(screen.getByRole("button", { name: /Descontar como pausa/i }));
    expect(resolveSpy).toHaveBeenCalledWith(420_000, "deduct_as_pause");

    fireEvent.click(screen.getByRole("button", { name: /Descartar inactividad/i }));
    expect(resolveSpy).toHaveBeenCalledWith(420_000, "discard_idle_time");

    fireEvent.click(screen.getByRole("button", { name: "Cerrar" }));
    expect(resolveSpy).toHaveBeenCalledWith(420_000, "keep_as_focus");
  });
});

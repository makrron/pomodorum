import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { NotesPane } from "./NotesPane";
import { usePomodorumStore } from "../store/usePomodorumStore";

describe("NotesPane", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      notesDraft: "",
      selectedCategoryId: "cat-1",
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
        completed_focus_count: 0,
      },
      recentNotesSessions: [
        {
          session: {
            id: "n-1",
            kind: "focus",
            category_id: "cat-1",
            intention: "Preparar release",
            notes: "- [ ] Validar clippy\nRevisar CHANGELOG",
            focus_rating: "focused",
            planned_duration_ms: 1_500_000,
            actual_duration_ms: 1_500_000,
            paused_duration_ms: 0,
            status: "completed",
            started_at_ms: Date.now() - 3_600_000,
            ended_at_ms: Date.now(),
            updated_at_ms: Date.now(),
            deleted_at_ms: null,
          },
          category_name: "Session",
          category_color_hex: "#DF4848",
        },
      ],
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("stores idle pre-session notes in notesDraft and supports + Task", () => {
    render(<NotesPane />);

    expect(
      screen.getByText("Borrador: se adjuntará a tu próxima sesión"),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "+ Tarea" }));
    expect(usePomodorumStore.getState().notesDraft).toBe("- [ ] ");
  });

  it("debounces updateActiveNotes while focusing", () => {
    vi.useFakeTimers();
    const updateSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      updateActiveNotes: updateSpy,
      snapshot: {
        phase: "focusing",
        session_id: "s-active",
        category_id: "cat-1",
        intention: "Coding",
        notes: "",
        remaining_ms: 600_000,
        overtime_ms: 0,
        planned_duration_ms: 1_500_000,
        started_at_utc_ms: Date.now(),
        formatted_remaining: "10:00",
        suggested_break: null,
        active_break_kind: null,
        completed_focus_count: 0,
      },
    });

    render(<NotesPane />);
    const textarea = screen.getByPlaceholderText(/Escribe tus ideas/i);
    fireEvent.change(textarea, { target: { value: "Avance clave" } });

    expect(updateSpy).not.toHaveBeenCalled();
    vi.advanceTimersByTime(350);
    expect(updateSpy).toHaveBeenCalledWith("Avance clave");
  });

  it("filters recent notes by search and toggles checklist item", () => {
    const updateSessionSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ updateSession: updateSessionSpy });

    render(<NotesPane />);

    const checkbox = screen.getByRole("checkbox");
    fireEvent.click(checkbox);
    expect(updateSessionSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        session_id: "n-1",
        notes: "- [x] Validar clippy\nRevisar CHANGELOG",
      }),
    );

    const search = screen.getByPlaceholderText("Buscar en notas...");
    fireEvent.change(search, { target: { value: "no-existe" } });
    expect(
      screen.getByText("No hay notas registradas con este filtro."),
    ).toBeInTheDocument();
  });
});

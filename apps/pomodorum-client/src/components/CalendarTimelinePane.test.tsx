import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { CalendarTimelinePane } from "./CalendarTimelinePane";
import type { SessionHistoryItem } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";

function todayStartMs(): number {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
}

describe("CalendarTimelinePane", () => {
  beforeEach(() => {
    window.localStorage.clear();
    const start = todayStartMs();
    const completedItem: SessionHistoryItem = {
      session: {
        id: "hist-1",
        kind: "focus",
        category_id: "cat-1",
        intention: "Revisar arquitectura",
        notes: "Todo limpio",
        focus_rating: "focused",
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: "completed",
        started_at_ms: start + 2 * 3_600_000,
        ended_at_ms: start + 2 * 3_600_000 + 1_500_000,
        updated_at_ms: start,
        deleted_at_ms: null,
      },
      category_name: "Session",
      category_color_hex: "#DF4848",
    };

    const activeItem: SessionHistoryItem = {
      session: {
        id: "active-1",
        kind: "focus",
        category_id: "cat-1",
        intention: "Implementar calendario 24h",
        notes: "",
        focus_rating: null,
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 0,
        paused_duration_ms: 0,
        status: "active",
        started_at_ms: start + 10 * 3_600_000,
        ended_at_ms: null,
        updated_at_ms: start,
        deleted_at_ms: null,
      },
      category_name: "Session",
      category_color_hex: "#DF4848",
    };

    usePomodorumStore.setState({
      selectedCalendarDayMs: start,
      calendarSessions: [completedItem, activeItem],
      externalEvents: [
        {
          id: "ext-allday",
          account_id: "cal-1",
          external_uid: "uid-allday",
          title: "Release Day",
          description: "",
          location: "",
          meeting_url: null,
          starts_at_ms: start,
          ends_at_ms: start + 86_400_000,
          all_day: true,
          color_hex: "#5B6EE1",
          calendar_name: "Work",
          is_pomodorum_export: false,
          updated_at_ms: start,
        },
        {
          id: "ext-meeting",
          account_id: "cal-1",
          external_uid: "uid-meeting",
          title: "Product Sync",
          description: "",
          location: "Meet",
          meeting_url: "https://meet.google.com/abc-defg-hij",
          starts_at_ms: start + 11 * 3_600_000,
          ends_at_ms: start + 11 * 3_600_000 + 30 * 60_000,
          all_day: false,
          color_hex: "#5B6EE1",
          calendar_name: "Work",
          is_pomodorum_export: false,
          updated_at_ms: start,
        },
        {
          id: "ext-dup",
          account_id: "cal-1",
          external_uid: "pomodorum-hist-1@pomodorum.app",
          title: "Should Stay Hidden",
          description: "",
          location: "",
          meeting_url: null,
          starts_at_ms: start + 2 * 3_600_000,
          ends_at_ms: start + 2 * 3_600_000 + 1_500_000,
          all_day: false,
          color_hex: "#5B6EE1",
          calendar_name: "Work",
          is_pomodorum_export: true,
          updated_at_ms: start,
        },
      ],
      todaySummary: {
        completed_focus_sessions: 1,
        total_focus_ms: 1_500_000,
        abandoned_sessions: 0,
        focused_count: 1,
        neutral_count: 0,
        distracted_count: 0,
      },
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
        phase: "focusing",
        session_id: "active-1",
        category_id: "cat-1",
        intention: "Implementar calendario 24h",
        notes: "",
        remaining_ms: 1_200_000,
        overtime_ms: 0,
        planned_duration_ms: 1_500_000,
        started_at_utc_ms: start + 10 * 3_600_000,
        formatted_remaining: "20:00",
        suggested_break: null,
        active_break_kind: null,
        completed_focus_count: 1,
      },
    });
  });

  it("renders full 24h hours and shows live active block without duplicating", () => {
    render(<CalendarTimelinePane />);

    expect(screen.getByText("00:00")).toBeInTheDocument();
    expect(screen.getByText("23:00")).toBeInTheDocument();
    expect(screen.getByTestId("live-calendar-block")).toHaveTextContent(
      "Implementar calendario 24h",
    );
    expect(screen.getAllByText("Implementar calendario 24h")).toHaveLength(1);
    expect(screen.getByText("0H 25MIN ENFOQUE")).toBeInTheDocument();
  });

  it("opens EditSessionModal when clicking a completed block and saves changes", async () => {
    const updateSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ updateSession: updateSpy });

    render(<CalendarTimelinePane />);

    fireEvent.click(screen.getByText("Revisar arquitectura"));
    expect(
      screen.getByRole("dialog", { name: "Editar sesión" }),
    ).toBeInTheDocument();

    const intentionInput = screen.getByDisplayValue("Revisar arquitectura");
    fireEvent.change(intentionInput, {
      target: { value: "Arquitectura verificada" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Guardar cambios" }));

    expect(updateSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        session_id: "hist-1",
        intention: "Arquitectura verificada",
      }),
    );

    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: "Editar sesión" }),
      ).not.toBeInTheDocument();
    });
  });

  it("renders all-day and external events without duplicates and focuses on event", () => {
    const focusSpy = vi.fn();
    usePomodorumStore.setState({ focusOnExternalEvent: focusSpy });

    render(<CalendarTimelinePane />);

    expect(screen.getByText("Release Day")).toBeInTheDocument();
    expect(screen.getByTestId("external-calendar-block")).toHaveTextContent(
      "Product Sync",
    );
    expect(screen.queryByText("Should Stay Hidden")).not.toBeInTheDocument();

    fireEvent.click(screen.getByTestId("external-calendar-block"));
    fireEvent.click(
      screen.getByRole("button", { name: "Enfocar en este evento" }),
    );
    expect(focusSpy).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Product Sync" }),
    );
  });

  it("supports timeline zoom controls, hover inspection card, and chronological list view", () => {
    const start = todayStartMs();
    usePomodorumStore.setState((state) => ({
      calendarSessions: [
        ...state.calendarSessions,
        {
          session: {
            id: "short-21",
            kind: "focus",
            category_id: "cat-1",
            intention: "Fase 3 - Pomodorum sesión corta de prueba",
            notes: "Nota de sesión corta",
            focus_rating: "focused",
            planned_duration_ms: 21 * 60_000,
            actual_duration_ms: 21 * 60_000,
            paused_duration_ms: 0,
            status: "completed",
            started_at_ms: start + 21 * 3_600_000 + 30 * 60_000,
            ended_at_ms: start + 21 * 3_600_000 + 51 * 60_000,
            updated_at_ms: start,
            deleted_at_ms: null,
          },
          category_name: "Session",
          category_color_hex: "#DF4848",
        },
      ],
    }));

    render(<CalendarTimelinePane />);

    // Zoom por defecto 1× -> subir a 1.5× y bajar de vuelta a 1×
    expect(screen.getByTestId("timeline-zoom-label")).toHaveTextContent("1×");
    fireEvent.click(
      screen.getByRole("button", { name: "Ampliar escala horaria" }),
    );
    expect(screen.getByTestId("timeline-zoom-label")).toHaveTextContent(
      "1.5×",
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Reducir escala horaria" }),
    );
    expect(screen.getByTestId("timeline-zoom-label")).toHaveTextContent("1×");

    // Hover sobre sesión corta muestra tarjeta flotante sin duplicar texto en reposo
    expect(screen.queryByTestId("timeline-hover-card")).not.toBeInTheDocument();
    const shortBtn = screen
      .getByText("Fase 3 - Pomodorum sesión corta de prueba")
      .closest("button") as HTMLButtonElement;
    fireEvent.mouseEnter(shortBtn);
    const hoverCard = screen.getByTestId("timeline-hover-card");
    expect(hoverCard).toHaveTextContent(
      "Fase 3 - Pomodorum sesión corta de prueba",
    );
    expect(hoverCard).toHaveTextContent("21:30 → 21:51 (21min)");
    expect(hoverCard).toHaveTextContent("Nota de sesión corta");
    fireEvent.mouseLeave(shortBtn);
    expect(screen.queryByTestId("timeline-hover-card")).not.toBeInTheDocument();

    // Cambiar a vista Lista muestra sesiones y eventos sin truncamiento
    fireEvent.click(screen.getByRole("tab", { name: "Lista" }));
    expect(screen.getByText("Product Sync")).toBeInTheDocument();
    expect(
      screen.getByText("Fase 3 - Pomodorum sesión corta de prueba"),
    ).toBeInTheDocument();
    expect(screen.getByTestId("live-calendar-block")).toHaveTextContent(
      "Implementar calendario 24h",
    );

    // Volver a Cronología y hacer clic en franja vacía de las 14:00 -> abrir Sesión manual pre-rellenada
    fireEvent.click(screen.getByRole("tab", { name: "Cronología" }));
    fireEvent.click(screen.getByTestId("timeline-hour-slot-14"));
    fireEvent.click(screen.getByRole("button", { name: "Sesión manual" }));
    expect(
      screen.getByRole("dialog", { name: "Registrar sesión manual" }),
    ).toBeInTheDocument();
    expect(screen.getByDisplayValue("14:00")).toBeInTheDocument();
  });
});

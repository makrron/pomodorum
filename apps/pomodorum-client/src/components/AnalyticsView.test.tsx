import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AnalyticsReport, SessionHistoryItem } from "../lib/types";
import { pomodorumApi } from "../lib/ipc";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { AnalyticsView } from "./AnalyticsView";

function makeSession(
  id: string,
  startedAtMs: number,
  durationMins: number,
  opts?: {
    notes?: string;
    intention?: string;
    rating?: "focused" | "neutral" | "distracted";
    categoryName?: string;
    colorHex?: string;
  },
): SessionHistoryItem {
  const durMs = durationMins * 60_000;
  return {
    session: {
      id,
      kind: "focus",
      category_id: "cat-1",
      intention: opts?.intention ?? "Implementar analíticas",
      notes: opts?.notes ?? "",
      focus_rating: opts?.rating ?? "focused",
      planned_duration_ms: durMs,
      actual_duration_ms: durMs,
      paused_duration_ms: 0,
      status: "completed",
      started_at_ms: startedAtMs,
      ended_at_ms: startedAtMs + durMs,
      updated_at_ms: startedAtMs + durMs,
      deleted_at_ms: null,
    },
    category_name: opts?.categoryName ?? "Session",
    category_color_hex: opts?.colorHex ?? "#DF4848",
    task_title: null,
  };
}

describe("AnalyticsView & SessionLogView", () => {
  const now = new Date();
  const today10 = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
    10,
    0,
    0,
  ).getTime();
  const prevMonthDay = new Date(
    now.getFullYear(),
    now.getMonth() - 1,
    12,
    15,
    0,
    0,
  ).getTime();

  const currentSessions = [
    makeSession("s-curr-1", today10, 50, {
      intention: "Revisar PR",
      notes: "Nota importante",
      rating: "focused",
      categoryName: "Session",
    }),
    makeSession("s-curr-2", today10 + 2 * 3_600_000, 25, {
      intention: "Llamada rápida",
      notes: "",
      rating: "distracted",
      categoryName: "Reunión",
      colorHex: "#5B6EE1",
    }),
  ];

  const currentReport: AnalyticsReport = {
    total_focus_ms: 75 * 60_000,
    total_break_ms: 15 * 60_000,
    completed_focus_sessions: 2,
    avg_focus_per_day_ms: 75 * 60_000,
    most_focused_slot: "Morning",
    focused_count: 1,
    neutral_count: 0,
    distracted_count: 1,
    daily_buckets: [
      {
        day_start_utc_ms: today10,
        focus_ms: 75 * 60_000,
        break_ms: 15 * 60_000,
        session_count: 2,
      },
    ],
    category_breakdown: [
      {
        category_id: "cat-1",
        category_name: "Session",
        color_hex: "#DF4848",
        focus_ms: 50 * 60_000,
        session_count: 1,
      },
      {
        category_id: "cat-2",
        category_name: "Reunión",
        color_hex: "#5B6EE1",
        focus_ms: 25 * 60_000,
        session_count: 1,
      },
    ],
    task_breakdown: [],
    sessions: currentSessions,
  };

  const prevReport: AnalyticsReport = {
    ...currentReport,
    total_focus_ms: 50 * 60_000,
    avg_focus_per_day_ms: 50 * 60_000,
    category_breakdown: [
      {
        category_id: "cat-1",
        category_name: "Session",
        color_hex: "#DF4848",
        focus_ms: 50 * 60_000,
        session_count: 1,
      },
    ],
  };

  beforeEach(() => {
    usePomodorumStore.setState({
      analyticsReport: currentReport,
      previousAnalyticsReport: prevReport,
      sessionLogSessions: [
        ...currentSessions,
        makeSession("s-prev-1", prevMonthDay, 40, {
          intention: "Trabajo del mes pasado",
          rating: "neutral",
        }),
      ],
      sessionLogLoaded: true,
      sessionLogLoading: false,
      loadAnalyticsRange: vi.fn().mockResolvedValue(undefined),
      loadAllSessionLog: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("renders period ribbon, KPI deltas, category table and filters stream", () => {
    render(<AnalyticsView />);

    expect(screen.getByTestId("analytics-period-ribbon")).toBeInTheDocument();
    expect(screen.getAllByText("50% ↑").length).toBeGreaterThan(0);
    expect(screen.getByText("CATEGORÍA")).toBeInTheDocument();
    expect(screen.getByText("Revisar PR")).toBeInTheDocument();
    expect(screen.getByText("Llamada rápida")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Solo con notas/i }));
    expect(screen.getByText("Revisar PR")).toBeInTheDocument();
    expect(screen.queryByText("Llamada rápida")).not.toBeInTheDocument();
  });

  it("switches to 3-pane Session Log, shows multi-month history and filters by search", async () => {
    render(<AnalyticsView />);

    fireEvent.click(screen.getByRole("tab", { name: "Registro de sesiones" }));

    await waitFor(() => {
      expect(screen.getByTestId("session-log-months")).toBeInTheDocument();
      expect(screen.getByTestId("session-log-days")).toBeInTheDocument();
      expect(screen.getByTestId("session-log-detail")).toBeInTheDocument();
    });

    const search = screen.getByLabelText("Buscar en todo el historial...");
    fireEvent.change(search, { target: { value: "mes pasado" } });

    expect(
      screen.getAllByText("Trabajo del mes pasado").length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText("Revisar PR")).not.toBeInTheDocument();

    // Conmutar a vista Calendario (heatmap) en el panel 1
    fireEvent.click(screen.getByRole("tab", { name: "Calendario" }));
    expect(screen.getByTestId("session-log-heatmap")).toBeInTheDocument();
  });

  it("filters stream when clicking a Daily Distribution bar and jumps to Session Log", async () => {
    render(<AnalyticsView />);

    const barLabel = new Date(today10).toLocaleDateString("es-ES", {
      weekday: "short",
      day: "numeric",
      month: "short",
    });
    const barBtn = screen.getByRole("button", { name: barLabel });
    fireEvent.click(barBtn);

    const openInLogBtn = screen.getByRole("button", {
      name: "Ver en registro de sesiones",
    });
    expect(openInLogBtn).toBeInTheDocument();
    fireEvent.click(openInLogBtn);

    await waitFor(() => {
      expect(screen.getByTestId("session-log-months")).toBeInTheDocument();
    });
  });

  it("exports CSV and JSON via native saveTextExport with confirmation and error feedback", async () => {
    const origSave = pomodorumApi.saveTextExport;
    const saveMock = vi
      .fn()
      .mockResolvedValueOnce("/tmp/export.csv")
      .mockResolvedValueOnce("/tmp/export.json")
      .mockRejectedValueOnce(new Error("disk full"));
    pomodorumApi.saveTextExport = saveMock;

    try {
      render(<AnalyticsView />);

      fireEvent.click(screen.getByRole("button", { name: /Exportar/i }));
      fireEvent.click(screen.getByRole("button", { name: /CSV/i }));
      await waitFor(() => {
        expect(screen.getByRole("status")).toHaveTextContent("/tmp/export.csv");
      });

      fireEvent.click(screen.getByRole("button", { name: "Cerrar" }));
      expect(screen.queryByRole("status")).not.toBeInTheDocument();

      fireEvent.click(screen.getByRole("button", { name: /Exportar/i }));
      fireEvent.click(screen.getByRole("button", { name: /JSON/i }));
      await waitFor(() => {
        expect(screen.getByRole("status")).toHaveTextContent(
          "/tmp/export.json",
        );
      });

      fireEvent.click(screen.getByRole("button", { name: /Exportar/i }));
      fireEvent.click(screen.getByRole("button", { name: /CSV/i }));
      await waitFor(() => {
        expect(screen.getByRole("status")).toHaveTextContent("disk full");
      });
    } finally {
      pomodorumApi.saveTextExport = origSave;
    }
  });

  it("opens ManualSessionModal from Analytics defaulted to today even in Month view", () => {
    render(<AnalyticsView />);
    expect(
      screen.getByRole("button", { name: /Seleccionar periodo|Select period/i }),
    ).toHaveTextContent(/Este mes|This month/i);

    const addBtn = screen.getByRole("button", {
      name: /Registrar sesión manual|Log manual session|Añadir sesión manual|Add manual session/i,
    });
    fireEvent.click(addBtn);

    const dateInput = screen.getByLabelText(/Fecha|Date/i) as HTMLInputElement;
    const now = new Date();
    const expectedToday = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
    expect(dateInput.value).toBe(expectedToday);
  });
});

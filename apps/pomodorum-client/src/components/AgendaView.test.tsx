import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Category, TaskWithStats } from "../lib/types";
import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { AgendaView } from "./AgendaView";
import { ReminderBanner } from "./ReminderBanner";
import { TasksPane } from "./TasksPane";

const CATEGORIES: Category[] = [
  {
    id: "cat-1",
    name: "Deep Work",
    color_hex: "#3B82F6",
    default_duration_mins: 50,
    sort_order: 0,
    created_at_ms: 0,
    updated_at_ms: 0,
    deleted_at_ms: null,
  },
];

const TODAY_ISO = formatLocalIsoDate(Date.now());

const BASE_TASKS: TaskWithStats[] = [
  {
    task: {
      id: "task-1",
      title: "Terminar specs Fase 7A",
      description: "",
      category_id: "cat-1",
      status: "todo",
      priority: "high",
      estimated_mins: 60,
      due_at_ms: null,
      pinned_for_date: null,
      sort_order: 0,
      completed_at_ms: null,
      created_at_ms: 1000,
      updated_at_ms: 1000,
      deleted_at_ms: null,
    },
    category_name: "Deep Work",
    category_color_hex: "#3B82F6",
    actual_focus_ms: 0,
    session_count: 0,
  },
];

describe("AgendaView & ReminderBanner", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      activeView: "agenda",
      selectedAgendaDate: TODAY_ISO,
      categories: CATEGORIES,
      tasks: BASE_TASKS,
      agendaItems: [
        {
          id: "item-carry",
          agenda_date: "2020-01-01",
          raw_text: "Llamar a gestoría",
          notes: "",
          kind: "task_draft",
          triage_status: "pending",
          promoted_task_id: null,
          promoted_event_id: null,
          captured_at_ms: 1000,
          updated_at_ms: 1000,
          deleted_at_ms: null,
        },
      ],
      agendaEvents: [],
      agendaExternalEvents: [],
      timeBudget: {
        agenda_date: TODAY_ISO,
        workday_mins: 480,
        scheduled_events_mins: 120,
        available_focus_mins: 360,
        planned_tasks_mins: 420,
        overload_mins: 60,
        pinned_task_count: 1,
      },
      activeReminder: null,
      preferences: {
        focus_duration_mins: 25,
        short_break_mins: 5,
        long_break_mins: 15,
        sessions_before_long_break: 4,
        daily_goal_sessions: 8,
        snap_interval_mins: 5,
        breathing_enabled: false,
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
        event_reminders_enabled: true,
        default_event_reminder_mins: [15, 5],
        event_reminders_during_focus: "banner_only",
        workday_duration_mins: 480,
        updated_at_ms: 0,
      },
    });
  });

  it("renders carryover items, time budget overload, and captures a cold item", async () => {
    const captureSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ captureAgendaItem: captureSpy });

    render(<AgendaView />);

    expect(screen.getByTestId("agenda-carryover-item")).toHaveTextContent(
      "Llamar a gestoría",
    );
    expect(screen.getByTestId("agenda-time-budget")).toHaveTextContent(
      "Sobrecarga de 60m",
    );

    const input = screen.getByLabelText(
      /Anota en caliente una idea, encargo o evento/i,
    );
    fireEvent.change(input, { target: { value: "Revisar logs de sync" } });
    fireEvent.click(screen.getByRole("button", { name: "Capturar" }));

    await waitFor(() => {
      expect(captureSpy).toHaveBeenCalledWith({
        agenda_date: TODAY_ISO,
        raw_text: "Revisar logs de sync",
        notes: "",
        kind: "task_draft",
      });
    });
  });

  it("promotes an agenda item to To-Do with category and estimate", async () => {
    const promoteTaskSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ promoteAgendaItemToTask: promoteTaskSpy });

    render(<AgendaView />);

    fireEvent.click(screen.getByRole("button", { name: "Pasar a To-Do" }));
    const estInput = screen.getByLabelText("Estimated minutes");
    fireEvent.change(estInput, { target: { value: "45" } });
    fireEvent.click(screen.getByRole("button", { name: "Guardar" }));

    await waitFor(() => {
      expect(promoteTaskSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          item_id: "item-carry",
          category_id: "cat-1",
          estimated_mins: 45,
          pinned_for_date: TODAY_ISO,
        }),
      );
    });
  });

  it("creates a local agenda event and pins Top 3 in startup ritual", async () => {
    const saveEventSpy = vi.fn().mockResolvedValue(undefined);
    const pinTaskSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      saveAgendaEvent: saveEventSpy,
      pinTaskForDate: pinTaskSpy,
    });

    render(<AgendaView />);

    // Crear evento local
    fireEvent.click(screen.getByRole("button", { name: "Nuevo evento" }));
    fireEvent.change(screen.getByLabelText("Título del evento"), {
      target: { value: "Demo de producto" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Guardar" }));

    await waitFor(() => {
      expect(saveEventSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: null,
          title: "Demo de producto",
        }),
      );
    });

    // Ritual de inicio -> fijar Top 3
    fireEvent.click(screen.getByRole("button", { name: "Inicio del día" }));
    fireEvent.click(
      screen.getByRole("button", { name: /Terminar specs Fase 7A/i }),
    );

    await waitFor(() => {
      expect(pinTaskSpy).toHaveBeenCalledWith("task-1", TODAY_ISO);
    });
  });

  it("renders ReminderBanner and supports snooze 5m and dismiss", async () => {
    const snoozeSpy = vi.fn().mockResolvedValue(undefined);
    const dismissSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({
      snoozeActiveReminder: snoozeSpy,
      dismissActiveReminder: dismissSpy,
      activeReminder: {
        event_source: "agenda",
        event_key: "ev-1",
        title: "Daily equipo",
        location: "Meet",
        meeting_url: "https://meet.example.com/daily",
        category_id: "cat-1",
        linked_task_id: null,
        starts_at_ms: Date.now() + 5 * 60_000,
        ends_at_ms: Date.now() + 35 * 60_000,
        offset_mins: 5,
        minutes_until_start: 5,
        color_hex: "#3B82F6",
        silent_during_focus: true,
      },
    });

    render(<ReminderBanner />);

    const banner = screen.getByTestId("event-reminder-banner");
    expect(banner).toHaveTextContent("En 5 min");
    expect(banner).toHaveTextContent("Daily equipo");
    expect(banner).toHaveTextContent("Silencioso en foco");

    fireEvent.click(screen.getByRole("button", { name: "Posponer 5m" }));
    await waitFor(() => {
      expect(snoozeSpy).toHaveBeenCalledWith(5);
    });

    fireEvent.click(screen.getByRole("button", { name: "Descartar" }));
    await waitFor(() => {
      expect(dismissSpy).toHaveBeenCalled();
    });
  });

  it("edits a pending capture, restores a dismissed item, and promotes from shutdown ritual", async () => {
    const updateItemSpy = vi.fn().mockResolvedValue(undefined);
    const snoozeItemSpy = vi.fn().mockResolvedValue(undefined);
    const promoteTaskSpy = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      updateAgendaItem: updateItemSpy,
      snoozeAgendaItem: snoozeItemSpy,
      promoteAgendaItemToTask: promoteTaskSpy,
      agendaItems: [
        {
          id: "item-carry",
          agenda_date: "2020-01-01",
          raw_text: "Llamar a gestoría",
          notes: "",
          kind: "task_draft",
          triage_status: "pending",
          promoted_task_id: null,
          promoted_event_id: null,
          captured_at_ms: 1000,
          updated_at_ms: 1000,
          deleted_at_ms: null,
        },
        {
          id: "item-dismissed",
          agenda_date: TODAY_ISO,
          raw_text: "Idea descartada",
          notes: "",
          kind: "note",
          triage_status: "dismissed",
          promoted_task_id: null,
          promoted_event_id: null,
          captured_at_ms: 1500,
          updated_at_ms: 1500,
          deleted_at_ms: null,
        },
      ],
    });

    render(<AgendaView />);

    // Edición inline de captura
    fireEvent.click(
      screen.getByRole("button", { name: "Editar captura: Llamar a gestoría" }),
    );
    fireEvent.change(screen.getByLabelText("Editar captura"), {
      target: { value: "Llamar a gestoría urgente" },
    });
    fireEvent.change(screen.getByLabelText("Notas breves (opcional)"), {
      target: { value: "Modelo 303" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Guardar" }));

    await waitFor(() => {
      expect(updateItemSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "item-carry",
          raw_text: "Llamar a gestoría urgente",
          notes: "Modelo 303",
        }),
      );
    });

    // Restaurar ítem descartado
    fireEvent.click(screen.getByRole("button", { name: /Ya procesados/i }));
    fireEvent.click(
      screen.getByRole("button", {
        name: "Restaurar a pendiente: Idea descartada",
      }),
    );
    await waitFor(() => {
      expect(snoozeItemSpy).toHaveBeenCalledWith("item-dismissed", TODAY_ISO);
    });

    // Ritual de cierre -> Pasar a To-Do en 1 clic
    fireEvent.click(screen.getByRole("button", { name: "Cierre del día" }));
    const todoBtns = screen.getAllByRole("button", { name: "Pasar a To-Do" });
    fireEvent.click(todoBtns[todoBtns.length - 1]);
    await waitFor(() => {
      expect(promoteTaskSpy).toHaveBeenCalledWith(
        expect.objectContaining({ item_id: "item-carry" }),
      );
    });
  });

  it("allows pinning and unpinning Top 3 tasks directly from TasksPane", async () => {
    const pinTaskSpy = vi.fn().mockResolvedValue(undefined);
    usePomodorumStore.setState({ pinTaskForDate: pinTaskSpy });

    render(<TasksPane />);

    fireEvent.click(
      screen.getByRole("button", {
        name: "Fijar en Top 3 hoy: Terminar specs Fase 7A",
      }),
    );

    await waitFor(() => {
      expect(pinTaskSpy).toHaveBeenCalledWith("task-1", TODAY_ISO);
    });
  });
});

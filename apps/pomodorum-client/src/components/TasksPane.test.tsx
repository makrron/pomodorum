import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Category, TaskWithStats } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { TasksPane } from "./TasksPane";

const CATEGORIES: Category[] = [
  {
    id: "cat-1",
    name: "Engineering",
    color_hex: "#5B6EE1",
    default_duration_mins: 25,
    sort_order: 0,
    created_at_ms: 0,
    updated_at_ms: 0,
    deleted_at_ms: null,
  },
];

const INITIAL_TASKS: TaskWithStats[] = [
  {
    task: {
      id: "task-1",
      title: "Diseñar API de tareas",
      description: "Endpoints CRUD y analítica",
      category_id: "cat-1",
      status: "todo",
      priority: "high",
      estimated_mins: 50,
      due_at_ms: null,
      sort_order: 0,
      completed_at_ms: null,
      created_at_ms: 1000,
      updated_at_ms: 1000,
      deleted_at_ms: null,
    },
    category_name: "Engineering",
    category_color_hex: "#5B6EE1",
    actual_focus_ms: 25 * 60_000,
    session_count: 1,
  },
];

describe("TasksPane", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      categories: CATEGORIES,
      tasks: INITIAL_TASKS,
      selectedTaskId: null,
      activeView: "tasks",
      intentionDraft: "",
      selectedCategoryId: "cat-1",
      selectedDurationMins: 25,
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
        updated_at_ms: 0,
      },
    });
  });

  it("creates a task, toggles status, focuses in 1 click, edits and deletes", async () => {
    const saveTaskSpy = vi.fn().mockResolvedValue(undefined);
    const setTaskStatusSpy = vi.fn().mockResolvedValue(undefined);
    const deleteTaskSpy = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      saveTask: saveTaskSpy,
      setTaskStatus: setTaskStatusSpy,
      deleteTask: deleteTaskSpy,
    });

    render(<TasksPane />);

    expect(screen.getByText("Diseñar API de tareas")).toBeInTheDocument();
    expect(screen.getByText("25m / 50m")).toBeInTheDocument();

    // Crear nueva tarea con estimado
    const titleInput = screen.getByLabelText(
      "Nueva tarea (ej. Revisar PR de calendario)...",
    );
    fireEvent.change(titleInput, { target: { value: "Escribir tests UI" } });
    const estInput = screen.getByLabelText("Est. min");
    fireEvent.change(estInput, { target: { value: "40" } });
    const dueInput = screen.getByLabelText("Fecha límite");
    fireEvent.change(dueInput, { target: { value: "2026-12-20" } });
    fireEvent.click(screen.getByRole("button", { name: "Añadir" }));

    await waitFor(() => {
      expect(saveTaskSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: null,
          title: "Escribir tests UI",
          estimated_mins: 40,
          priority: "medium",
          due_at_ms: expect.any(Number),
        }),
      );
    });

    // Toggle completado
    fireEvent.click(
      screen.getByRole("button", { name: "Marcar como completada" }),
    );
    await waitFor(() => {
      expect(setTaskStatusSpy).toHaveBeenCalledWith("task-1", "done");
    });

    // Botón 1-clic Enfocar
    fireEvent.click(
      screen.getByRole("button", { name: "Enfocar: Diseñar API de tareas" }),
    );
    expect(usePomodorumStore.getState().selectedTaskId).toBe("task-1");
    expect(usePomodorumStore.getState().intentionDraft).toBe(
      "Diseñar API de tareas",
    );
    expect(usePomodorumStore.getState().activeView).toBe("focus");

    // Edición inline
    fireEvent.click(
      screen.getByRole("button", { name: "Editar: Diseñar API de tareas" }),
    );
    const editTitleInput = screen.getByDisplayValue("Diseñar API de tareas");
    fireEvent.change(editTitleInput, {
      target: { value: "Diseñar API REST de tareas" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Guardar" }));

    await waitFor(() => {
      expect(saveTaskSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "task-1",
          title: "Diseñar API REST de tareas",
        }),
      );
    });

    // Archivar
    fireEvent.click(
      screen.getByRole("button", { name: "Archivar: Diseñar API de tareas" }),
    );
    await waitFor(() => {
      expect(setTaskStatusSpy).toHaveBeenCalledWith("task-1", "archived");
    });

    // Eliminar
    fireEvent.click(
      screen.getByRole("button", { name: "Eliminar: Diseñar API de tareas" }),
    );
    await waitFor(() => {
      expect(deleteTaskSpy).toHaveBeenCalledWith("task-1");
    });
  });
});

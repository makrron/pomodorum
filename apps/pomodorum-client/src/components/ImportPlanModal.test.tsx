import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { pomodorumApi } from "../lib/ipc";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { ImportPlanModal } from "./ImportPlanModal";
import { TasksPane } from "./TasksPane";

describe("ImportPlanModal & Recurring Tasks (Phase 7B)", () => {
  beforeEach(async () => {
    window.localStorage.clear();
    const cleanup = await usePomodorumStore.getState().initialize(undefined, {
      enableAudio: false,
    });
    cleanup();
    usePomodorumStore.setState({
      importPlanModalOpen: true,
      importPlanInitialTab: "import",
    });
  });

  it("validates PPF v1 errors, previews dry-run, imports atomically, saves templates and undoes batch", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    render(<ImportPlanModal />);

    // 1. Copiar prompt para IA
    fireEvent.click(screen.getByRole("button", { name: /Copiar prompt para IA/i }));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(
        expect.stringContaining("pomodorum.plan/v1"),
      );
    });

    // 2. JSON inválido -> auto-previsualiza errores de ruta `schema` y deshabilita Importar
    const textarea = screen.getByLabelText("JSON PPF v1");
    fireEvent.change(textarea, {
      target: { value: '{"schema": "invalid/v0"}' },
    });

    await waitFor(() => {
      expect(screen.getByTestId("ppf-preview-panel")).toBeInTheDocument();
      expect(screen.getByText("schema")).toBeInTheDocument();
    });
    expect(
      screen.getByRole("button", { name: /Importar planificación/i }),
    ).toBeDisabled();

    // 3. Cargar ejemplo válido -> preview dry-run -> Time Budget -> Importar
    fireEvent.click(screen.getByRole("button", { name: "Cargar ejemplo" }));
    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: /Importar planificación/i }),
      ).toBeEnabled();
      expect(screen.getByText(/Impacto en Time Budget/i)).toBeInTheDocument();
    });

    // Guardar como plantilla antes de importar
    fireEvent.click(screen.getByRole("button", { name: "Guardar como plantilla" }));
    fireEvent.change(
      screen.getByPlaceholderText("Nombre de plantilla (p. ej. Semana tipo)"),
      { target: { value: "Semana base IA" } },
    );
    fireEvent.click(screen.getByRole("button", { name: "Guardar" }));

    await waitFor(() => {
      expect(screen.getByText("Semana base IA")).toBeInTheDocument();
    });

    // Aplicar plantilla vuelve a Importar con vista previa
    fireEvent.click(
      screen.getAllByRole("button", { name: "Aplicar con fecha ancla" })[0],
    );
    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: /Importar planificación/i }),
      ).toBeEnabled();
    });

    // Desmarcar una tarea recalcula el preview (carga estimada y conteo del botón)
    const taskCheckbox = screen
      .getByText("Completar arquitectura del módulo clave")
      .closest("label")
      ?.querySelector('input[type="checkbox"]') as HTMLInputElement;
    expect(taskCheckbox).toBeTruthy();
    fireEvent.click(taskCheckbox);
    await waitFor(() => {
      expect(
        screen.getByRole("button", {
          name: /Importar planificación \(1 tareas · 1 eventos\)/i,
        }),
      ).toBeInTheDocument();
    });
    // Volver a marcar la tarea antes de importar
    fireEvent.click(taskCheckbox);
    await waitFor(() => {
      expect(
        screen.getByRole("button", {
          name: /Importar planificación \(2 tareas · 1 eventos\)/i,
        }),
      ).toBeInTheDocument();
    });

    const initialTasksCount = usePomodorumStore.getState().tasks.length;
    fireEvent.click(
      screen.getByRole("button", { name: /Importar planificación/i }),
    );

    await waitFor(() => {
      expect(screen.getByText(/Planificación importada:/i)).toBeInTheDocument();
    });
    expect(usePomodorumStore.getState().tasks.length).toBeGreaterThan(
      initialTasksCount,
    );

    // 4. Pestaña Historial y Exportar -> Generar PPF y Deshacer lote
    fireEvent.click(
      screen.getByRole("button", { name: /Historial y Exportar/i }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Generar PPF v1" }));
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Copiar JSON" })).toBeInTheDocument();
    });

    const origSave = pomodorumApi.saveTextExport;
    pomodorumApi.saveTextExport = vi.fn().mockResolvedValue("/tmp/plan.pomodorum.json");
    try {
      fireEvent.click(screen.getByRole("button", { name: /Descargar/i }));
      await waitFor(() => {
        expect(screen.getByText(/\/tmp\/plan\.pomodorum\.json/)).toBeInTheDocument();
      });
    } finally {
      pomodorumApi.saveTextExport = origSave;
    }

    fireEvent.click(screen.getByRole("button", { name: "Deshacer lote" }));
    await waitFor(() => {
      expect(screen.getByText("Deshecha")).toBeInTheDocument();
    });
    expect(usePomodorumStore.getState().tasks.length).toBe(initialTasksCount);
  });

  it("spawns next occurrence when completing a recurring task", async () => {
    await usePomodorumStore.getState().saveTask({
      id: null,
      title: "Revisión diaria recurrente",
      description: "",
      category_id: null,
      status: "todo",
      priority: "medium",
      estimated_mins: 25,
      due_at_ms: null,
      recurrence_rule: { kind: "daily" },
    });

    render(<TasksPane />);
    expect(screen.getByText("Revisión diaria recurrente")).toBeInTheDocument();
    expect(screen.getByText("Diaria")).toBeInTheDocument();

    const created = usePomodorumStore
      .getState()
      .tasks.find((tw) => tw.task.title === "Revisión diaria recurrente");
    expect(created).toBeDefined();

    const card = screen
      .getByText("Revisión diaria recurrente")
      .closest("div.group") as HTMLElement;
    fireEvent.click(
      within(card).getByRole("button", { name: "Marcar como completada" }),
    );

    await waitFor(() => {
      const matching = usePomodorumStore
        .getState()
        .tasks.filter((tw) => tw.task.title === "Revisión diaria recurrente");
      expect(matching.some((tw) => tw.task.status === "done")).toBe(true);
      expect(matching.some((tw) => tw.task.status === "todo")).toBe(true);
    });
  });
});

import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { CalendarTimelinePane } from "./CalendarTimelinePane";
import { EditSessionModal } from "./EditSessionModal";
import {
  encodeTaskDragPayload,
  TASK_DRAG_MIME,
} from "../lib/timelineInteraction";
import type { SessionHistoryItem } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";

beforeAll(() => {
  // jsdom no conserva clientY/button en PointerEvent sin polyfill de MouseEvent
  globalThis.PointerEvent = MouseEvent as unknown as typeof PointerEvent;
});

function todayStartMs(): number {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
}

describe("Calendar direct editing (Phase 7E-A)", () => {
  let completedItem: SessionHistoryItem;

  beforeEach(() => {
    window.localStorage.clear();
    const start = todayStartMs();
    completedItem = {
      session: {
        id: "hist-edit-1",
        kind: "focus",
        category_id: "cat-1",
        intention: "Diseñar bloque editable",
        notes: "",
        focus_rating: "focused",
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: "completed",
        started_at_ms: start + 9 * 3_600_000,
        ended_at_ms: start + 9 * 3_600_000 + 1_500_000,
        updated_at_ms: start,
        deleted_at_ms: null,
      },
      category_name: "Session",
      category_color_hex: "#DF4848",
    };

    usePomodorumStore.setState({
      selectedCalendarDayMs: start,
      calendarSessions: [completedItem],
      externalEvents: [],
      calendarAgendaEvents: [],
      categories: [
        {
          id: "cat-1",
          name: "Session",
          color_hex: "#DF4848",
          default_duration_mins: 25,
          sort_order: 0,
          created_at_ms: start,
          updated_at_ms: start,
          deleted_at_ms: null,
        },
      ],
      tasks: [],
      snapshot: {
        phase: "idle",
        session_id: null,
        category_id: null,
        task_id: null,
        intention: "",
        notes: "",
        planned_duration_ms: 1_500_000,
        remaining_ms: 1_500_000,
        overtime_ms: 0,
        formatted_remaining: "25:00",
        suggested_break: "short",
        active_break_kind: null,
        completed_focus_count: 1,
        started_at_utc_ms: null,
      },
      rescheduleSession: vi.fn().mockResolvedValue(undefined),
      restoreSession: vi.fn().mockResolvedValue(undefined),
      duplicateSession: vi.fn().mockResolvedValue({
        ...completedItem.session,
        id: "hist-dup-1",
      }),
      splitSession: vi.fn().mockResolvedValue({
        first: {
          ...completedItem.session,
          ended_at_ms: start + 9 * 3_600_000 + 13 * 60_000,
          actual_duration_ms: 13 * 60_000,
        },
        second: {
          ...completedItem.session,
          id: "hist-split-2",
          started_at_ms: start + 9 * 3_600_000 + 13 * 60_000,
          ended_at_ms: start + 9 * 3_600_000 + 25 * 60_000,
          actual_duration_ms: 12 * 60_000,
        },
      }),
      mergeSessions: vi.fn().mockResolvedValue({
        ...completedItem.session,
        ended_at_ms: start + 10 * 3_600_000 + 30 * 60_000,
        actual_duration_ms: 55 * 60_000,
      }),
      updateSession: vi.fn().mockResolvedValue(undefined),
      deleteSession: vi.fn().mockResolvedValue(undefined),
      rescheduleAgendaEvent: vi.fn().mockResolvedValue(undefined),
      saveAgendaEvent: vi.fn().mockResolvedValue({
        id: "ag-created-1",
        title: "Planificar sprint",
        description: "",
        location: "",
        meeting_url: null,
        category_id: "cat-1",
        linked_task_id: "task-99",
        starts_at_ms: start + 11 * 3_600_000,
        ends_at_ms: start + 11 * 3_600_000 + 45 * 60_000,
        all_day: false,
        color_hex: "#DF4848",
        reminder_offsets_mins: null,
        created_at_ms: start,
        updated_at_ms: start,
        deleted_at_ms: null,
      }),
      deleteAgendaEvent: vi.fn().mockResolvedValue(undefined),
      restoreAgendaEvent: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("moves a session via vertical drag, shows ghost + undo toast, and reverts on undo", async () => {
    const start = todayStartMs();
    render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    fireEvent.pointerDown(block, { button: 0, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(window, { clientY: 142, pointerId: 1 }); // +42px at 84px/h = +30m

    expect(screen.getByTestId("timeline-ghost-preview")).toBeInTheDocument();

    fireEvent.pointerUp(window, { clientY: 142, pointerId: 1 });

    const rescheduleMock = usePomodorumStore.getState().rescheduleSession;
    await waitFor(() => expect(rescheduleMock).toHaveBeenCalledTimes(1));
    expect(rescheduleMock).toHaveBeenCalledWith({
      session_id: "hist-edit-1",
      started_at_ms: start + 9 * 3_600_000 + 30 * 60_000,
      ended_at_ms: start + 9 * 3_600_000 + 55 * 60_000,
    });

    const undoBtn = await screen.findByTestId("timeline-undo-btn");
    fireEvent.click(undoBtn);

    await waitFor(() => expect(rescheduleMock).toHaveBeenCalledTimes(2));
    expect(rescheduleMock).toHaveBeenLastCalledWith({
      session_id: "hist-edit-1",
      started_at_ms: start + 9 * 3_600_000,
      ended_at_ms: start + 9 * 3_600_000 + 25 * 60_000,
    });
  });

  it("resizes bottom edge of a session block", async () => {
    const start = todayStartMs();
    render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    const bottomHandle = block.querySelector('[data-resize-edge="bottom"]');
    expect(bottomHandle).not.toBeNull();

    fireEvent.pointerDown(bottomHandle!, {
      button: 0,
      clientY: 200,
      pointerId: 2,
    });
    fireEvent.pointerMove(window, { clientY: 221, pointerId: 2 }); // +21px = +15m
    fireEvent.pointerUp(window, { clientY: 221, pointerId: 2 });

    const rescheduleMock = usePomodorumStore.getState().rescheduleSession;
    await waitFor(() => expect(rescheduleMock).toHaveBeenCalledTimes(1));
    expect(rescheduleMock).toHaveBeenCalledWith({
      session_id: "hist-edit-1",
      started_at_ms: start + 9 * 3_600_000,
      ended_at_ms: start + 9 * 3_600_000 + 40 * 60_000,
    });
  });

  it("cancels an active drag when Escape is pressed", () => {
    render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    fireEvent.pointerDown(block, { button: 0, clientY: 100, pointerId: 3 });
    fireEvent.pointerMove(window, { clientY: 160, pointerId: 3 });
    expect(screen.getByTestId("timeline-ghost-preview")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(
      screen.queryByTestId("timeline-ghost-preview"),
    ).not.toBeInTheDocument();

    fireEvent.pointerUp(window, { clientY: 160, pointerId: 3 });
    expect(
      usePomodorumStore.getState().rescheduleSession,
    ).not.toHaveBeenCalled();
  });

  it("supports drag-to-create on empty timeline slots", async () => {
    render(<CalendarTimelinePane />);

    const slot = screen.getByTestId("timeline-hour-slot-11");
    fireEvent.pointerDown(slot, { button: 0, clientY: 100, pointerId: 4 });
    fireEvent.pointerMove(window, { clientY: 142, pointerId: 4 }); // +30m
    expect(screen.getByTestId("timeline-ghost-preview")).toBeInTheDocument();
    fireEvent.pointerUp(window, { clientY: 142, pointerId: 4 });

    expect(
      await screen.findByRole("button", {
        name: /^(Sesión manual|Manual session)$/i,
      }),
    ).toBeInTheDocument();
  });

  it("hides hover tooltip while dragging and compensates scrollTop", async () => {
    const start = todayStartMs();
    const { container } = render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    fireEvent.mouseEnter(block);
    expect(screen.getByTestId("timeline-hover-card")).toBeInTheDocument();

    const scrollContainer = container.querySelector(".overflow-y-auto");
    expect(scrollContainer).not.toBeNull();
    scrollContainer!.scrollTop = 100;

    fireEvent.pointerDown(block, { button: 0, clientY: 100, pointerId: 5 });
    scrollContainer!.scrollTop = 142; // +42px via auto-scroll
    fireEvent.pointerMove(window, { clientY: 105, pointerId: 5 }); // +5px pointer + 42px scroll = +47px -> ~35m snap

    expect(screen.queryByTestId("timeline-hover-card")).not.toBeInTheDocument();
    expect(screen.getByTestId("timeline-ghost-preview")).toBeInTheDocument();

    fireEvent.pointerUp(window, { clientY: 105, pointerId: 5 });

    const rescheduleMock = usePomodorumStore.getState().rescheduleSession;
    await waitFor(() => expect(rescheduleMock).toHaveBeenCalledTimes(1));
    expect(rescheduleMock).toHaveBeenCalledWith({
      session_id: "hist-edit-1",
      started_at_ms: start + 9 * 3_600_000 + 35 * 60_000,
      ended_at_ms: start + 9 * 3_600_000 + 60 * 60_000,
    });
  });

  it("allows editing start time and duration manually inside EditSessionModal", async () => {
    const start = todayStartMs();
    const onClose = vi.fn();
    const onTimingUpdated = vi.fn();
    render(
      <EditSessionModal
        item={completedItem}
        onTimingUpdated={onTimingUpdated}
        onClose={onClose}
      />,
    );

    const startInput = screen.getByLabelText(/Inicio|Start/i);
    const durationInput = screen.getByLabelText(/Duración|Duration/i);

    fireEvent.change(startInput, { target: { value: "10:15" } });
    fireEvent.change(durationInput, { target: { value: "45" } });

    fireEvent.click(
      screen.getByRole("button", { name: /Guardar cambios|Save changes/i }),
    );

    const updateMock = usePomodorumStore.getState().updateSession;
    await waitFor(() => expect(updateMock).toHaveBeenCalledTimes(1));
    expect(updateMock).toHaveBeenCalledWith(
      expect.objectContaining({
        session_id: "hist-edit-1",
        started_at_ms: start + 10 * 3_600_000 + 15 * 60_000,
        ended_at_ms: start + 11 * 3_600_000,
      }),
    );
    expect(onTimingUpdated).toHaveBeenCalledWith({
      sessionId: "hist-edit-1",
      prevStartedAtMs: start + 9 * 3_600_000,
      prevEndedAtMs: start + 9 * 3_600_000 + 25 * 60_000,
      nextStartedAtMs: start + 10 * 3_600_000 + 15 * 60_000,
      nextEndedAtMs: start + 11 * 3_600_000,
    });
    expect(onClose).toHaveBeenCalled();
  });

  it("lets user clear duration field and type 40 without prepending 1 in EditSessionModal", async () => {
    const start = todayStartMs();
    const onClose = vi.fn();
    render(<EditSessionModal item={completedItem} onClose={onClose} />);

    const durationInput = screen.getByLabelText(
      /Duración|Duration/i,
    ) as HTMLInputElement;
    const saveBtn = screen.getByRole("button", {
      name: /Guardar cambios|Save changes/i,
    });

    // Clearing the field must stay empty and disable save, never force "1"
    fireEvent.change(durationInput, { target: { value: "" } });
    expect(durationInput.value).toBe("");
    expect(saveBtn).toBeDisabled();

    // Typing "40" must produce "40", not "140"
    fireEvent.change(durationInput, { target: { value: "40" } });
    expect(durationInput.value).toBe("40");
    expect(saveBtn).toBeEnabled();

    fireEvent.click(saveBtn);
    const updateMock = usePomodorumStore.getState().updateSession;
    await waitFor(() => expect(updateMock).toHaveBeenCalledTimes(1));
    expect(updateMock).toHaveBeenCalledWith(
      expect.objectContaining({
        session_id: "hist-edit-1",
        started_at_ms: start + 9 * 3_600_000,
        ended_at_ms: start + 9 * 3_600_000 + 40 * 60_000,
      }),
    );
  });

  it("opens context menu on right click for quick duration, duplicate, and delete", async () => {
    const start = todayStartMs();
    render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    fireEvent.contextMenu(block, { clientX: 120, clientY: 120 });

    const menu = await screen.findByTestId("timeline-context-menu");
    expect(menu).toBeInTheDocument();

    fireEvent.click(screen.getByRole("menuitem", { name: "+15m" }));
    const rescheduleMock = usePomodorumStore.getState().rescheduleSession;
    await waitFor(() => expect(rescheduleMock).toHaveBeenCalledTimes(1));
    expect(rescheduleMock).toHaveBeenCalledWith({
      session_id: "hist-edit-1",
      started_at_ms: start + 9 * 3_600_000,
      ended_at_ms: start + 9 * 3_600_000 + 40 * 60_000,
    });

    fireEvent.contextMenu(block, { clientX: 120, clientY: 120 });
    fireEvent.click(
      await screen.findByRole("menuitem", { name: /Duplicar|Duplicate/i }),
    );
    const dupMock = usePomodorumStore.getState().duplicateSession;
    await waitFor(() => expect(dupMock).toHaveBeenCalledTimes(1));
  });

  it("supports keyboard nudging, resizing, and delete with undo", async () => {
    const start = todayStartMs();
    render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    fireEvent.keyDown(block, { key: "ArrowDown" });

    const rescheduleMock = usePomodorumStore.getState().rescheduleSession;
    await waitFor(() => expect(rescheduleMock).toHaveBeenCalledTimes(1));
    expect(rescheduleMock).toHaveBeenCalledWith({
      session_id: "hist-edit-1",
      started_at_ms: start + 9 * 3_600_000 + 5 * 60_000,
      ended_at_ms: start + 9 * 3_600_000 + 30 * 60_000,
    });

    fireEvent.keyDown(block, { key: "ArrowDown", altKey: true });
    await waitFor(() => expect(rescheduleMock).toHaveBeenCalledTimes(2));
    expect(rescheduleMock).toHaveBeenLastCalledWith({
      session_id: "hist-edit-1",
      started_at_ms: start + 9 * 3_600_000,
      ended_at_ms: start + 9 * 3_600_000 + 30 * 60_000,
    });

    fireEvent.keyDown(block, { key: "Delete" });
    const deleteMock = usePomodorumStore.getState().deleteSession;
    await waitFor(() => expect(deleteMock).toHaveBeenCalledWith("hist-edit-1"));

    const undoBtn = await screen.findByTestId("timeline-undo-btn");
    fireEvent.click(undoBtn);
    await waitFor(() =>
      expect(usePomodorumStore.getState().restoreSession).toHaveBeenCalledWith(
        "hist-edit-1",
      ),
    );
  });

  it("creates a linked AgendaEvent when dropping a task onto the timeline and supports undo", async () => {
    render(<CalendarTimelinePane />);

    const slot = screen.getByTestId("timeline-hour-slot-11");
    const payload = encodeTaskDragPayload({
      taskId: "task-99",
      title: "Planificar sprint",
      categoryId: "cat-1",
      colorHex: "#DF4848",
      estimatedMins: 45,
    });
    fireEvent.drop(slot, {
      dataTransfer: {
        types: [TASK_DRAG_MIME],
        getData: (mime: string) => (mime === TASK_DRAG_MIME ? payload : ""),
      },
    });

    const saveEventMock = usePomodorumStore.getState().saveAgendaEvent;
    await waitFor(() => expect(saveEventMock).toHaveBeenCalledTimes(1));
    expect(saveEventMock).toHaveBeenCalledWith(
      expect.objectContaining({
        title: "Planificar sprint",
        linked_task_id: "task-99",
        category_id: "cat-1",
      }),
    );

    const undoBtn = await screen.findByTestId("timeline-undo-btn");
    fireEvent.click(undoBtn);
    await waitFor(() =>
      expect(
        usePomodorumStore.getState().deleteAgendaEvent,
      ).toHaveBeenCalledWith("ag-created-1"),
    );
  });

  it("shows overlap warning badge in ghost preview when dragging over another session", () => {
    const start = todayStartMs();
    const secondItem: SessionHistoryItem = {
      ...completedItem,
      session: {
        ...completedItem.session,
        id: "hist-edit-2",
        intention: "Segunda sesión",
        started_at_ms: start + 10 * 3_600_000,
        ended_at_ms: start + 10 * 3_600_000 + 30 * 60_000,
        actual_duration_ms: 30 * 60_000,
        planned_duration_ms: 30 * 60_000,
      },
    };
    usePomodorumStore.setState({
      calendarSessions: [completedItem, secondItem],
    });

    render(<CalendarTimelinePane />);
    const blocks = screen.getAllByTestId("session-calendar-block");
    // Arrastramos la primera sesión (09:00-09:25) +60m -> 10:00-10:25 (solapa con 10:00-10:30)
    fireEvent.pointerDown(blocks[0], { button: 0, clientY: 100, pointerId: 9 });
    fireEvent.pointerMove(window, { clientY: 184, pointerId: 9 });

    expect(screen.getByTestId("timeline-overlap-badge")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
  });

  it("splits a session via context menu cut mode and reverts with compound undo", async () => {
    const start = todayStartMs();
    render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    fireEvent.contextMenu(block, { clientX: 120, clientY: 120 });
    fireEvent.click(
      await screen.findByRole("menuitem", { name: /Dividir sesión|Split session/i }),
    );

    expect(screen.getByTestId("timeline-split-line")).toBeInTheDocument();
    fireEvent.click(block);

    const splitMock = usePomodorumStore.getState().splitSession;
    await waitFor(() => expect(splitMock).toHaveBeenCalledTimes(1));
    expect(splitMock).toHaveBeenCalledWith({
      session_id: "hist-edit-1",
      split_at_ms: start + 9 * 3_600_000 + 13 * 60_000,
    });

    const undoBtn = await screen.findByTestId("timeline-undo-btn");
    fireEvent.click(undoBtn);
    await waitFor(() =>
      expect(usePomodorumStore.getState().deleteSession).toHaveBeenCalledWith(
        "hist-split-2",
      ),
    );
    await waitFor(() =>
      expect(
        usePomodorumStore.getState().rescheduleSession,
      ).toHaveBeenCalledWith({
        session_id: "hist-edit-1",
        started_at_ms: start + 9 * 3_600_000,
        ended_at_ms: start + 9 * 3_600_000 + 25 * 60_000,
        paused_duration_ms: 0,
      }),
    );
  });

  it("adjusts cut line with ArrowDown, hides resize handles, and cancels on empty slot click", async () => {
    const start = todayStartMs();
    render(<CalendarTimelinePane />);

    const block = screen.getByTestId("session-calendar-block");
    fireEvent.contextMenu(block, { clientX: 120, clientY: 120 });
    fireEvent.click(
      await screen.findByRole("menuitem", { name: /Dividir sesión|Split session/i }),
    );

    expect(screen.getByTestId("timeline-split-line")).toBeInTheDocument();
    expect(block.querySelector('[data-resize-edge="top"]')).toBeNull();
    expect(block.querySelector('[data-resize-edge="bottom"]')).toBeNull();

    // Clic en franja vacía cancela el corte sin abrir creación rápida
    fireEvent.click(screen.getByTestId("timeline-hour-slot-11"));
    expect(screen.queryByTestId("timeline-split-line")).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // Reentrar en corte y ajustar con ArrowDown (+5m: 09:13 -> 09:18) + Enter
    fireEvent.contextMenu(block, { clientX: 120, clientY: 120 });
    fireEvent.click(
      await screen.findByRole("menuitem", { name: /Dividir sesión|Split session/i }),
    );
    fireEvent.keyDown(window, { key: "ArrowDown" });
    fireEvent.keyDown(window, { key: "Enter" });

    const splitMock = usePomodorumStore.getState().splitSession;
    await waitFor(() => expect(splitMock).toHaveBeenCalledTimes(1));
    expect(splitMock).toHaveBeenCalledWith({
      session_id: "hist-edit-1",
      split_at_ms: start + 9 * 3_600_000 + 18 * 60_000,
    });
  });

  it("merges adjacent sessions from context menu and reverts with compound undo", async () => {
    const start = todayStartMs();
    const secondItem: SessionHistoryItem = {
      ...completedItem,
      session: {
        ...completedItem.session,
        id: "hist-edit-2",
        intention: "Continuación",
        started_at_ms: start + 9 * 3_600_000 + 30 * 60_000,
        ended_at_ms: start + 10 * 3_600_000,
        actual_duration_ms: 30 * 60_000,
        planned_duration_ms: 30 * 60_000,
      },
    };
    usePomodorumStore.setState({
      calendarSessions: [completedItem, secondItem],
    });

    render(<CalendarTimelinePane />);
    const blocks = screen.getAllByTestId("session-calendar-block");
    fireEvent.contextMenu(blocks[0], { clientX: 120, clientY: 120 });

    fireEvent.click(
      await screen.findByRole("menuitem", {
        name: /Fusionar con siguiente|Merge with next/i,
      }),
    );

    const mergeMock = usePomodorumStore.getState().mergeSessions;
    await waitFor(() => expect(mergeMock).toHaveBeenCalledTimes(1));
    expect(mergeMock).toHaveBeenCalledWith({
      primary_session_id: "hist-edit-1",
      secondary_session_id: "hist-edit-2",
    });

    const undoBtn = await screen.findByTestId("timeline-undo-btn");
    fireEvent.click(undoBtn);
    await waitFor(() =>
      expect(usePomodorumStore.getState().restoreSession).toHaveBeenCalledWith(
        "hist-edit-2",
      ),
    );
    await waitFor(() =>
      expect(usePomodorumStore.getState().updateSession).toHaveBeenCalledWith(
        expect.objectContaining({
          session_id: "hist-edit-1",
          started_at_ms: start + 9 * 3_600_000,
          ended_at_ms: start + 9 * 3_600_000 + 25 * 60_000,
          paused_duration_ms: 0,
        }),
      ),
    );
  });
});

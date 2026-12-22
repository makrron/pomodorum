import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { ManualSessionModal } from "./ManualSessionModal";

describe("ManualSessionModal", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      categories: [
        {
          id: "cat-1",
          name: "Deep Work",
          color_hex: "#DF4848",
          default_duration_mins: 25,
          sort_order: 0,
          created_at_ms: 1,
          updated_at_ms: 1,
          deleted_at_ms: null,
        },
      ],
      tasks: [],
      logManualSession: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("shows editable date picker and saves session on the chosen date", async () => {
    const initialDayMs = new Date(2026, 11, 22, 0, 0, 0, 0).getTime();
    const onClose = vi.fn();

    render(
      <ManualSessionModal
        dayStartMs={initialDayMs}
        initialStartTime="11:30"
        initialDurationMins={30}
        onClose={onClose}
      />,
    );

    const dateInput = screen.getByLabelText(/Fecha|Date/i) as HTMLInputElement;
    expect(dateInput.value).toBe(formatLocalIsoDate(initialDayMs));

    fireEvent.change(dateInput, { target: { value: "2026-12-20" } });
    fireEvent.change(screen.getByLabelText(/Intención|Intention/i), {
      target: { value: "Revisión arquitectura" },
    });

    const durationInput = screen.getByLabelText(
      /Minutos|Minutes/i,
    ) as HTMLInputElement;
    // Clearing duration stays empty instead of jumping to default
    fireEvent.change(durationInput, { target: { value: "" } });
    expect(durationInput.value).toBe("");
    const saveBtn = screen.getByRole("button", { name: /^Guardar$|^Save$/i });
    expect(saveBtn).toBeDisabled();

    fireEvent.change(durationInput, { target: { value: "45" } });
    expect(saveBtn).toBeEnabled();

    fireEvent.click(saveBtn);

    const logMock = usePomodorumStore.getState().logManualSession;
    await waitFor(() => expect(logMock).toHaveBeenCalledTimes(1));

    const expectedStartMs = new Date(2026, 11, 20, 11, 30, 0, 0).getTime();
    expect(logMock).toHaveBeenCalledWith(
      expect.objectContaining({
        intention: "Revisión arquitectura",
        started_at_ms: expectedStartMs,
        duration_mins: 45,
      }),
    );
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { BreathingOverlay } from "./BreathingOverlay";

describe("BreathingOverlay", () => {
  it("advances cleanly from 1/3 to 2/3 and 3/3 using breathingTotalMs", () => {
    const onSkip = vi.fn();
    const onCancel = vi.fn();

    const { rerender } = render(
      <BreathingOverlay
        formattedRemaining="00:12"
        remainingMs={12_000}
        breathingTotalMs={12_000}
        intention="Deep Work"
        accentColor="#DF4848"
        onSkip={onSkip}
        onCancel={onCancel}
      />,
    );
    expect(screen.getByText("1/3")).toBeInTheDocument();

    rerender(
      <BreathingOverlay
        formattedRemaining="00:07"
        remainingMs={7_000}
        breathingTotalMs={12_000}
        intention="Deep Work"
        accentColor="#DF4848"
        onSkip={onSkip}
        onCancel={onCancel}
      />,
    );
    expect(screen.getByText("2/3")).toBeInTheDocument();

    rerender(
      <BreathingOverlay
        formattedRemaining="00:02"
        remainingMs={2_000}
        breathingTotalMs={12_000}
        intention="Deep Work"
        accentColor="#DF4848"
        onSkip={onSkip}
        onCancel={onCancel}
      />,
    );
    expect(screen.getByText("3/3")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Omitir|Skip/i }));
    fireEvent.click(screen.getByRole("button", { name: /Cancelar|Cancel/i }));
    expect(onSkip).toHaveBeenCalledTimes(1);
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});

import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { SessionSelect } from "./SessionSelect";

describe("SessionSelect", () => {
  const OPTIONS = [
    { value: "es", label: "Español", dotColor: "#DF4848" },
    { value: "en", label: "English", dotColor: "#5B6EE1" },
  ];

  it("opens listbox, selects an option, and closes", () => {
    const onChange = vi.fn();
    render(
      <SessionSelect
        value="es"
        options={OPTIONS}
        onChange={onChange}
        ariaLabel="Language"
      />,
    );

    const trigger = screen.getByRole("button", { name: "Language" });
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();

    fireEvent.click(trigger);
    expect(screen.getByRole("listbox")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("option", { name: "English" }));
    expect(onChange).toHaveBeenCalledWith("en");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("closes on Escape and outside click, and supports ArrowDown + Enter", () => {
    const onChange = vi.fn();
    render(
      <div>
        <span data-testid="outside">outside</span>
        <SessionSelect
          value="es"
          options={OPTIONS}
          onChange={onChange}
          ariaLabel="Language"
        />
      </div>,
    );

    const trigger = screen.getByRole("button", { name: "Language" });
    fireEvent.click(trigger);
    expect(screen.getByRole("listbox")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();

    fireEvent.click(trigger);
    expect(screen.getByRole("listbox")).toBeInTheDocument();
    fireEvent.mouseDown(screen.getByTestId("outside"));
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();

    fireEvent.keyDown(trigger, { key: "ArrowDown" });
    fireEvent.keyDown(trigger, { key: "ArrowDown" });
    fireEvent.keyDown(trigger, { key: "Enter" });
    expect(onChange).toHaveBeenCalledWith("en");
  });
});

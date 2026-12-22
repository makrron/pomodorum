import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { usePomodorumStore } from "../store/usePomodorumStore";
import { AgendaView } from "./AgendaView";
import { AppShell } from "./AppShell";
import { CategoriesModal } from "./CategoriesModal";
import { QuickCaptureModal } from "./QuickCaptureModal";

describe("UI polish & responsive fixes (#20)", () => {
  beforeEach(() => {
    usePomodorumStore.setState({
      categoriesModalOpen: false,
      quickCaptureOpen: false,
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
      agendaItems: [],
      agendaEvents: [],
      agendaExternalEvents: [],
      tasks: [],
      timeBudget: null,
    });
  });

  it("renders Archive icon instead of Trash2 in CategoriesModal (V8)", () => {
    usePomodorumStore.setState({ categoriesModalOpen: true });
    const { container } = render(<CategoriesModal />);

    const archiveBtn = screen.getByRole("button", {
      name: "Archivar Deep Work",
    });
    expect(archiveBtn.querySelector("svg.lucide-archive")).toBeInTheDocument();
    expect(container.querySelector("svg.lucide-trash-2")).not.toBeInTheDocument();
  });

  it("renders concise placeholder in QuickCaptureModal (V9)", () => {
    usePomodorumStore.setState({ quickCaptureOpen: true });
    render(<QuickCaptureModal />);

    expect(
      screen.getByPlaceholderText("¿Qué quieres capturar para hoy?"),
    ).toBeInTheDocument();
  });

  it("exposes mobile/narrow utility toolbar actions in AppShell (V11)", () => {
    const openCaptureSpy = vi.fn();
    const openPaletteSpy = vi.fn();
    const openImportSpy = vi.fn();
    const openCatsSpy = vi.fn();
    const toggleMiniSpy = vi.fn().mockResolvedValue(undefined);
    const toggleThemeSpy = vi.fn();

    usePomodorumStore.setState({
      setQuickCaptureOpen: openCaptureSpy,
      setCommandPaletteOpen: openPaletteSpy,
      setImportPlanModalOpen: openImportSpy,
      setCategoriesModalOpen: openCatsSpy,
      toggleMiniTimer: toggleMiniSpy,
      toggleDarkMode: toggleThemeSpy,
    });

    const { container } = render(
      <AppShell>
        <div>Body</div>
      </AppShell>,
    );

    const mobileHeader = container.querySelector("header");
    expect(mobileHeader).toBeInTheDocument();
    const buttons = mobileHeader?.querySelectorAll("button") ?? [];
    expect(buttons.length).toBe(6);

    for (const btn of buttons) {
      fireEvent.click(btn);
    }
    expect(openCaptureSpy).toHaveBeenCalledWith(true);
    expect(openPaletteSpy).toHaveBeenCalledWith(true);
    expect(openImportSpy).toHaveBeenCalledWith(true, "import");
    expect(openCatsSpy).toHaveBeenCalledWith(true);
    expect(toggleMiniSpy).toHaveBeenCalledTimes(1);
    expect(toggleThemeSpy).toHaveBeenCalledTimes(1);
  });

  it("uses scrollable min-h-full layout in AgendaView for narrow viewports (V2)", () => {
    const { container } = render(<AgendaView />);
    const root = container.firstElementChild as HTMLElement | null;
    expect(root?.className).toContain("min-h-full");
    expect(root?.className).toContain("lg:h-full");
  });
});

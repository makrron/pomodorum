import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { UpdaterCard } from "./UpdaterCard";
import { pomodorumApi, type PomodorumApi } from "../lib/ipc";

describe("UpdaterCard", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("muestra que está al día cuando no hay actualización", async () => {
    vi.spyOn(
      pomodorumApi as Required<Pick<PomodorumApi, "checkForUpdates">>,
      "checkForUpdates",
    ).mockResolvedValueOnce({
      current_version: "0.2.1",
      available: false,
      latest_version: null,
      release_notes: null,
      published_at: null,
      release_url: "https://github.com/makrron/pomodorum/releases",
      can_install_in_app: true,
      unsupported_reason: null,
    });

    render(<UpdaterCard />);

    fireEvent.click(
      screen.getByRole("button", { name: "Buscar actualizaciones" }),
    );

    await waitFor(() => {
      expect(screen.getByText("Versión actual: v0.2.1")).toBeInTheDocument();
      expect(
        screen.getByText("Tienes la última versión disponible."),
      ).toBeInTheDocument();
    });
  });

  it("permite instalar en 1 clic cuando hay nueva versión soportada", async () => {
    vi.spyOn(
      pomodorumApi as Required<Pick<PomodorumApi, "checkForUpdates">>,
      "checkForUpdates",
    ).mockResolvedValueOnce({
      current_version: "0.2.1",
      available: true,
      latest_version: "0.2.2",
      release_notes: "Auto-updater listo",
      published_at: null,
      release_url: "https://github.com/makrron/pomodorum/releases",
      can_install_in_app: true,
      unsupported_reason: null,
    });
    const installSpy = vi
      .spyOn(
        pomodorumApi as Required<Pick<PomodorumApi, "installAvailableUpdate">>,
        "installAvailableUpdate",
      )
      .mockResolvedValueOnce(undefined);

    render(<UpdaterCard />);

    fireEvent.click(
      screen.getByRole("button", { name: "Buscar actualizaciones" }),
    );

    const installBtn = await screen.findByRole("button", {
      name: "Actualizar y reiniciar",
    });
    expect(screen.getByText("Nueva versión v0.2.2 disponible")).toBeInTheDocument();
    fireEvent.click(installBtn);

    await waitFor(() => {
      expect(installSpy).toHaveBeenCalledTimes(1);
    });
  });

  it("muestra enlace a releases cuando el paquete Linux (.deb/.rpm) no soporta 1-click", async () => {
    vi.spyOn(
      pomodorumApi as Required<Pick<PomodorumApi, "checkForUpdates">>,
      "checkForUpdates",
    ).mockResolvedValueOnce({
      current_version: "0.2.1",
      available: true,
      latest_version: "0.2.2",
      release_notes: null,
      published_at: null,
      release_url: "https://github.com/makrron/pomodorum/releases",
      can_install_in_app: false,
      unsupported_reason:
        "En Linux la actualización automática en 1 clic solo aplica a AppImage.",
    });
    const openSpy = vi
      .spyOn(
        pomodorumApi as Required<Pick<PomodorumApi, "openExternalUrl">>,
        "openExternalUrl",
      )
      .mockResolvedValueOnce(undefined);

    render(<UpdaterCard />);
    fireEvent.click(
      screen.getByRole("button", { name: "Buscar actualizaciones" }),
    );

    const releasesBtn = await screen.findByRole("button", {
      name: "Ver releases",
    });
    expect(
      screen.queryByRole("button", { name: "Actualizar y reiniciar" }),
    ).not.toBeInTheDocument();
    fireEvent.click(releasesBtn);
    expect(openSpy).toHaveBeenCalledWith(
      "https://github.com/makrron/pomodorum/releases",
    );
  });
});

import { afterEach, describe, expect, it } from "vitest";

import { formatIpcError } from "./ipcError";

describe("formatIpcError", () => {
  afterEach(() => {
    document.documentElement.lang = "es";
  });

  it("localizes known Spanish domain errors when UI language is English", () => {
    document.documentElement.lang = "en";
    expect(
      formatIpcError({
        message:
          "no se puede restaurar una copia de seguridad mientras hay una sesión activa",
      }),
    ).toBe("Cannot restore a backup while a session is active.");

    expect(
      formatIpcError(
        "no se puede modificar el horario de la sesión actualmente activa",
      ),
    ).toBe("Cannot edit the schedule of the currently active session.");
  });

  it("preserves original Spanish message when UI language is Spanish", () => {
    document.documentElement.lang = "es";
    expect(
      formatIpcError(
        "no se puede restaurar una copia de seguridad mientras hay una sesión activa",
      ),
    ).toBe(
      "no se puede restaurar una copia de seguridad mientras hay una sesión activa",
    );
  });
});

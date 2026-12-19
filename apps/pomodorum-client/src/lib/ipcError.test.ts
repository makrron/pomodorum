import { describe, expect, it } from "vitest";

import { formatIpcError } from "./ipcError";

describe("formatIpcError", () => {
  it("extrae message desde un objeto plano IpcError de Tauri", () => {
    expect(
      formatIpcError({
        message: "error emparejando con servidor (401 Unauthorized): Secreto de emparejamiento incorrecto",
      }),
    ).toBe(
      "error emparejando con servidor (401 Unauthorized): Secreto de emparejamiento incorrecto",
    );
  });

  it("extrae error desde un payload HTTP con campo error", () => {
    expect(formatIpcError({ error: "Bearer token requerido" })).toBe(
      "Bearer token requerido",
    );
  });

  it("formatea Error, string y objetos arbitrarios sin devolver [object Object]", () => {
    expect(formatIpcError(new Error("fallo de red"))).toBe("fallo de red");
    expect(formatIpcError("timeout al conectar")).toBe("timeout al conectar");
    const serialized = formatIpcError({ code: 401 });
    expect(serialized).not.toBe("[object Object]");
    expect(serialized).toContain("401");
  });

  it("devuelve un fallback limpio para objetos vacíos, null y undefined", () => {
    expect(formatIpcError({})).toBe("Error desconocido");
    expect(formatIpcError(null)).toBe("null");
    expect(formatIpcError(undefined)).toBe("undefined");
  });
});

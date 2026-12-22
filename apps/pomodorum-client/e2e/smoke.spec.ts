import { expect, test } from "@playwright/test";

test.describe("Pomodorum Web Preview E2E Smoke", () => {
  test("boots cleanly, runs a focus session lifecycle, and navigates core views without console errors", async ({
    page,
  }) => {
    const consoleErrors: string[] = [];
    const pageErrors: string[] = [];

    page.on("console", (msg) => {
      if (msg.type() === "error") {
        consoleErrors.push(msg.text());
      }
    });
    page.on("pageerror", (err) => {
      pageErrors.push(err.message);
    });

    await page.goto("/");

    // Core Focus view renders the interactive Session Dial
    const dial = page.getByRole("slider");
    await expect(dial).toBeVisible({ timeout: 10_000 });

    // Enter intention and start a focus session
    const intentionInput = page.getByRole("textbox", {
      name: /Session intention|Intención de la sesión/i,
    });
    if (await intentionInput.isVisible()) {
      await intentionInput.fill("E2E smoke check");
    }

    await page
      .getByRole("button", { name: /START SESSION|INICIAR SESIÓN/i })
      .click();

    // Skip pre-session breathing overlay if enabled by default preferences
    const skipBreathing = page.getByRole("button", {
      name: /SKIP BREATHE|OMITIR RESPIRACIÓN/i,
    });
    if (await skipBreathing.isVisible({ timeout: 2_000 }).catch(() => false)) {
      await skipBreathing.click();
    }

    // Active focus session controls: Pause -> Resume -> Finish/Abandon
    const pauseBtn = page.getByRole("button", { name: /^Pause$|^Pausar$/i });
    await expect(pauseBtn).toBeVisible({ timeout: 5_000 });
    await pauseBtn.click();

    const resumeBtn = page.getByRole("button", {
      name: /^Resume$|^Reanudar$/i,
    });
    await expect(resumeBtn).toBeVisible({ timeout: 5_000 });
    await resumeBtn.click();

    await page
      .getByRole("button", {
        name: /Finish or abandon session|Finalizar o abandonar sesión/i,
      })
      .click();

    const abandonBtn = page.getByRole("button", {
      name: /^Abandon Session$|^Abandonar sesión$/i,
    });
    await expect(abandonBtn).toBeVisible({ timeout: 5_000 });
    await abandonBtn.click();

    await expect(
      page.getByRole("button", { name: /START SESSION|INICIAR SESIÓN/i }),
    ).toBeVisible({ timeout: 5_000 });

    // Navigate across main rail views
    const aside = page.locator("aside");
    for (const label of [
      /^Agenda$/i,
      /^Tasks$|^Tareas$/i,
      /^Analytics$|^Analítica$/i,
      /^Notes$|^Notas$/i,
      /^Settings$|^Ajustes$/i,
      /^Focus$|^Enfoque$/i,
    ]) {
      await aside.getByRole("button", { name: label }).click();
      await expect(page.locator("main")).toBeVisible();
    }

    // Command Palette opens via Ctrl+K and closes on Escape
    await page.keyboard.press("Control+k");
    const palette = page.getByRole("dialog");
    await expect(palette).toBeVisible({ timeout: 3_000 });
    const paletteInput = palette.locator("input[type='text']");
    await expect(paletteInput).toBeFocused({ timeout: 3_000 });
    await paletteInput.press("Escape");
    await expect(palette).toBeHidden({ timeout: 3_000 });

    expect(pageErrors, `Uncaught page errors: ${pageErrors.join("; ")}`).toEqual(
      [],
    );
    expect(
      consoleErrors,
      `Console errors: ${consoleErrors.join("; ")}`,
    ).toEqual([]);
  });
});

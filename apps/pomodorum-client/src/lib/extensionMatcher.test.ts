import { describe, expect, it } from "vitest";

import {
  evaluateUrl,
  formatRemaining,
  formatRuleLabel,
  normalizeHost,
  parsePairUri,
  trimTrailingChar,
} from "../../../pomodorum-extension/matcher.js";
import { trimTrailingChar as trimTrailingCharTs } from "./stringUtils";

describe("pomodorum-extension matcher", () => {
  it("parses valid pairing URIs and rejects malformed ones", () => {
    expect(
      parsePairUri(
        "pomodorum-ext://127.0.0.1:47821?token=abcdef0123456789abcdef0123456789",
      ),
    ).toEqual({
      port: 47821,
      token: "abcdef0123456789abcdef0123456789",
    });
    expect(parsePairUri("http://127.0.0.1:47821?token=1234567890abcdef")).toBeNull();
    expect(parsePairUri("pomodorum-ext://evil.com:47821?token=1234567890abcdef")).toBeNull();
    expect(parsePairUri("pomodorum-ext://127.0.0.1:47821?token=short")).toBeNull();
  });

  it("evaluates path rules, allowlists, and local hosts", () => {
    const state = {
      active: true,
      rules: [
        { host: "youtube.com", path_prefix: "/shorts", allow: false },
        { host: "reddit.com", path_prefix: null, allow: false },
        { host: "reddit.com", path_prefix: "/r/rust", allow: true },
      ],
    };

    expect(evaluateUrl("https://www.youtube.com/shorts/xyz", state).blocked).toBe(true);
    expect(evaluateUrl("https://www.youtube.com/watch?v=1", state).blocked).toBe(false);
    expect(evaluateUrl("https://www.youtube.com/shortcuts", state).blocked).toBe(false);

    // Allowlist overrides domain block
    expect(evaluateUrl("https://www.reddit.com/r/rust/comments/1", state).blocked).toBe(false);
    expect(evaluateUrl("https://www.reddit.com/r/all", state).blocked).toBe(true);

    // Local hosts & internal URLs are never blocked
    expect(evaluateUrl("http://127.0.0.1:47821/v1/state", state).blocked).toBe(false);
    expect(evaluateUrl("http://git.example.test:8443", state).blocked).toBe(false);
    expect(evaluateUrl("chrome://extensions", state).blocked).toBe(false);
  });

  it("formats hosts, rule labels, and remaining countdown cleanly", () => {
    expect(normalizeHost("https://WWW.YouTube.com/watch")).toBe("www.youtube.com");
    expect(normalizeHost("localhost")).toBeNull();
    expect(formatRemaining(65_000)).toBe("01:05");
    expect(formatRuleLabel({ host: "youtube.com", path_prefix: "/shorts", allow: false })).toBe(
      "youtube.com/shorts",
    );
    expect(formatRuleLabel({ host: "reddit.com", path_prefix: "/r/rust", allow: true })).toBe(
      "!reddit.com/r/rust",
    );
  });

  it("handles adversarial long trailing-char inputs in linear time without ReDoS", () => {
    const longDots = `example.com${".".repeat(50_000)}`;
    const longSlashes = `/shorts${"/".repeat(50_000)}`;
    const longPadding = `abc123${"=".repeat(50_000)}`;

    expect(trimTrailingChar(longDots, ".")).toBe("example.com");
    expect(trimTrailingChar(longSlashes, "/")).toBe("/shorts");
    expect(trimTrailingChar("", "/")).toBe("");
    expect(trimTrailingChar("no-trailing", "/")).toBe("no-trailing");

    expect(trimTrailingCharTs(longPadding, "=")).toBe("abc123");
    expect(trimTrailingCharTs(longSlashes, "/")).toBe("/shorts");
    expect(trimTrailingCharTs("", "=")).toBe("");
    expect(trimTrailingCharTs("clean", "=")).toBe("clean");

    expect(normalizeHost(`*.${longDots}`)).toBe("example.com");
    expect(
      evaluateUrl(`https://www.youtube.com${longSlashes}`, {
        active: true,
        rules: [{ host: "youtube.com", path_prefix: "/shorts", allow: false }],
      }).blocked,
    ).toBe(true);
  });
});

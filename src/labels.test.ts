import source from "../crates/core/src/keys.rs?raw";
import { expect, test } from "vitest";
import { comboName, KEY_CODES, sortKeys, summary } from "./labels";
import type { Config, Profile } from "./types";

test("offers exactly the keys the core can send", () => {
  const core = [...source.matchAll(/^ {4}k\("(\w+)"/gm)].map((m) => m[1]);
  expect([...KEY_CODES].sort()).toEqual(core.sort());
});

test("puts modifiers first", () => {
  expect(comboName(sortKeys(["KeyP", "ShiftLeft", "ControlLeft"]))).toBe("左 Shift + 左 Ctrl + P");
});

test("summarises a binding", () => {
  const p = { bindings: { a: { press: { type: "keys", keys: ["Enter"] }, hold: { type: "voice" }, double: { type: "none" } } } } as unknown as Profile;
  const c = { profiles: [p] } as Config;
  expect(summary(p, "a", c)).toBe("Enter，按住：语音输入");
  expect(summary(p, "b", c)).toBe("—");
});

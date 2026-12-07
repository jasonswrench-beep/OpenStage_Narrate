import { test } from "node:test";
import assert from "node:assert/strict";
import { commandHeld, keysFor } from "./keys.ts";
import { waveKeys } from "./editview.ts";

test("Windows uses Ctrl, a Mac uses Command", () => {
  const win = keysFor("Win32");
  const mac = keysFor("MacIntel");
  assert.equal(win.mod, "Ctrl");
  assert.equal(mac.mod, "Cmd");
  assert.equal(win.aria, "Control");
  assert.equal(mac.aria, "Meta");
  assert.equal(mac.redo, "Cmd+Shift+Z");
  assert.equal(win.system, "Windows");
  assert.equal(mac.system, "macOS");
});

test("the command key is Ctrl on Windows and Command on a Mac, never the other", () => {
  const win = keysFor("Win32");
  const mac = keysFor("MacIntel");
  assert.equal(commandHeld({ ctrlKey: true, metaKey: false }, win), true);
  assert.equal(commandHeld({ ctrlKey: false, metaKey: true }, win), false);
  assert.equal(commandHeld({ ctrlKey: false, metaKey: true }, mac), true);
  assert.equal(commandHeld({ ctrlKey: true, metaKey: false }, mac), false, "Ctrl with arrows switches desktops on a Mac");
});

test("the waveform's help names the platform's keys", () => {
  const words = (platform: string) => waveKeys(keysFor(platform)).map(([k, w]) => `${k} ${w}`).join("; ");
  assert.match(words("Win32"), /with Ctrl, a second/);
  assert.match(words("Win32"), /Ctrl\+Z, Ctrl\+Y/);
  assert.match(words("MacIntel"), /with Cmd, a second/);
  assert.match(words("MacIntel"), /Cmd\+Z, Cmd\+Shift\+Z/);
  assert.doesNotMatch(words("MacIntel"), /Ctrl/);
});

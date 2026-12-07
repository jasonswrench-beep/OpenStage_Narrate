// The platform's command key and its words (docs/macos-port.md, item 10). On a Mac the shortcuts use Command where
// Windows uses Ctrl: Ctrl with the arrow keys switches desktops there, and Cmd+O, Cmd+Z and Cmd+Shift+Z are what a Mac
// user expects. Pure, so it is tested under Node; the page reads its platform once.

export interface Keys {
  /** Whether this is a Mac. */
  mac: boolean;
  /** The command key in words, for help lines: "Ctrl" or "Cmd". */
  mod: string;
  /** The command key as `aria-keyshortcuts` names it: "Control" or "Meta". */
  aria: string;
  /** Redo, in words and for `aria-keyshortcuts`. */
  redo: string;
  redoAria: string;
  /** The system, as the device lists name its default ("The Windows default", "The macOS default"). */
  system: string;
}

/** The keys for a platform string (`navigator.platform`, or the user agent when that is empty). */
export function keysFor(platform: string): Keys {
  const mac = /Mac|iPhone|iPad/i.test(platform);
  return mac
    ? { mac, mod: "Cmd", aria: "Meta", redo: "Cmd+Shift+Z", redoAria: "Meta+Shift+Z", system: "macOS" }
    : { mac, mod: "Ctrl", aria: "Control", redo: "Ctrl+Y", redoAria: "Control+Y", system: "Windows" };
}

/** This page's keys. */
export const KEYS: Keys = keysFor(typeof navigator === "undefined" ? "" : navigator.platform || navigator.userAgent || "");

/** Whether the platform's command key is held (Ctrl on Windows, Command on a Mac). */
export function commandHeld(e: { ctrlKey: boolean; metaKey: boolean }, k: Keys = KEYS): boolean {
  return k.mac ? e.metaKey : e.ctrlKey;
}

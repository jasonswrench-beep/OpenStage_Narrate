import { execFileSync, spawn } from "node:child_process";

// Drives an NSIS installer through its own pages for the installer tests (8.06), with installer-pages.ps1.

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (command) => execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();

/** Runs an installer through its own pages, as a person would, with the window on the second screen
 * (`installer-pages.ps1` reads and presses them). Each page is read and recorded before one button is pressed, and
 * the next press waits for the page to change. A window of a program the installer starts (the older version's
 * uninstaller, on "Uninstall before installing") is driven the same way. Every choice is left as offered, but for
 * "Run OpenStage Narrate" on the last page, unticked: the script starts the program itself. The program's own licence
 * (Apache 2.0) is accepted with "I Agree". */
export async function installByPages(setup, { keepOld = false, limit = 180000, answer = {} } = {}) {
  const helper = decodeURIComponent(new URL("installer-pages.ps1", import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, "$1");
  const t = Date.now();
  const child = spawn(setup, [], { stdio: "ignore" });
  const page = (pid, ...args) => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", helper, "-ProcessId", String(pid), ...args], { encoding: "utf8" }).trim();
  const children = () => {
    const out = ps(`@(Get-CimInstance Win32_Process -Filter "ParentProcessId=${child.pid}" | Select-Object -ExpandProperty ProcessId) -join ","`);
    return out ? out.split(",").map(Number) : [];
  };
  /** The window in front: a program the installer started, if it shows one, otherwise the installer's own. */
  const front = () => {
    for (const pid of [...children(), child.pid]) {
      try {
        const r = JSON.parse(page(pid, "-Read"));
        if (r.window) return { pid, r, by: pid === child.pid ? "installer" : "a program it started" };
      } catch {}
    }
    return null;
  };
  const sigOf = (r) => JSON.stringify([r.window, r.texts, r.buttons.map((b) => b.name + b.enabled), r.options]);
  const seen = [];
  let last = "";
  while (child.exitCode === null && Date.now() - t < limit) {
    const f = front();
    if (!f) {
      await wait(200);
      continue;
    }
    const { pid, r, by } = f;
    const sig = sigOf(r);
    if (sig !== last) {
      page(pid, "-Place");
      seen.push({ by, window: r.window.trim(), texts: r.texts, buttons: r.buttons.filter((b) => b.enabled).map((b) => b.name), options: r.options, pressed: null });
      last = sig;
    }
    const can = (name) => r.buttons.some((b) => b.enabled && b.name.startsWith(name));
    const keep = r.options.find((o) => o.kind === "radio" && o.name.startsWith("Do not uninstall"));
    if (keepOld && keep && !keep.on) {
      page(pid, "-Toggle", "Do not uninstall");
      seen.at(-1).chose = keep.name;
      last = "";
      continue;
    }
    let press = null;
    if (can("Finish")) {
      const run = r.options.find((o) => o.kind === "check" && o.name.startsWith("Run"));
      if (run?.on) {
        page(pid, "-Toggle", "Run");
        seen.at(-1).unticked = run.name;
        last = "";
        continue;
      }
      press = "Finish";
    } else if (can("I Agree")) press = "I Agree";
    else if (can("Install")) press = "Install";
    else if (can("Uninstall")) press = "Uninstall";
    else if (can("Next")) press = "Next";
    else if (can("Close")) press = "Close";
    else if (can("OK")) press = "OK";
    // A message box the test means to see: the button to answer it with, by the box's words.
    for (const [words, button] of Object.entries(answer)) if (r.texts.some((w) => w.includes(words)) && can(button)) press = button;
    if (!press) {
      await wait(250);
      continue;
    }
    try {
      page(pid, "-Press", press);
    } catch {
      // The page changed between reading and pressing: read it again.
      last = "";
      seen.pop();
      continue;
    }
    seen.at(-1).pressed = press;
    for (let i = 0; i < 100 && child.exitCode === null; i++) {
      await wait(100);
      const n = front();
      if (!n || sigOf(n.r) !== sig) break;
    }
  }
  for (let i = 0; i < 100 && child.exitCode === null; i++) await wait(100);
  return { seconds: (Date.now() - t) / 1000, code: child.exitCode, pages: seen };
}

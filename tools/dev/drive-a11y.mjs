import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Test windows go on the second screen, or on the first with NARRATE_TEST_SCREEN=1 (when the second is in use).
const SCREEN = process.env.NARRATE_TEST_SCREEN === "1" ? "100, 60" : "47, -1040";

// Checklist 8.05, the parts a script can measure, on every screen of the window (the booth apart: opening it lists the
// inputs, so it is run only with the owner's go-ahead, with --booth and the generated test signal):
//   1. the suite's accessibility checker (openstage-a11y, A11Y-1) on a standalone copy of the page;
//   2. the keyboard: Tab goes round every control and back to the start (no trap), each control the keyboard reaches
//      shows where it is, and none that can be used is left out;
//   3. text scaling: the page laid out at 200% and 400% (a 1200-pixel window seen 600 and 300 pixels wide): nothing
//      wider than the window, and no words cut off;
//   4. focus after closing a panel: on its button, not lost to the page.
// A development build (dev_* commands) with a fresh WebView2 data folder and a DevTools port, on the second screen. The
// book is `narrate-project demo-book` (generated audio); nothing is played. The owner's recent list is put back.
//   node tools/dev/drive-a11y.mjs DEBUG-EXE PROJECT PORT OUT-FOLDER CHECKER-EXE [--booth]

const [exe, project, port, outDir, checker, boothFlag] = process.argv.slice(2);
const withBooth = boothFlag === "--booth";
const appData = join(process.env.APPDATA, "com.openstageauthor.narrate");
const recentFile = join(appData, "recent-projects.json");
const recentBefore = existsSync(recentFile) ? readFileSync(recentFile) : null;
const webview = join(process.env.TEMP, `narrate-a11y-webview-${process.pid}`);
const manuscript = decodeURIComponent(new URL("../../fixtures/benchmark/the-lamplighters-ledger.md", import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, "$1");
const css = readFileSync(new URL("../../app/web/style.css", import.meta.url), "utf8");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};
mkdirSync(outDir, { recursive: true });

let proc = null;
let ws = null;
let id = 0;
const pending = new Map();
const send = (method, params = {}) => new Promise((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
const ev = async (expression) => {
  const d = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (d.result.exceptionDetails) throw new Error(JSON.stringify(d.result.exceptionDetails).slice(0, 400));
  return d.result.result.value;
};
const inv = async (cmd, args) => {
  const r = await ev(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})}).then(r => JSON.stringify(r ?? null), e => "ERROR " + e)`);
  if (r.startsWith("ERROR")) throw new Error(`${cmd}: ${r}`);
  return JSON.parse(r);
};
const until = async (expr, ms) => {
  for (let t = 0; t < ms; t += 100) {
    if (await ev(expr)) return true;
    await wait(100);
  }
  return false;
};
const click = (words, scope = "body") => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope + " button")})].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && !e.disabled && e.offsetParent !== null); if (!b) return false; b.click(); return true; })()`);
const KEYS = { Tab: [9, "Tab"], Enter: [13, "Enter"], Escape: [27, "Escape"] };
async function press(key, shift = false) {
  const [vk, code] = KEYS[key];
  const base = { key, code, windowsVirtualKeyCode: vk, modifiers: shift ? 8 : 0 };
  await send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...base });
  if (key === "Enter") await send("Input.dispatchKeyEvent", { type: "char", text: "\r", ...base });
  await send("Input.dispatchKeyEvent", { type: "keyUp", ...base });
}

/** Describes the focused element in a few words, for the report. */
const FOCUSED = `(() => { const e = document.activeElement; if (!e || e === document.body) return "the page"; const name = (e.getAttribute("aria-label") || e.labels?.[0]?.textContent || e.textContent || e.getAttribute("title") || e.id || "").trim().replace(/\\s+/g, " ").slice(0, 50); return e.tagName.toLowerCase() + (e.getAttribute("role") ? "[" + e.getAttribute("role") + "]" : "") + (name ? " “" + name + "”" : ""); })()`;

// ---- 1. The checker -----------------------------------------------------------------------------------------------

async function snapshot(name) {
  const html = await ev(`(() => { const css = ${JSON.stringify(css)}; const doc = document.documentElement.cloneNode(true); doc.querySelectorAll("script, link[rel=stylesheet]").forEach(n => n.remove()); const st = document.createElement("style"); st.textContent = css; doc.querySelector("head").append(st); return "<!doctype html>" + String.fromCharCode(10) + doc.outerHTML; })()`);
  const file = join(outDir, `${name}.html`);
  writeFileSync(file, html);
  const json = JSON.parse(execFileSync(checker, ["check", file, "--json"], { encoding: "utf8", maxBuffer: 64 << 20 }));
  writeFileSync(join(outDir, `${name}.a11y.json`), JSON.stringify(json, null, 2));
  const fails = (json.findings ?? json.results ?? []).filter((f) => f.status === "fail");
  const review = (json.findings ?? json.results ?? []).filter((f) => f.status === "needs-review" || f.status === "needsReview");
  const where = (f) => `${f.rule} at ${f.where?.element ?? ""}: ${(f.message ?? "").slice(0, 90)}`;
  check(`${name}: the checker finds no failure`, json.summary.fail === 0, `${json.summary.fail} failure(s), ${json.summary.needsReview} to review${fails.length ? "; " + fails.slice(0, 6).map(where).join(" | ") : ""}${review.length ? "; review: " + review.slice(0, 4).map(where).join(" | ") : ""}`);
}

// ---- 2. The keyboard ----------------------------------------------------------------------------------------------

async function keyboard(name) {
  await ev(`(() => { document.activeElement?.blur?.(); window.scrollTo(0, 0); })()`);
  // Each control is known by its key, id or words, which survive the page being drawn again during the walk.
  // Two controls with the same words are told apart by their order on the page.
  const SIG = `(e) => { const base = (x) => x.dataset.key ? "key " + x.dataset.key : x.id ? "id " + x.id : x.tagName.toLowerCase() + " " + (x.getAttribute("aria-label") || x.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 80); const b = base(e); return b + " #" + [...document.querySelectorAll(e.tagName)].filter(x => base(x) === b).indexOf(e); }`;
  // From the top of the page, Tab round until the first control comes back.
  const seen = [];
  const names = [];
  const noRing = [];
  let first = null;
  let cycled = false;
  for (let i = 0; i < 600; i++) {
    await press("Tab");
    const r = await ev(`(() => { const e = document.activeElement; if (!e || e === document.body) return null; const s = getComputedStyle(e); const ring = (s.outlineStyle !== "none" && parseFloat(s.outlineWidth) > 0) || (s.boxShadow && s.boxShadow !== "none"); return { n: (${SIG})(e), ring, what: ${FOCUSED} }; })()`);
    if (!r) continue;
    if (first === null) first = r.n;
    else if (r.n === first) {
      cycled = true;
      break;
    }
    if (!seen.includes(r.n)) {
      seen.push(r.n);
      names.push(r.what);
      if (!r.ring) noRing.push(r.what);
    }
  }
  check(`${name}: Tab goes round every control and back (no trap)`, cycled, `${seen.length} stops${cycled ? "" : ": " + names.join(", ").slice(0, 600)}`);
  check(`${name}: every control the keyboard reaches shows where it is`, noRing.length === 0, noRing.slice(0, 8).join(", "));
  const missed = await ev(`(() => { const seen = new Set(${JSON.stringify(seen)}); return [...document.querySelectorAll("button, input, select, textarea, a[href], summary, [tabindex]")].filter(e => { if (e.disabled || seen.has((${SIG})(e))) return false; if (e.getAttribute("tabindex") === "-1") return false; if (e.closest("[hidden], [inert]")) return false; if (e.tagName !== "SUMMARY" && e.closest("details:not([open])")) return false; if (e.type === "radio" && !e.checked && document.querySelector('input[type=radio][name="' + e.name + '"]:checked')) return false; const r = e.getBoundingClientRect(); if (r.width === 0 && r.height === 0) return false; const s = getComputedStyle(e); return s.visibility !== "hidden" && s.display !== "none"; }).map(e => { const n = (e.getAttribute("aria-label") || e.textContent || e.id || "").trim().replace(/\\s+/g, " ").slice(0, 40); return e.tagName.toLowerCase() + (n ? " “" + n + "”" : ""); }); })()`);
  check(`${name}: no control left out of the Tab order`, missed.length === 0, missed.slice(0, 8).join(", "));
}

// ---- 3. Text scaling ----------------------------------------------------------------------------------------------

async function scaling(name) {
  for (const [zoom, width] of [[200, 600], [400, 300]]) {
    await send("Emulation.setDeviceMetricsOverride", { width, height: Math.round((800 * width) / 1200), deviceScaleFactor: 1, mobile: false });
    await wait(500);
    const r = await ev(`(() => {
      window.scrollTo(0, window.scrollY);
      const W = document.documentElement.clientWidth;
      const wide = document.documentElement.scrollWidth - W;
      const out = [];
      for (const e of document.querySelectorAll("body *")) {
        const s = getComputedStyle(e);
        if (s.display === "none" || s.visibility === "hidden" || e.closest("[hidden]") || e.closest("details:not([open])") && e.tagName !== "SUMMARY") continue;
        const b = e.getBoundingClientRect();
        if (b.width === 0 || b.height === 0) continue;
        // Hidden for the eye on purpose, read by screen readers (the visually-hidden pattern): not cut off.
        if (s.position === "absolute" && b.width <= 1 && b.height <= 1) continue;
        const own = [...e.childNodes].some(n => n.nodeType === 3 && n.textContent.trim());
        const clipsX = (s.overflowX === "hidden" || s.overflowX === "clip") && e.scrollWidth > e.clientWidth + 1;
        const clipsY = (s.overflowY === "hidden" || s.overflowY === "clip") && e.scrollHeight > e.clientHeight + 1 && s.textOverflow !== "ellipsis";
        if (own && (clipsX || clipsY || s.textOverflow === "ellipsis" && e.scrollWidth > e.clientWidth + 1)) out.push("cut off: " + e.tagName.toLowerCase() + " “" + e.textContent.trim().slice(0, 40) + "”");
        else if (own && s.overflowX === "visible" && e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0 && s.display !== "inline") out.push("runs out of its box: " + e.tagName.toLowerCase() + " “" + e.textContent.trim().slice(0, 40) + "”");
        else if (own && b.right > W + 1 && !e.closest("[class*=scroll], .wave, .booth-wave, canvas, svg, pre, table")) out.push("past the edge: " + e.tagName.toLowerCase() + " “" + e.textContent.trim().slice(0, 40) + "”");
      }
      // When the page is wider than the window, the innermost thing that reaches past its edge, named.
      if (wide > 1 && !out.length) {
        const past = [...document.querySelectorAll("body *")].filter(e => e.getBoundingClientRect().right > W + 1 && getComputedStyle(e).display !== "none");
        const inner = past.filter(e => !past.some(o => o !== e && e.contains(o)));
        out.push(...inner.slice(0, 4).map(e => "past the edge: " + e.tagName.toLowerCase() + (e.id ? "#" + e.id : "") + (e.className && typeof e.className === "string" ? "." + e.className.split(" ").join(".") : "") + " “" + (e.getAttribute("aria-label") || e.textContent || e.getAttribute("alt") || "").trim().slice(0, 40) + "” " + Math.round(e.getBoundingClientRect().width) + "px"));
      }
      return { wide, out: [...new Set(out)] };
    })()`);
    check(`${name}: at ${zoom}%, nothing wider than the window and no words cut off`, r.wide <= 1 && r.out.length === 0, `${r.wide > 1 ? `${r.wide}px wider than the window; ` : ""}${r.out.slice(0, 6).join(" | ")}`);
    if (zoom === 200) {
      const shot = await send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(outDir, `${name}-200.png`), Buffer.from(shot.result.data, "base64"));
    }
  }
  await send("Emulation.clearDeviceMetricsOverride");
  await wait(300);
}

async function screen(name) {
  await wait(800);
  await snapshot(name);
  await keyboard(name);
  await scaling(name);
}

// ---- 4. Focus after closing a panel -------------------------------------------------------------------------------

/** Opens a panel with its button by the keyboard, closes it by the keyboard, and says where the focus is. */
async function focusReturn(label, openWords, closeWords, key) {
  const focusOn = (words) => ev(`(() => { const b = [...document.querySelectorAll("button")].find(e => e.textContent.trim().startsWith(${JSON.stringify(words)}) && e.offsetParent !== null); if (!b) return false; b.focus(); return true; })()`);
  if (!(await focusOn(openWords))) return check(`focus after closing ${label}`, false, `no “${openWords}” button`);
  await press("Enter");
  await wait(1500);
  if (!(await focusOn(closeWords))) return check(`focus after closing ${label}`, false, `no “${closeWords}” button once open`);
  await press("Enter");
  await wait(800);
  const at = await ev(FOCUSED);
  const ok = await ev(`(() => { const e = document.activeElement; return !!e && e !== document.body && (e.dataset.key === ${JSON.stringify(key)} || e.classList.contains("passage")); })()`);
  check(`focus after closing ${label}: on its button or the manuscript, not lost`, ok, at);
}

// ---- The run ------------------------------------------------------------------------------------------------------

try {
  proc = spawn(exe, [], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: webview, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }, stdio: "ignore" });
  execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type 'using System; using System.Runtime.InteropServices; public static class W { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f); }'; $p = Get-Process -Id ${proc.pid}; for ($i = 0; $i -lt 100 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $p.Refresh() }; [W]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, ${SCREEN}, 1200, 860, 0x0014) | Out-Null`]);
  let targets = [];
  for (let i = 0; i < 120 && !targets.some((t) => t.type === "page"); i++) {
    try {
      targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    } catch {}
    await wait(250);
  }
  ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (pending.has(d.id)) {
      pending.get(d.id)(d);
      pending.delete(d.id);
    }
  };
  await wait(1500);
  await inv("dev_silent_output", { on: true });

  // The file checker, with the demo book's takes added and checked.
  await ev(`document.getElementById("tab-checker").click()`);
  await screen("checker-start");
  const takes = JSON.parse(readFileSync(join(project, "project.json"), "utf8")).takes.slice(0, 2).map((t) => join(project, t.file));
  await inv("dev_add_paths", { paths: takes });
  await wait(500);
  await click("Check 2 files");
  // Finished, and drawn: the results' own "Check again" button is there.
  await until(`[...document.querySelectorAll("button")].some(b => b.textContent.trim() === "Check again" && b.offsetParent !== null)`, 60000);
  await wait(1000);
  await screen("checker-results");
  // The window coming back into focus draws the results again (a file may have changed): the keyboard's place is kept.
  await ev(`[...document.querySelectorAll("button")].find(b => b.textContent.trim().startsWith("Hide the checks for") && b.offsetParent !== null)?.focus()`);
  const before = await ev(FOCUSED);
  await ev(`window.dispatchEvent(new Event("focus"))`);
  await wait(1000);
  const after = await ev(FOCUSED);
  check("checker-results: drawn again when the window comes back, the focus stays where it was", before !== "the page" && before === after, `${before} → ${after}`);

  // The book's start screen, then the book.
  await ev(`document.getElementById("tab-book").click()`);
  await wait(300);
  check("the checker's verdict is not left on the status line over the book", !/ready|passed|failed/i.test(await ev(`document.getElementById("status").textContent`)), await ev(`document.getElementById("status").textContent`));
  await screen("book-start");
  await inv("dev_book_open_path", { path: project });
  if (!(await until(`!!document.querySelector(".reader .passage")`, 60000))) throw new Error("the book did not open");
  await screen("book");
  await click("Book details");
  await screen("book-details");
  await click("Hide book details");

  // Each panel, and the focus after closing it.
  await click("Edit the audio");
  await until(`!!document.querySelector(".editor")`, 20000);
  await screen("editor");
  await click("Close the editor");
  await click("Proof-listen");
  await until(`!!document.querySelector(".proof .proof-queue, .proof table, .proof ul") || /Proof-listening:/.test(document.body.innerText)`, 20000);
  await screen("proof");
  await click("Close proof-listening");
  // With a cover that fails (2000 by 3000 pixels), so its lines and Leave the cover out are on the screen too.
  const cover = join(outDir, "not-square.jpg");
  writeFileSync(cover, Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0, 1, 2, 1, 0x01, 0x2c, 0x01, 0x2c, 0, 0, 0xff, 0xc0, 0x00, 0x11, 8, 0x0b, 0xb8, 2000 >> 8, 2000 & 0xff, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
  await inv("dev_deliver_cover_path", { path: cover });
  await click("Master and deliver");
  await until(`!!document.getElementById("dl-sections")`, 60000);
  check("deliver: a failing cover and Leave the cover out are on the screen", await ev(`document.body.innerText.includes("is not square") && [...document.querySelectorAll("button")].some(b => b.textContent.trim() === "Leave the cover out" && b.offsetParent !== null)`));
  await screen("deliver");
  await click("Close delivery");
  await focusReturn("the book details", "Book details", "Hide book details", "details");
  await focusReturn("the editor", "Edit the audio", "Close the editor", "editor-toggle");
  await focusReturn("proof-listening", "Proof-listen", "Close proof-listening", "proof-toggle");
  await focusReturn("mastering and delivery", "Master and deliver", "Close delivery", "deliver-toggle");
  if (withBooth) {
    await click("Open the recording booth");
    await until(`!!document.getElementById("booth-heading")`, 10000);
    await inv("dev_booth_test_signal");
    const listening = await until(`document.getElementById("booth-state")?.textContent === "Listening, not recording."`, 10000);
    check("booth: on the test signal, listening and not recording", listening, await ev(`document.getElementById("booth-state")?.textContent ?? "no booth state"`));
    if (!listening) throw new Error("the booth did not take the test signal");
    await screen("booth");
    await click("Close the booth");
    await until(`[...document.querySelectorAll("button")].some(b => b.textContent.trim() === "Open the recording booth" && b.offsetParent !== null)`, 10000);
    // Opened again by the keyboard, the booth only lists the inputs (nothing is armed until one is chosen); closed, it
    // disarms.
    await focusReturn("the booth", "Open the recording booth", "Close the booth", "booth-toggle");
  }

  // The import preview (a revised manuscript), last: it is left without importing.
  await inv("dev_book_import_path", { path: manuscript });
  await until(`!!document.getElementById("preview-heading")`, 30000);
  await screen("import-preview");
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
} finally {
  try {
    proc?.kill();
  } catch {}
  await wait(1000);
  if (recentBefore) writeFileSync(recentFile, recentBefore);
  try {
    rmSync(webview, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  } catch {}
}

const failed = results.filter((r) => !r.ok).length;
writeFileSync(join(outDir, "report.json"), JSON.stringify({ project, when: new Date().toISOString(), results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);

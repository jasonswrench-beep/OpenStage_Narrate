// The checker (checklist phase 02), under the window's "Check files" tab: add files or a folder (button, Ctrl+O,
// Ctrl+Shift+O, Cmd on a Mac, or drop), choose how to check them, check, then read and listen to the findings and save the report.
//
// Accessibility: one h1; sections under h2; each file under h3. States always in words (colour only repeats them).
// The status line says each result once. Focus goes to the results heading when a check ends, and stays on the
// control a person used when the list redraws. Everything works from the keyboard.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { selfTestWords, type EngineCheck } from "./engine.ts";
import { commandHeld, KEYS } from "./keys.ts";
import type { FileReport, Finding, Mode, Progress, Report, Role, SessionView } from "./types.ts";
import { countsLine, facts, fileHeadline, listenRange, regionLabel, ROLE_WORDS, sortFindings, STATUS_WORDS, VERDICT_WORDS, worst } from "./view.ts";

declare const __NARRATE_VERSION__: string;
const VERSION = typeof __NARRATE_VERSION__ === "string" ? __NARRATE_VERSION__ : "";

const main = document.getElementById("checker-view")!;
const status = document.getElementById("status")!;
const addFilesButton = document.getElementById("add-files") as HTMLButtonElement;
const addFolderButton = document.getElementById("add-folder") as HTMLButtonElement;
const dropVeil = document.getElementById("drop-veil")!;

let session: SessionView = { files: [], mode: "files", running: false, hasReport: false, stale: [], unchecked: [], notice: null };
let report: Report | null = null;
let progress: Progress | null = null;
let playing = false;
/** Files whose checks are open in the results, by name. */
const open = new Set<string>();
/** Files whose passed checks are shown too. */
const showAll = new Set<string>();
/** The element to give focus to after the next redraw (by its data-key). */
let focusAfter: string | null = null;

type Child = Node | string | null | undefined | false;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string | boolean | undefined> = {}, ...children: Child[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === false) continue;
    e.setAttribute(k, v === true ? "" : v);
  }
  for (const c of children) if (c !== null && c !== undefined && c !== false) e.append(c);
  return e;
}

function button(label: string, onClick: () => void, attrs: Record<string, string | boolean | undefined> = {}): HTMLButtonElement {
  const b = el("button", { type: "button", class: "button", ...attrs }, label);
  b.addEventListener("click", onClick);
  return b;
}

function say(message: string): void {
  // Emptied first, so the same words said twice are still read out.
  status.textContent = "";
  window.setTimeout(() => (status.textContent = message), 50);
}

function failed(e: unknown): void {
  say(e instanceof Error ? e.message : String(e));
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    failed(e);
    return undefined;
  }
}

async function refresh(): Promise<void> {
  const s = await call<SessionView>("get_session");
  if (s) await apply(s);
}

async function apply(s: SessionView): Promise<void> {
  session = s;
  report = s.hasReport ? ((await call<Report | null>("get_report")) ?? null) : null;
  render();
  if (s.notice) say(s.notice);
}

// ---- Drawing --------------------------------------------------------------------------------------------------

function render(): void {
  addFilesButton.disabled = session.running;
  addFolderButton.disabled = session.running;
  const parts: Child[] = [];
  if (!session.files.length && !report) {
    parts.push(welcome());
  } else {
    parts.push(filesSection());
    if (session.running) parts.push(progressSection());
    if (report) parts.push(resultsSection(report));
    else if (session.unchecked.length && !session.running) parts.push(cancelledSection());
  }
  parts.push(aboutSection());
  // Drawing again (the window coming back into focus, a file changed) keeps the focus where it was, unless something
  // asked for it to move.
  const active = document.activeElement as HTMLElement | null;
  const kept = active && main.contains(active) ? active.dataset.key : undefined;
  main.replaceChildren(...(parts.filter(Boolean) as Node[]));
  if (!focusAfter && kept) focusAfter = kept;
  if (focusAfter) {
    const target = main.querySelector<HTMLElement>(`[data-key="${CSS.escape(focusAfter)}"]`);
    focusAfter = null;
    target?.focus();
  }
}

function welcome(): HTMLElement {
  return el(
    "section",
    { class: "welcome", "aria-labelledby": "welcome-heading" },
    el("img", { src: "logo.svg", alt: "", width: "72", height: "72" }),
    el("h1", { id: "welcome-heading" }, "Check audiobook files for ACX"),
    el("p", { class: "lede" }, "Add finished chapters, from any recorder, and see which ones meet ACX's requirements and what to fix."),
    el(
      "div",
      { class: "actions actions--center" },
      button("Add files...", addFiles, { class: "button button--primary button--large", "data-key": "welcome-files" }),
      button("Add a folder...", addFolder, { class: "button button--large", "data-key": "welcome-folder" }),
    ),
    el("p", { class: "muted" }, "Or drop files or a folder on this window. Nothing is changed, and nothing leaves this computer."),
  );
}

function filesSection(): HTMLElement {
  const pkg = session.mode === "package";
  const unassigned = session.files.filter((f) => !f.role).length;
  const modeChoice = (mode: Mode, label: string, hint: string) => {
    const id = `mode-${mode}`;
    const input = el("input", { type: "radio", name: "mode", id, value: mode, checked: session.mode === mode, disabled: session.running, "data-key": id });
    input.addEventListener("change", () => {
      focusAfter = id;
      void call<SessionView>("set_mode", { mode }).then((s) => s && apply(s));
    });
    return el("div", { class: "choice" }, input, el("label", { for: id }, el("strong", {}, label), el("span", { class: "muted" }, hint)));
  };
  const rows = session.files.map((f, i) => {
    const cells: Child[] = [el("td", { class: "num" }, String(i + 1)), el("td", {}, el("span", { class: "file-name" }, f.name), el("span", { class: "muted file-folder" }, f.folder), f.missing && el("span", { class: "badge badge--fail" }, "File not found"))];
    cells.push(el("td", { class: "num" }, f.bytes === null ? "" : `${(f.bytes / 1_000_000).toFixed(1)} MB`));
    if (pkg) {
      const select = el("select", { "aria-label": `Role of ${f.name}`, disabled: session.running, "data-key": `role-${i}` });
      select.append(el("option", { value: "", selected: !f.role }, "Choose a role..."));
      for (const [value, words] of Object.entries(ROLE_WORDS)) select.append(el("option", { value, selected: f.role === value }, words));
      select.addEventListener("change", () => {
        focusAfter = `role-${i}`;
        const role = (select.value || null) as Role | null;
        void call<SessionView>("set_role", { index: i, role }).then((s) => s && apply(s));
      });
      cells.push(el("td", {}, select));
    }
    const actions: Child[] = [];
    if (pkg) {
      actions.push(
        button("Up", () => move(i, i - 1), { class: "button button--small", "aria-label": `Move ${f.name} up`, disabled: i === 0 || session.running, "data-key": `up-${i}` }),
        button("Down", () => move(i, i + 1), { class: "button button--small", "aria-label": `Move ${f.name} down`, disabled: i === session.files.length - 1 || session.running, "data-key": `down-${i}` }),
      );
    }
    actions.push(
      button("Remove", () => {
        focusAfter = session.files.length > 1 ? `remove-${Math.min(i, session.files.length - 2)}` : "add-again";
        void call<SessionView>("remove_file", { index: i }).then((s) => s && apply(s));
      }, { class: "button button--small", "aria-label": `Remove ${f.name} from the list`, disabled: session.running, "data-key": `remove-${i}` }),
    );
    cells.push(el("td", { class: "row-actions" }, ...actions));
    return el("tr", {}, ...cells);
  });
  const head = el("tr", {}, el("th", { scope: "col", class: "num" }, "#"), el("th", { scope: "col" }, "File"), el("th", { scope: "col", class: "num" }, "Size"), pkg && el("th", { scope: "col" }, "Role"), el("th", { scope: "col" }, el("span", { class: "visually-hidden" }, "Actions")));
  const canCheck = session.files.length > 0 && !session.running && !(pkg && unassigned > 0);
  return el(
    "section",
    { class: "panel", "aria-labelledby": "files-heading" },
    el("h1", { class: "visually-hidden" }, "OpenStage Narrate: check audiobook files"),
    el("h2", { id: "files-heading" }, `Files to check (${session.files.length})`),
    el(
      "fieldset",
      { class: "modes" },
      el("legend", {}, "How to check them"),
      modeChoice("files", "Each file on its own", "A WAV is checked as a lossless master (levels and spacing); an MP3 as a file to upload."),
      modeChoice("package", "As one book", "Every file is an upload: give each a role (credits, chapter, sample); the list order is the listening order."),
    ),
    pkg && unassigned > 0 && el("p", { class: "callout" }, `${unassigned} file(s) have no role. The program does not guess roles from file names.`),
    el("table", { class: "files" }, el("caption", { class: "visually-hidden" }, "The files to check, in order"), el("thead", {}, head), el("tbody", {}, ...rows)),
    el(
      "div",
      { class: "actions" },
      button(session.running ? "Checking..." : `Check ${session.files.length} file${session.files.length === 1 ? "" : "s"}`, startCheck, { class: "button button--primary", disabled: !canCheck, "data-key": "check" }),
      pkg && unassigned > 0 && button("Mark the rest as sections", () => {
        focusAfter = "check";
        void call<SessionView>("mark_rest_as_sections").then((s) => s && apply(s));
      }, { disabled: session.running, "data-key": "rest-sections" }),
      button("Add more files...", addFiles, { disabled: session.running, "data-key": "add-again" }),
      button("Clear the list", () => {
        focusAfter = "welcome-files";
        void call<SessionView>("clear_files").then((s) => s && apply(s));
      }, { disabled: session.running, "data-key": "clear" }),
    ),
  );
}

function progressSection(): HTMLElement {
  const p = progress ?? { done: 0, total: session.files.length, current: null };
  const words = p.current ? `Checking ${p.current} (${Math.min(p.done + 1, p.total)} of ${p.total})` : `Checking (${p.done} of ${p.total})`;
  return el(
    "section",
    { class: "panel", "aria-labelledby": "progress-heading" },
    el("h2", { id: "progress-heading" }, "Checking"),
    el("progress", { max: String(p.total), value: String(p.done), "aria-label": words }),
    el("p", {}, words),
    button("Cancel", () => void call("cancel_check"), { "data-key": "cancel" }),
  );
}

/** A check cancelled before any file was finished: say so, and offer to check again. */
function cancelledSection(): HTMLElement {
  return el(
    "section",
    { class: "panel", "aria-labelledby": "results-heading" },
    el("h2", { id: "results-heading", tabindex: "-1", "data-key": "results" }, "Results"),
    el(
      "div",
      { class: "callout callout--warning" },
      el("p", {}, `The check was cancelled before ${session.unchecked.length} file(s), before any was finished: ${session.unchecked.join(", ")}. Nothing was changed.`),
      button("Check again", startCheck, { class: "button button--primary", "data-key": "check-again-cancelled" }),
    ),
  );
}

function resultsSection(r: Report): HTMLElement {
  const blocked = session.stale.length > 0 || session.unchecked.length > 0;
  const banners: Child[] = [];
  if (session.stale.length) {
    banners.push(el("div", { class: "callout callout--warning" }, el("p", {}, `${session.stale.join(", ")} changed, or was replaced or moved, since it was checked. These results may no longer be true.`), button("Check again", startCheck, { class: "button button--primary", "data-key": "check-again-stale" })));
  }
  if (session.unchecked.length) {
    banners.push(el("div", { class: "callout callout--warning" }, el("p", {}, `The check was cancelled before ${session.unchecked.length} file(s): ${session.unchecked.join(", ")}. The results below are only for the files it reached${r.package ? ", checked as single files" : ""}.`), button("Check all again", startCheck, { class: "button button--primary", "data-key": "check-all-again" })));
  }
  const mode = r.package ? "as one book, with roles and order" : "each file on its own";
  return el(
    "section",
    { class: "results", "aria-labelledby": "results-heading" },
    el("h2", { id: "results-heading", tabindex: "-1", "data-key": "results" }, "Results"),
    el("div", { class: `verdict verdict--${r.summary.verdict}` }, el("p", { class: "verdict-words" }, VERDICT_WORDS[r.summary.verdict]), el("p", {}, `${countsLine(r)}.`)),
    ...banners,
    el(
      "div",
      { class: "actions" },
      button("Save the report as PDF...", () => exportReport("pdf"), { class: "button button--primary", disabled: blocked, "data-key": "save-pdf" }),
      button("Save as JSON...", () => exportReport("json"), { disabled: blocked, "data-key": "save-json" }),
      playing && button("Stop playback", () => void call("stop_playback"), { "data-key": "stop" }),
    ),
    blocked && el("p", { class: "muted" }, "Saving is available once every file has been checked as it is now."),
    el("p", { class: "muted" }, `Checked ${mode} against ${r.profile_name}, measurement ${r.measurement_version}${r.checked_at ? `, at ${r.checked_at.replace("T", " ").replace("Z", " UTC")}` : ""}.`),
    el("h3", { class: "group-heading" }, "Files"),
    el("ul", { class: "file-results" }, ...r.files.map((f, i) => fileResult(f, i))),
    el("h3", { class: "group-heading" }, "The book as a whole"),
    findingList(r.book.filter((f) => f.status !== "not_applicable"), null, ""),
  );
}

function badge(statusKey: Finding["status"]): HTMLElement {
  return el("span", { class: `badge badge--${statusKey}` }, STATUS_WORDS[statusKey]);
}

function fileResult(f: FileReport, index: number): HTMLElement {
  const w = worst(f.findings);
  const isOpen = open.has(f.file) || (!open.has(`closed:${f.file}`) && ["fail", "review_required", "warning"].includes(w));
  const regionId = `checks-${index}`;
  const toggle = button(isOpen ? `Hide the checks for ${f.file}` : `Show the checks for ${f.file}`, () => {
    if (isOpen) {
      open.delete(f.file);
      open.add(`closed:${f.file}`);
    } else {
      open.add(f.file);
      open.delete(`closed:${f.file}`);
    }
    focusAfter = `toggle-${index}`;
    render();
  }, { class: "button button--small", "aria-expanded": String(isOpen), "aria-controls": regionId, "data-key": `toggle-${index}` });
  const all = showAll.has(f.file);
  const shown = sortFindings(f.findings).filter((x) => all || !["pass", "not_applicable"].includes(x.status));
  const hidden = f.findings.length - shown.length;
  return el(
    "li",
    { class: "file-result" },
    el("h4", {}, badge(w === "not_applicable" ? "pass" : w), " ", f.file),
    el("p", {}, fileHeadline(f)),
    el("p", { class: "muted" }, facts(f)),
    el(
      "div",
      { class: "actions" },
      toggle,
      f.duration_seconds ? button("Play from the start", () => play(index, 0, 30, f.file), { class: "button button--small", "aria-label": `Play the first 30 seconds of ${f.file}`, "data-key": `play-${index}` }) : null,
    ),
    // The region is always in the page (hidden when closed), so the toggle's aria-controls always points at it.
    el(
        "div",
        { id: regionId, hidden: !isOpen },
        isOpen && findingList(shown, index, f.file),
        isOpen && (hidden > 0 || all) &&
          button(all ? "Show only what needs attention" : `Show the ${hidden} passed and not applicable checks too`, () => {
            if (all) showAll.delete(f.file);
            else showAll.add(f.file);
            focusAfter = `all-${index}`;
            render();
          }, { class: "button button--small", "data-key": `all-${index}` }),
      ),
  );
}

function expectedWords(f: Finding): string {
  return f.expected.includes(" ") && /^[A-Z]/.test(f.expected) ? `Required: ${f.expected}` : `Expected ${f.expected}`;
}

function findingList(findings: Finding[], fileIndex: number | null, fileName: string): HTMLElement {
  if (!findings.length) return el("p", { class: "muted" }, "Nothing here needs attention.");
  return el(
    "ul",
    { class: "findings" },
    ...findings.map((f, n) => {
      const where = regionLabel(f);
      const range = listenRange(f);
      const found = f.measured ? (f.status === "pass" ? `Found ${f.measured}.` : `Found ${f.measured}. ${expectedWords(f)}.`) : null;
      return el(
        "li",
        { class: `finding finding--${f.status}` },
        el("p", { class: "finding-title" }, badge(f.status), " ", el("strong", {}, f.rule_title)),
        found && el("p", {}, found),
        (where || f.note) && el("p", { class: "muted" }, [where ? `At ${where}.` : "", f.note ? `(${f.note})` : ""].filter(Boolean).join(" ")),
        f.action && f.status !== "pass" && el("p", {}, f.action),
        fileIndex !== null && range && f.status !== "not_applicable" &&
          button("Listen", () => play(fileIndex, range.start, range.end, fileName), {
            class: "button button--small",
            "aria-label": `Listen to ${f.rule_title} in ${fileName}, ${where ?? ""}`,
            "data-key": `listen-${fileIndex}-${n}`,
          }),
      );
    }),
  );
}

function aboutSection(): HTMLElement {
  const details = el("details", { class: "about" }, el("summary", {}, "About this build"), el("p", {}, `OpenStage Narrate ${VERSION}, checker preview. Works offline; nothing is sent anywhere.`), el("p", { class: "muted", id: "engine-result" }, "Checking the audio engine..."));
  details.addEventListener("toggle", () => {
    if (details.open) void engineCheck(details.querySelector("#engine-result")!);
  }, { once: true });
  return details;
}

async function engineCheck(into: HTMLElement): Promise<void> {
  if (!isTauri()) {
    into.textContent = "The audio engine runs in the program; this browser preview cannot reach it.";
    return;
  }
  const c = await call<EngineCheck>("engine_check");
  if (c) into.textContent = selfTestWords(c);
}

// ---- Actions --------------------------------------------------------------------------------------------------

async function addFiles(): Promise<void> {
  const s = await call<SessionView>("add_files");
  if (s) {
    focusAfter = "check";
    await apply(s);
  }
}

async function addFolder(): Promise<void> {
  const s = await call<SessionView>("add_folder");
  if (s) {
    focusAfter = "check";
    await apply(s);
  }
}

function move(from: number, to: number): void {
  focusAfter = to < from ? `up-${to}` : `down-${to}`;
  void call<SessionView>("move_file", { from, to }).then((s) => s && apply(s));
}

async function startCheck(): Promise<void> {
  progress = { done: 0, total: session.files.length, current: null };
  try {
    await invoke("start_check");
  } catch (e) {
    failed(e);
    return;
  }
  focusAfter = "cancel";
  await refresh();
  say("Checking started.");
}

async function exportReport(kind: "pdf" | "json"): Promise<void> {
  const saved = await call<string | null>("export_report", { kind });
  if (saved) say(`Saved the report to ${saved}.`);
}

function play(file: number, start: number, end: number, name: string): void {
  void call("play", { file, start, end }).then(() => say(`Playing ${name} from ${Math.floor(start / 60)}:${String(Math.floor(start % 60)).padStart(2, "0")}.`));
}

// ---- Events ---------------------------------------------------------------------------------------------------

/** Whether the checker's tab is the one showing (its keys and drops only apply then). */
function showing(): boolean {
  return !main.hidden;
}

/** Starts the checker. Called once by app.ts. */
export async function startChecker(): Promise<void> {
  // The page names Ctrl (index.html); a Mac uses Command.
  addFilesButton.setAttribute("aria-keyshortcuts", `${KEYS.aria}+O`);
  addFolderButton.setAttribute("aria-keyshortcuts", `${KEYS.aria}+Shift+O`);
  addFilesButton.addEventListener("click", () => void addFiles());
  addFolderButton.addEventListener("click", () => void addFolder());
  document.addEventListener("keydown", (e) => {
    if (showing() && commandHeld(e) && e.key.toLowerCase() === "o" && !session.running) {
      e.preventDefault();
      void (e.shiftKey ? addFolder() : addFiles());
    }
    if (e.key === "Escape" && playing) void call("stop_playback");
  });
  if (!isTauri()) {
    render();
    return;
  }
  await listen("session-changed", () => void refresh());
  await listen<boolean>("drop-hover", (e) => {
    if (!showing()) return;
    const words = document.getElementById("drop-words");
    if (words) words.textContent = "Drop the files or folder to add them";
    dropVeil.hidden = !e.payload;
  });
  await listen<Progress>("check-progress", (e) => {
    progress = e.payload;
    const bar = main.querySelector("progress");
    if (bar && e.payload.current) {
      bar.value = e.payload.done;
      bar.max = e.payload.total;
      const words = `Checking ${e.payload.current} (${Math.min(e.payload.done + 1, e.payload.total)} of ${e.payload.total})`;
      bar.setAttribute("aria-label", words);
      bar.nextElementSibling!.textContent = words;
    }
  });
  await listen<{ cancelled: boolean; checked: number; total: number }>("check-finished", async (e) => {
    progress = null;
    focusAfter = "results";
    await refresh();
    say(e.payload.cancelled ? `Cancelled after ${e.payload.checked} of ${e.payload.total} files.` : report ? `${VERDICT_WORDS[report.summary.verdict]}. ${countsLine(report)}.` : "Checked.");
  });
  await listen<{ playing: boolean; error: string | null }>("playback", (e) => {
    playing = e.payload.playing;
    if (e.payload.error) say(e.payload.error);
    render();
  });
  // Coming back to the window: a file may have been replaced meanwhile (checklist 2.04).
  window.addEventListener("focus", () => void refresh());
  await refresh();
}


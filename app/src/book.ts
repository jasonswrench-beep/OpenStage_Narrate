// The "Book" tab (checklist phase 03): make or open a project, import a manuscript through a preview a person
// corrects, then read it in the workspace: the outline (3.05), the chapter text with type and contrast controls,
// search and keyboard reading that remembers its place (3.06), performance notes kept apart from the spoken text
// (3.07), and the manuscript's revisions and the locked recording text (3.08).
//
// Accessibility: one h1 per screen, sections under h2. Passages are reached with the arrow keys (one tab stop for the
// text, the passage in focus is the reading position); Page Up and Page Down move between sections. Notes are asides,
// introduced in words, never mixed into the passage text. Every state is said in words.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Block, BookView, Draft, Manifest, Note, NoteKind, NoteTarget, Op, ProjectView, Section, SectionRole } from "./booktypes.ts";
import { blockMap, creditsWords, FLAG_WORDS, firstPassage, noteTitle, notesFor, readingMinutes, readPrefs, readySteps, ROLE_WORDS, search, sectionWords, words, type ReadingPrefs, type ReadyKey } from "./bookview.ts";
import { initPacing, paceControls, pacingStop } from "./pacing.ts";
import { button, el, field, inputValue, say, warn, type Child } from "./dom.ts";
import { bookChanged, editorClosed, editorOpen, editorPanel, editToggleButton, initEditor } from "./editor.ts";
import { initProof, proofBookChanged, proofClosed, proofOpen, proofPanel, proofToggleButton } from "./proof.ts";
import { deliverBookChanged, deliverClosed, deliverPanel, deliverToggleButton, initDeliver } from "./deliver.ts";
import { boothArmed, boothBar, boothCommand, boothOpen, boothRecording, initBooth, passageAudio, projectClosed, recoveredBanner, takesPanel, toggleButton } from "./booth.ts";

const root = document.getElementById("book-view")!;
const dropVeil = document.getElementById("drop-veil")!;
const dropWords = document.getElementById("drop-words")!;

let view: BookView | null = null;
/** The section shown in the reader. */
let selected: string | null = null;
/** The passage that is the reading position. */
let current: string | null = null;
let prefs: ReadingPrefs = readPrefs(localStorage.getItem("narrate-reading"));
let query = "";
let chapterOnly = false;
let showDetails = false;
let showSectionTools = false;
let newTitle = "";
/** The getting-ready steps on the book's page, until the narrator hides them. */
let showReady = localStorage.getItem("narrate-ready") !== "hidden";
/** The note being written or changed, if any. */
let noteDraft: { id: string | null; kind: NoteKind["kind"]; target: "book" | "section" | "block"; word: string; respelling: string; name: string; text: string; link: string; reference: string | null } | null = null;
/** In the import preview: the passage chosen to start a section at. */
let previewPick: number | null = null;
let playing = false;
let focusAfter: string | null = null;
let readingSaveTimer: number | undefined;

const showing = () => !root.hidden;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    say(e instanceof Error ? e.message : String(e));
    return undefined;
  }
}

function setView(v: BookView | null | undefined): void {
  if (!v) return;
  view = v;
  bookChanged();
  proofBookChanged();
  deliverBookChanged();
  const p = v.project;
  if (p) {
    const m = p.manifest;
    if (!selected || !m.sections.some((s) => s.id === selected)) {
      selected = m.reading?.section ?? m.sections[0]?.id ?? null;
      current = m.reading?.block ?? null;
    }
  } else {
    selected = null;
    current = null;
  }
  render();
  if (v.notice) (v.project?.unsaved ? warn : say)(v.notice);
}

async function apply(op: Op, focus?: string): Promise<boolean> {
  const v = await call<BookView>("book_apply", { op });
  if (!v) return false;
  if (focus) focusAfter = focus;
  setView(v);
  return true;
}

// ---- Drawing ----------------------------------------------------------------------------------------------------

function render(): void {
  let screen: Child;
  if (!view?.project) screen = startScreen();
  else if (view.preview) screen = previewScreen();
  else screen = workspace(view.project);
  // Drawing again keeps the focus where it was, unless something asked for it to move.
  const kept = (document.activeElement as HTMLElement | null)?.dataset?.key;
  root.replaceChildren(screen as Node);
  if (!focusAfter && kept) focusAfter = kept;
  if (focusAfter) {
    const target = root.querySelector<HTMLElement>(`[data-key="${CSS.escape(focusAfter)}"]`);
    focusAfter = null;
    target?.focus();
  }
}

function startScreen(): HTMLElement {
  const titleInput = el("input", { type: "text", id: "new-title", value: newTitle, autocomplete: "off" });
  titleInput.addEventListener("input", () => (newTitle = titleInput.value));
  const recent = view?.recent ?? [];
  return el(
    "section",
    { class: "welcome welcome--wide", "aria-labelledby": "book-start-heading" },
    el("img", { src: "logo.svg", alt: "", width: "72", height: "72" }),
    el("h1", { id: "book-start-heading" }, "Book projects"),
    el("p", { class: "lede" }, "Bring in the manuscript, read it on screen, and keep its chapters, notes and your place together in one folder."),
    el(
      "form",
      { class: "start-form" },
      el("div", { class: "field" }, el("label", { for: "new-title" }, "Book title"), titleInput),
      button("Make a new project...", () => void newProject(), { class: "button button--primary", "data-key": "new-project" }),
    ),
    el("div", { class: "actions actions--center" }, button("Open a project...", () => void openProject(), { "data-key": "open-project" })),
    el(
      "section",
      { class: "start-steps", "aria-labelledby": "start-steps-heading" },
      el("h2", { id: "start-steps-heading" }, "From manuscript to recording"),
      el(
        "ol",
        {},
        el("li", {}, "Type the book's title and choose Make a new project. Pick the folder to keep it in, such as Documents: the program makes a folder for the book inside it, named after the title, and keeps the manuscript, the takes and the edits there."),
        el("li", {}, "Import the manuscript: Word (.docx), EPUB, Markdown or plain text. An older Word .doc: open it in Word and save it as .docx first. A PDF cannot be read reliably: use the file it was made from."),
        el("li", {}, "Check how it was read: a row for each chapter, each with its role. Then Import."),
        el("li", {}, "The book's page then lists what is left before recording: the author and narrator, the credits, locking the text, room tone, and a take of each section."),
      ),
    ),
    recent.length > 0 &&
      el(
        "div",
        { class: "recent" },
        el("h2", {}, "Recent projects"),
        el(
          "ul",
          {},
          ...recent.map((r, i) =>
            el("li", {}, button(`Open ${r.name}`, () => void call<BookView>("book_open_recent", { index: i }).then((v) => setView(v)), { class: "button button--link" }), el("span", { class: "muted" }, r.folder)),
          ),
        ),
      ),
  );
}

async function newProject(): Promise<void> {
  const v = await call<BookView | null>("book_new", { title: newTitle.trim() || "Untitled" });
  if (v) {
    focusAfter = "import";
    setView(v);
  }
}

async function openProject(): Promise<void> {
  const v = await call<BookView | null>("book_open");
  if (v) {
    focusAfter = "reader";
    setView(v);
  }
}

// ---- The import preview (3.03, 3.04) ----------------------------------------------------------------------------

function previewScreen(): HTMLElement {
  const { preview: p, isRevision } = view!.preview!;
  const drafts = p.drafts;
  const sectionOf = (i: number) => {
    let s = 0;
    p.sections.forEach((x, k) => {
      if (x.start <= i) s = k;
    });
    return s;
  };
  const ranges = p.sections.map((s, i) => [s.start, p.sections[i + 1]?.start ?? drafts.length] as const);
  const flagged = drafts.map((d, i) => ({ d, i })).filter(({ d }) => d.flags.length > 0);

  const rows = p.sections.map((s, i) => {
    const [a, b] = ranges[i]!;
    const count = drafts.slice(a, b).reduce((n, d) => n + words(d.text), 0);
    const heading = el("input", { type: "text", value: s.spoken_heading, "aria-label": `Spoken heading of section ${i + 1}`, "data-key": `pv-heading-${i}` });
    heading.addEventListener("change", () => void edit({ action: "rename", index: i, heading: heading.value }, `pv-heading-${i}`));
    const role = roleSelect(s.role, `Role of section ${i + 1}`, `pv-role-${i}`, (r) => void edit({ action: "set_role", index: i, role: r }, `pv-role-${i}`));
    return el(
      "tr",
      {},
      el("td", { class: "num" }, String(i + 1)),
      el("td", {}, heading),
      el("td", {}, role),
      el("td", { class: "num" }, String(b - a)),
      el("td", { class: "num" }, count.toLocaleString("en-US")),
      el("td", {}, i + 1 < p.sections.length ? button("Merge with next", () => void edit({ action: "merge_with_next", index: i }, `pv-heading-${i}`), { class: "button button--small", "aria-label": `Merge section ${i + 1} with the next` }) : null),
    );
  });

  const pickWords = previewPick === null ? null : drafts[previewPick];
  const splitHeading = el("input", { type: "text", id: "pv-split-heading", value: pickWords ? suggestHeading(pickWords) : "", autocomplete: "off" });
  const startsSection = (i: number) => p.sections.some((s) => s.start === i);

  return el(
    "section",
    { class: "panel panel--wide", "aria-labelledby": "preview-heading" },
    el("h1", { id: "preview-heading", tabindex: "-1", "data-key": "preview" }, isRevision ? `Import a revised manuscript: ${p.original_name}` : `Import ${p.original_name}`),
    el(
      "p",
      {},
      isRevision
        ? "Nothing changes until you import. Passages that are the same as before keep their notes and, later, their recordings; changes are listed afterwards. The text you are recording against stays as it is."
        : "Nothing is saved until you import. Check the sections, give each the right role, and look at the marked passages. The manuscript file itself is only read.",
    ),
    !isRevision &&
      el(
        "div",
        { class: "callout import-guide" },
        el("h2", {}, "How to check the import"),
        el(
          "ol",
          {},
          el("li", {}, "Each chapter should be one row under Sections. Two rows that are one chapter: Merge with next. A chapter that was not found: choose its first passage under The text, then Start a section at the chosen passage."),
          el("li", {}, "Give each section its role: Front matter for a dedication or foreword, Chapter for the story, Back matter for acknowledgements or About the Author. A book without front or back matter is fine."),
          el("li", {}, "The credits are not in a manuscript. After importing, the book's page offers to add them, with suggested words."),
          el("li", {}, "Look at the passages under To look at before recording, then Import. The manuscript file itself is only read, never changed."),
        ),
      ),
    p.title && el("p", {}, `Title found: ${p.title}`),
    ...p.notices.map((n) => el("p", { class: "callout" }, n)),
    importActions(isRevision, "import-commit"),
    !isRevision && el("h2", {}, `Sections (${p.sections.length})`),
    !isRevision &&
      el(
        "table",
        { class: "files" },
        el("thead", {}, el("tr", {}, el("th", { scope: "col", class: "num" }, "#"), el("th", { scope: "col" }, "Spoken heading"), el("th", { scope: "col" }, "Role"), el("th", { scope: "col", class: "num" }, "Passages"), el("th", { scope: "col", class: "num" }, "Words"), el("th", { scope: "col" }, el("span", { class: "visually-hidden" }, "Actions")))),
        el("tbody", {}, ...rows),
      ),
    el("h2", {}, `To look at before recording (${flagged.length})`),
    flagged.length === 0
      ? el("p", { class: "muted" }, "Nothing in the manuscript is marked.")
      : el(
          "ul",
          { class: "flag-list" },
          ...flagged.slice(0, 200).map(({ d, i }) =>
            el(
              "li",
              {},
              el("strong", {}, d.flags.map((f) => FLAG_WORDS[f.flag]).join("; ")),
              ` ${d.origin ?? ""}: `,
              excerpt(d.text),
              " ",
              button("Show it", () => {
                previewPick = i;
                focusAfter = `draft-${i}`;
                render();
              }, { class: "button button--small", "aria-label": `Show the passage: ${excerpt(d.text)}` }),
            ),
          ),
        ),
    el("h2", {}, "The text"),
    !isRevision &&
      el(
        "div",
        { class: "split-tools" },
        el("p", { class: "muted" }, "Choose a passage (arrow keys or a click), then start a new section there."),
        el("div", { class: "field" }, el("label", { for: "pv-split-heading" }, "New section's spoken heading"), splitHeading),
        button("Start a section at the chosen passage", () => {
          if (previewPick === null) return say("Choose a passage first.");
          void edit({ action: "split_at", at: previewPick, heading: splitHeading.value || "Untitled" }, `draft-${previewPick}`);
        }, { disabled: previewPick === null || startsSection(previewPick ?? -1) }),
      ),
    el(
      "ol",
      { class: "drafts", "aria-label": "The manuscript's passages" },
      ...drafts.map((d, i) => {
        const starts = !isRevision && startsSection(i);
        const s = p.sections[sectionOf(i)];
        const li = el(
          "li",
          { class: `draft${previewPick === i ? " draft--picked" : ""}${d.kind === "scene_break" ? " draft--break" : ""}`, tabindex: (previewPick ?? 0) === i ? "0" : "-1", "data-key": `draft-${i}`, "aria-current": previewPick === i ? "true" : undefined },
          starts && s && el("span", { class: "section-start" }, `Section ${sectionOf(i) + 1}: ${s.spoken_heading}`),
          el("span", { class: d.kind === "heading" ? "draft-text draft-text--heading" : "draft-text" }, d.kind === "scene_break" ? "Scene break" : d.text),
          d.flags.length > 0 && el("span", { class: "badge badge--warning" }, d.flags.map((f) => FLAG_WORDS[f.flag]).join("; ")),
        );
        li.addEventListener("click", () => pick(i));
        li.addEventListener("keydown", (e) => {
          const to = e.key === "ArrowDown" ? i + 1 : e.key === "ArrowUp" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? drafts.length - 1 : null;
          if (to !== null && to >= 0 && to < drafts.length) {
            e.preventDefault();
            pick(to);
          }
        });
        return li;
      }),
    ),
    importActions(isRevision, "import-commit-end"),
  );
}

/** Import and Cancel: shown at the top of the preview and again after the text. */
function importActions(isRevision: boolean, key: string): HTMLElement {
  return el(
    "div",
    { class: "actions" },
    button(isRevision ? "Import this revision" : "Import", () => void call<BookView>("book_import_commit").then((v) => {
      focusAfter = "reader";
      setView(v);
    }), { class: "button button--primary", "data-key": key }),
    button("Cancel", () => void call<BookView>("book_import_cancel").then((v) => {
      focusAfter = "import";
      setView(v);
    })),
  );
}

function pick(i: number): void {
  previewPick = i;
  focusAfter = `draft-${i}`;
  render();
}

function suggestHeading(d: Draft): string {
  return d.kind === "heading" ? d.text : "";
}

function excerpt(text: string, n = 80): string {
  return text.length > n ? `${text.slice(0, n)}…` : text;
}

async function edit(action: Record<string, unknown>, focus: string): Promise<void> {
  const v = await call<BookView>("book_preview_edit", { action });
  if (v) {
    focusAfter = focus;
    setView(v);
  }
}

function roleSelect(value: SectionRole, label: string, key: string, onChange: (r: SectionRole) => void): HTMLSelectElement {
  const s = el("select", { "aria-label": label, "data-key": key });
  for (const [r, w] of Object.entries(ROLE_WORDS)) s.append(el("option", { value: r, selected: r === value }, w));
  s.addEventListener("change", () => onChange(s.value as SectionRole));
  return s;
}

// ---- The workspace (3.05 to 3.08) -------------------------------------------------------------------------------

function workspace(p: ProjectView): HTMLElement {
  const m = p.manifest;
  const byId = blockMap(p.blocks);
  const recording = m.recording_revision ? m.revisions.find((r) => r.id === m.recording_revision) : undefined;
  const currentRev = m.revisions.find((r) => r.id === m.current_revision);
  const head = el(
    "header",
    { class: "book-head" },
    el("div", {}, el("h1", {}, m.title), el("p", { class: "muted" }, [m.author && `by ${m.author}`, m.narrator && `narrated by ${m.narrator}`].filter(Boolean).join(", ") || "Add the author and narrator under Book details.")),
    el(
      "div",
      { class: "actions" },
      button(showDetails ? "Hide book details" : "Book details", () => {
        showDetails = !showDetails;
        focusAfter = showDetails ? "details-title" : "details";
        render();
      }, { "aria-expanded": String(showDetails), "data-key": "details" }),
      currentRev && toggleButton(),
      currentRev && editToggleButton(),
      currentRev && proofToggleButton(),
      currentRev && deliverToggleButton(),
      !showReady && button("Steps to get ready", () => {
        showReady = true;
        localStorage.setItem("narrate-ready", "shown");
        focusAfter = "ready-hide";
        render();
      }, { "data-key": "ready-show" }),
      button(currentRev ? "Import a revised manuscript..." : "Import the manuscript...", () => void importManuscript(), { class: currentRev ? "button" : "button button--primary", "data-key": "import" }),
      button("Close project", () => void call<BookView>("book_close").then((v) => {
        projectClosed();
        editorClosed();
        proofClosed();
        deliverClosed();
        focusAfter = "open-project";
        setView(v);
      })),
    ),
  );
  const banners: Child[] = [recoveredBanner(p)];
  const report = p.openReport;
  if (p.room?.words) banners.push(el("p", { class: "callout callout--warning" }, p.room.words));
  if (p.unsaved) banners.push(el("p", { class: "callout callout--warning" }, `Not saved yet: ${p.unsaved}. Your changes are kept, and saved with your next change once there is room on the disk.`));
  if (report && report.missing.length) banners.push(el("p", { class: "callout callout--warning" }, `Missing from the project's folder: ${report.missing.join(", ")}.`));
  if (view!.lastImport?.changes) banners.push(importReport(view!.lastImport.changes));
  if (p.orphanedNotes.length) banners.push(el("p", { class: "callout" }, `${p.orphanedNotes.length} note(s) belong to passages that are not in the current text; they are kept with the revision they were written for.`));

  if (!currentRev) {
    return el(
      "div",
      { class: "book" },
      head,
      showDetails && detailsForm(m),
      readyPanel(p),
      el("section", { class: "panel", "aria-labelledby": "empty-heading" }, el("h2", { id: "empty-heading" }, "No manuscript yet"), el("p", {}, "Import the manuscript as Word (.docx), EPUB, Markdown or plain text, or drop the file on this window. You will see how it was read before anything is saved.")),
    );
  }

  const section = m.sections.find((s) => s.id === selected) ?? m.sections[0];
  return el(
    "div",
    { class: "book" },
    head,
    ...banners,
    showDetails && detailsForm(m),
    readyPanel(p),
    deliverPanel(p),
    el(
      "p",
      { class: "recording-state" },
      recording
        ? recording.id === m.current_revision
          ? `Recording against revision ${recording.number}, locked.`
          : `Recording against revision ${recording.number} (locked); you are reading revision ${currentRev.number}. Passages that changed are listed when a revision is imported.`
        : `Revision ${currentRev.number} is not locked yet. Lock it once the text is approved, before recording.`,
      " ",
      (!recording || recording.id !== m.current_revision) && button(`Lock revision ${currentRev.number} for recording`, () => void apply({ op: "lock_revision", revision: currentRev.id }, "lock"), { class: "button button--small", "data-key": "lock" }),
    ),
    el("div", { class: `book-body${chapterOnly ? " book-body--chapter" : ""}` }, !chapterOnly && outline(m, byId, section), section ? reader(m, byId, section) : el("p", {}, "The outline is empty.")),
    revisions(m),
  );
}

// ---- Getting the book ready to record (owner's request, 2026-12-03) ---------------------------------------------

/** The steps from the manuscript to recording, each done or not from the project itself, with a way to do the next. */
function readyPanel(p: ProjectView): HTMLElement | null {
  if (!showReady) return null;
  const m = p.manifest;
  const steps = readySteps(m);
  const next = steps.find((s) => !s.done);
  return el(
    "section",
    { class: "panel ready", "aria-labelledby": "ready-heading" },
    el("h2", { id: "ready-heading" }, next ? "Getting the book ready to record" : "The book is ready to record"),
    el("p", {}, next ? `Next: ${next.title.toLowerCase()}.` : "Every step is done. Next, proof-listen to the takes, then deliver."),
    el(
      "ol",
      { class: "ready-steps" },
      ...steps.map((s) =>
        el(
          "li",
          { class: `ready-step${s === next ? " ready-step--next" : ""}` },
          el("span", { class: "ready-title" }, s.title),
          " ",
          el("span", { class: `badge ${s.done ? "badge--pass" : s === next ? "badge--warning" : "badge--not_applicable"}` }, s.done ? "Done" : s === next ? "Next" : "To do"),
          el("p", { class: "muted ready-detail" }, s.detail),
          !s.done && readyAction(s.key, p),
        ),
      ),
    ),
    button("Hide these steps", () => {
      showReady = false;
      localStorage.setItem("narrate-ready", "hidden");
      focusAfter = "ready-show";
      render();
    }, { class: "button button--small", "data-key": "ready-hide" }),
  );
}

function readyAction(key: ReadyKey, p: ProjectView): Child {
  const m = p.manifest;
  switch (key) {
    case "import":
      return button("Import the manuscript...", () => void importManuscript(), { class: "button button--small", "data-key": "ready-import" });
    case "details":
      return button("Open Book details", () => {
        showDetails = true;
        focusAfter = "details-title";
        render();
      }, { class: "button button--small", "data-key": "ready-details" });
    case "credits":
      return button("Add the credits to the outline", () => void addCredits(m), { class: "button button--small", "data-key": "ready-credits" });
    case "lock":
      return m.current_revision ? button("Lock the text for recording", () => void apply({ op: "lock_revision", revision: m.current_revision! }, "ready-hide").then((ok) => ok && say("Locked: takes are recorded against this revision.")), { class: "button button--small", "data-key": "ready-lock" }) : null;
    case "room_tone":
    case "record":
      if (boothOpen()) return el("p", { class: "muted" }, key === "room_tone" ? "In the booth above: Open the input, then Record room tone." : "In the booth above: choose a section in the outline, then Record this section.");
      // One way into the booth: room tone comes first, in the same booth.
      if (key === "record" && !readySteps(m).find((s) => s.key === "room_tone")!.done) return null;
      return toggleButton();
  }
}

/** Adds the opening credits first and the closing credits last, whichever are missing. */
async function addCredits(m: Manifest): Promise<void> {
  let ok = true;
  if (!m.sections.some((s) => s.role === "opening_credits")) ok = await apply({ op: "add_section", index: 0, role: "opening_credits", spoken_heading: "Opening Credits" }, "ready-hide");
  const now = view?.project?.manifest ?? m;
  if (ok && !now.sections.some((s) => s.role === "closing_credits")) ok = await apply({ op: "add_section", index: now.sections.length, role: "closing_credits", spoken_heading: "Closing Credits" }, "ready-hide");
  if (ok) say("Added the credits: the opening credits first in the outline, the closing credits last. Each shows suggested words to read.");
}

function importReport(c: NonNullable<BookView["lastImport"]>["changes"] & object): HTMLElement {
  return el(
    "section",
    { class: "callout", "aria-labelledby": "changes-heading" },
    el("h2", { id: "changes-heading" }, "What changed in this revision"),
    el("p", {}, `${c.unchanged} passage(s) unchanged, ${c.changed.length} changed, ${c.added.length} added, ${c.removed.length} removed.`),
    c.changed.length > 0 && el("h3", {}, "Changed"),
    c.changed.length > 0 && el("ul", {}, ...c.changed.slice(0, 50).map((x) => el("li", {}, el("del", {}, excerpt(x.before, 140)), " became ", el("ins", {}, excerpt(x.after, 140))))),
    c.removed.length > 0 && el("h3", {}, "Removed"),
    c.removed.length > 0 && el("ul", {}, ...c.removed.slice(0, 50).map((x) => el("li", {}, excerpt(x.text, 140)))),
    button("Done", () => void call<BookView>("book_import_cancel").then((v) => setView(v)), { class: "button button--small" }),
  );
}

function detailsForm(m: Manifest): HTMLElement {
  const form = el(
    "section",
    { class: "panel", "aria-labelledby": "details-heading" },
    el("h2", { id: "details-heading" }, "Book details"),
    field("Title", "details-title", m.title, { "data-key": "details-title" }),
    field("Author", "details-author", m.author),
    field("Narrator", "details-narrator", m.narrator),
    field("Copyright (optional)", "details-copyright", m.copyright ?? "", { placeholder: "Copyright 2026 by the author", "aria-describedby": "details-copyright-hint" }),
    el("p", { class: "muted", id: "details-copyright-hint" }, "Written as you will say it. The suggested closing credits say it just before \"The end.\" Changing it means listening to the credits again before delivery."),
  );
  form.append(
    el(
      "div",
      { class: "actions" },
      button("Save the details", () => void apply({ op: "set_details", title: inputValue(form, "details-title"), author: inputValue(form, "details-author"), narrator: inputValue(form, "details-narrator"), copyright: inputValue(form, "details-copyright") }, "details").then((ok) => {
        if (ok) {
          showDetails = false;
          say("Saved the book's details.");
          render();
        }
      }), { class: "button button--primary" }),
    ),
  );
  return form;
}

function outline(m: Manifest, byId: Map<string, Block>, section: Section | undefined): HTMLElement {
  const index = section ? m.sections.indexOf(section) : -1;
  const list = el("ol", { class: "outline-list" }, ...m.sections.map((s, i) => outlineItem(s, i, sectionWords(s, byId))));
  const tools = section && showSectionTools ? sectionTools(m, section, index) : null;
  return el(
    "nav",
    { class: "outline", "aria-labelledby": "outline-heading" },
    el("h2", { id: "outline-heading" }, `Outline (${m.sections.length})`),
    list,
    section && button(showSectionTools ? "Hide the section tools" : "Change this section...", () => {
      showSectionTools = !showSectionTools;
      focusAfter = showSectionTools ? "tool-heading" : "section-tools";
      render();
    }, { "aria-expanded": String(showSectionTools), "data-key": "section-tools" }),
    tools,
  );
}

function outlineItem(s: Section, i: number, w: number): HTMLElement {
  const b = button("", () => choose(s.id), { class: `outline-item${s.id === selected ? " outline-item--current" : ""}`, "aria-current": s.id === selected ? "true" : undefined, "data-key": `outline-${s.id}` });
  b.append(el("span", { class: "outline-title" }, `${i + 1}. ${s.spoken_heading || "(no heading)"}`), el("span", { class: "outline-meta" }, `${ROLE_WORDS[s.role]}, ${w.toLocaleString("en-US")} words, about ${readingMinutes(w)} min`));
  return el("li", {}, b);
}

function choose(sectionId: string, focusFirst = false): void {
  if (sectionId !== selected) pacingStop("Stopped scrolling: another section is shown.");
  selected = sectionId;
  const s = view?.project?.manifest.sections.find((x) => x.id === sectionId);
  current = s ? firstPassage(s) ?? null : null;
  noteDraft = null;
  focusAfter = focusFirst && current ? `passage-${current}` : `outline-${sectionId}`;
  render();
  if (s && current) saveReading(s.id, current);
}

function sectionTools(m: Manifest, s: Section, index: number): HTMLElement {
  const box = el(
    "div",
    { class: "section-tools" },
    el("h3", { id: "tool-heading", tabindex: "-1", "data-key": "tool-heading" }, "This section"),
    field("Spoken heading (what is said)", "sec-heading", s.spoken_heading),
    field("Retail title (what the shop shows)", "sec-retail", s.retail_title),
    field(s.file_name_set ? "File name (set by you; empty it to go back to automatic)" : "File name (automatic; type to set your own)", "sec-file", s.file_name_set ? s.file_name : "", { placeholder: s.file_name }),
  );
  box.append(
    el("div", { class: "field" }, el("label", { for: "sec-role" }, "Role"), (() => {
      const r = roleSelect(s.role, "Role", "sec-role", (role) => void apply({ op: "set_role", section: s.id, role }, "sec-role"));
      r.id = "sec-role";
      r.removeAttribute("aria-label");
      return r;
    })()),
    el(
      "div",
      { class: "actions" },
      button("Save the names", () => {
        // Only what was changed is sent, so a retail title or file name that follows the heading keeps following it.
        const heading = inputValue(box, "sec-heading");
        const retail = inputValue(box, "sec-retail");
        const file = inputValue(box, "sec-file");
        const fileChanged = s.file_name_set ? file !== s.file_name : file !== "";
        void apply({
          op: "rename",
          section: s.id,
          spoken_heading: heading !== s.spoken_heading ? heading : null,
          retail_title: retail !== s.retail_title ? retail : null,
          file_name: fileChanged ? file : null,
        }, `outline-${s.id}`).then((ok) => ok && say("Saved the section's names."));
      }, { class: "button button--primary" }),
      button("Move up", () => void apply({ op: "move_section", section: s.id, to: index - 1 }, "move-up"), { disabled: index === 0, "data-key": "move-up" }),
      button("Move down", () => void apply({ op: "move_section", section: s.id, to: index + 1 }, "move-down"), { disabled: index === m.sections.length - 1, "data-key": "move-down" }),
      button("Merge with the next section", () => void apply({ op: "merge_with_next", section: s.id }, `outline-${s.id}`), { disabled: index === m.sections.length - 1 }),
      s.blocks.length === 0 && button("Remove this empty section", () => void apply({ op: "remove_empty_section", section: s.id }, "section-tools")),
    ),
    el("h3", {}, "Add a section after this one"),
    field("Spoken heading", "add-heading", "", { placeholder: "Opening Credits" }),
  );
  const addRole = roleSelect("opening_credits", "Role of the new section", "add-role", () => {});
  box.append(
    el("div", { class: "field" }, el("label", {}, "Role", addRole)),
    button("Add the section", () => void apply({ op: "add_section", index: index + 1, role: addRole.value as SectionRole, spoken_heading: inputValue(box, "add-heading") || ROLE_WORDS[addRole.value as SectionRole] }, "section-tools").then((ok) => ok && say("Added the section."))),
  );
  return box;
}

function reader(m: Manifest, byId: Map<string, Block>, s: Section): HTMLElement {
  const index = m.sections.indexOf(s);
  const notes = notesFor(m, s, byId);
  const blockNotes = new Map<string, Note[]>();
  for (const n of notes) if (n.applies_to.to === "block") blockNotes.set(n.applies_to.id, [...(blockNotes.get(n.applies_to.id) ?? []), n]);
  const hits = query ? search(m, byId, query) : [];
  const findInput = el("input", { type: "search", id: "find", value: query, autocomplete: "off", "data-key": "find" });
  findInput.addEventListener("input", () => {
    query = findInput.value;
    focusAfter = "find";
    render();
    const box = root.querySelector<HTMLInputElement>("#find");
    box?.setSelectionRange(query.length, query.length);
  });
  const contrast = el("select", { id: "contrast" }, ...(["normal", "high", "dark"] as const).map((c) => el("option", { value: c, selected: prefs.contrast === c }, c === "normal" ? "Normal" : c === "high" ? "High contrast" : "Dark")));
  contrast.addEventListener("change", () => setPrefs({ ...prefs, contrast: contrast.value as ReadingPrefs["contrast"] }, "contrast"));
  const spacing = el("select", { id: "spacing" }, ...[1.3, 1.6, 2.0].map((v) => el("option", { value: String(v), selected: prefs.spacing === v }, v === 1.3 ? "Close" : v === 1.6 ? "Normal" : "Wide")));
  spacing.addEventListener("change", () => setPrefs({ ...prefs, spacing: Number(spacing.value) }, "spacing"));
  contrast.setAttribute("data-key", "contrast");
  spacing.setAttribute("data-key", "spacing");

  const passages = s.blocks.map((id, i) => {
    const b = byId.get(id);
    if (!b) return null;
    const isCurrent = id === (current ?? s.blocks[0]);
    const p = el(
      "p",
      { class: `passage passage--${b.kind}${isCurrent ? " passage--current" : ""}`, tabindex: isCurrent ? "0" : "-1", "data-key": `passage-${id}`, "data-block": id, "aria-current": isCurrent ? "true" : undefined, "aria-label": b.kind === "scene_break" ? "Scene break" : undefined },
      b.kind === "scene_break" ? "⁂" : b.text,
      ...(b.flags ?? []).map((f) => el("span", { class: "badge badge--warning passage-flag" }, FLAG_WORDS[f.flag])),
    );
    p.addEventListener("focus", () => {
      if (current !== id) {
        root.querySelector(".passage--current")?.classList.remove("passage--current");
        root.querySelector(".passage[aria-current]")?.removeAttribute("aria-current");
        p.classList.add("passage--current");
        p.setAttribute("aria-current", "true");
        root.querySelectorAll<HTMLElement>(".passage").forEach((x) => (x.tabIndex = x === p ? 0 : -1));
        current = id;
        saveReading(s.id, id);
        const tools = root.querySelector("#passage-tools");
        if (tools) p.after(tools);
      }
    });
    p.addEventListener("keydown", (e) => passageKey(e, m, s, i, index));
    const attached = blockNotes.get(id) ?? [];
    return [p, ...attached.map((n) => noteAside(n, true))];
  });

  const currentBlock = current && s.blocks.includes(current) ? current : s.blocks[0];
  const passageTools = el(
    "div",
    { id: "passage-tools", class: "passage-tools" },
    button("Add a note to this passage", () => startNote("block"), { class: "button button--small" }),
    currentBlock && passageAudio(m, currentBlock),
    currentBlock && currentBlock !== s.blocks[0] && button("Start a new section here", () => {
      const b = byId.get(currentBlock);
      const heading = b?.kind === "heading" ? b.text : "New section";
      void apply({ op: "split_section", section: s.id, at_block: currentBlock, spoken_heading: heading }, `passage-${currentBlock}`).then((ok) => ok && say(`Started the section “${heading}”. Rename it under Change this section.`));
    }, { class: "button button--small" }),
  );

  const text = el("div", { class: `reading reading--${prefs.contrast}`, role: "region", "aria-label": `The text of ${s.spoken_heading}. Arrow keys move between passages; Page Up and Page Down between sections.` });
  // Set through the style object: the window's content policy refuses inline style attributes.
  text.style.fontSize = `${prefs.size}px`;
  text.style.lineHeight = String(prefs.spacing);
  for (const group of passages) if (group) text.append(...group);
  // The passage tools sit under the reading position.
  const anchor = text.querySelector(`[data-block="${CSS.escape(currentBlock ?? "")}"]`);
  if (anchor) {
    let after: Element = anchor;
    while (after.nextElementSibling?.classList.contains("note")) after = after.nextElementSibling;
    after.after(passageTools);
  }

  return el(
    "section",
    { class: `reader${boothOpen() ? " reader--booth" : ""}${editorOpen() || proofOpen() ? " reader--editing" : ""}`, "aria-labelledby": "reader-heading" },
    el("h2", { id: "reader-heading", tabindex: "-1", "data-key": "reader" }, s.spoken_heading || "(no heading)"),
    el("p", { class: "muted" }, `Section ${index + 1} of ${m.sections.length}. ${ROLE_WORDS[s.role]}. File: ${s.file_name}.`),
    creditsWords(m, s.role) &&
      el(
        "div",
        { class: "callout credits-words" },
        el("p", {}, el("strong", {}, "Suggested words to read")),
        el("p", { class: "credits-script" }, creditsWords(m, s.role)),
        el("p", { class: "muted" }, "Made from the title, author, narrator and copyright line under Book details; read them as they are or in your own words. ACX needs at least the title, the author and the narrator in the opening credits, and the closing credits to make clear the book has ended."),
      ),
    el(
      "div",
      { class: "reading-controls" },
      button("Smaller text", () => setPrefs({ ...prefs, size: Math.max(14, prefs.size - 2) }, "smaller"), { class: "button button--small", "data-key": "smaller", "aria-label": `Smaller text (now ${prefs.size} pixels)` }),
      button("Larger text", () => setPrefs({ ...prefs, size: Math.min(40, prefs.size + 2) }, "larger"), { class: "button button--small", "data-key": "larger", "aria-label": `Larger text (now ${prefs.size} pixels)` }),
      el("label", { class: "inline-label" }, "Line spacing ", spacing),
      el("label", { class: "inline-label" }, "Colours ", contrast),
      button(chapterOnly ? "Show the outline" : "This section only", () => {
        chapterOnly = !chapterOnly;
        focusAfter = "chapter-only";
        render();
      }, { class: "button button--small", "aria-pressed": String(chapterOnly), "data-key": "chapter-only" }),
      el("label", { class: "inline-label", for: "find" }, "Find in the book "),
      findInput,
      // With the booth's input open, the pace is in the booth, which stays in view; otherwise here.
      !boothArmed() && paceControls(),
    ),
    query.trim().length >= 2 &&
      el(
        "div",
        { class: "search-results", role: "region", "aria-label": "Search results" },
        el("p", { role: "status" }, hits.length === 0 ? `“${query}” is not in the book.` : `${hits.length}${hits.length === 50 ? " or more" : ""} place(s) found.`),
        el(
          "ul",
          {},
          ...hits.map((h) =>
            el(
              "li",
              {},
              button(`${h.section.spoken_heading}: `, () => {
                selected = h.section.id;
                current = h.block.id;
                focusAfter = `passage-${h.block.id}`;
                render();
                saveReading(h.section.id, h.block.id);
              }, { class: "button button--link" }),
              h.before,
              el("mark", {}, h.match),
              h.after,
            ),
          ),
        ),
      ),
    ...(view?.project ? boothBar(view.project) : []),
    view?.project && proofPanel(view.project, s),
    view?.project && editorPanel(view.project, s),
    text,
    el(
      "div",
      { class: "section-nav actions" },
      index > 0 && button(`Previous: ${m.sections[index - 1]!.spoken_heading}`, () => choose(m.sections[index - 1]!.id, true)),
      index < m.sections.length - 1 && button(`Next: ${m.sections[index + 1]!.spoken_heading}`, () => choose(m.sections[index + 1]!.id, true)),
    ),
    view?.project && takesPanel(view.project, s),
    notesPanel(m, s, notes),
  );
}

function passageKey(e: KeyboardEvent, m: Manifest, s: Section, i: number, index: number): void {
  const go = (to: number) => {
    const id = s.blocks[Math.max(0, Math.min(s.blocks.length - 1, to))];
    if (id) root.querySelector<HTMLElement>(`[data-block="${CSS.escape(id)}"]`)?.focus();
  };
  switch (e.key) {
    case "ArrowDown":
      go(i + 1);
      break;
    case "ArrowUp":
      go(i - 1);
      break;
    case "Home":
      go(0);
      break;
    case "End":
      go(s.blocks.length - 1);
      break;
    case "PageDown":
      if (index < m.sections.length - 1) choose(m.sections[index + 1]!.id, true);
      break;
    case "PageUp":
      if (index > 0) choose(m.sections[index - 1]!.id, true);
      break;
    default:
      return;
  }
  e.preventDefault();
}

function setPrefs(next: ReadingPrefs, focus: string): void {
  prefs = next;
  localStorage.setItem("narrate-reading", JSON.stringify(prefs));
  focusAfter = focus;
  render();
}

/** Saves the reading position a moment after it settles (the engine journals it; it is saved with the project). */
function saveReading(section: string, block: string): void {
  window.clearTimeout(readingSaveTimer);
  readingSaveTimer = window.setTimeout(() => {
    void invoke<BookView>("book_apply", { op: { op: "set_reading", position: { section, block, offset: 0 } } }).then((v) => {
      if (view?.project && v.project) view.project.manifest.reading = v.project.manifest.reading;
    }).catch(() => {});
  }, 400);
}

// ---- Notes (3.07) -----------------------------------------------------------------------------------------------

function noteAside(n: Note, attached: boolean): HTMLElement {
  return el(
    "aside",
    { class: `note note--${n.kind}`, "aria-label": noteTitle(n) },
    el("span", { class: "note-label" }, attached ? `Note on this passage: ${noteTitle(n)}` : noteTitle(n)),
    n.text && el("span", { class: "note-text" }, ` ${n.text}`),
  );
}

function targetWords(t: NoteTarget, m: Manifest): string {
  if (t.to === "book") return "the whole book";
  if (t.to === "section") return `the section “${m.sections.find((s) => s.id === t.id)?.spoken_heading ?? "?"}”`;
  return "a passage";
}

function notesPanel(m: Manifest, s: Section, notes: Note[]): HTMLElement {
  return el(
    "section",
    { class: "notes-panel", "aria-labelledby": "notes-heading" },
    el("h3", { id: "notes-heading" }, `Notes for this section (${notes.length})`),
    notes.length === 0 && el("p", { class: "muted" }, "No notes yet. Notes are for you: they are never part of the spoken text or the proofing transcript."),
    el(
      "ul",
      { class: "note-list" },
      ...notes.map((n) =>
        el(
          "li",
          { class: `note note--${n.kind}` },
          el("strong", {}, noteTitle(n)),
          el("span", { class: "muted" }, ` (on ${targetWords(n.applies_to, m)})`),
          n.text && el("p", {}, n.text),
          n.link && el("p", { class: "muted" }, `Link: ${n.link}`),
          el(
            "div",
            { class: "actions" },
            n.reference && button("Play the clip", () => void call("book_play_clip", { reference: n.reference }), { class: "button button--small", "aria-label": `Play the clip for ${noteTitle(n)}` }),
            playing && button("Stop", () => void call("stop_playback"), { class: "button button--small" }),
            button("Change", () => editNote(n), { class: "button button--small", "aria-label": `Change the note: ${noteTitle(n)}` }),
            button("Remove", () => void apply({ op: "remove_note", note: n.id }, "add-note").then((ok) => ok && say("Removed the note.")), { class: "button button--small", "aria-label": `Remove the note: ${noteTitle(n)}` }),
          ),
        ),
      ),
    ),
    noteDraft ? noteForm(m, s) : button("Add a note...", () => startNote("section"), { "data-key": "add-note" }),
  );
}

function startNote(target: "book" | "section" | "block"): void {
  noteDraft = { id: null, kind: target === "book" ? "pronunciation" : "general", target, word: "", respelling: "", name: "", text: "", link: "", reference: null };
  focusAfter = "note-kind";
  render();
  root.querySelector(".notes-panel")?.scrollIntoView({ block: "nearest" });
}

function editNote(n: Note): void {
  noteDraft = {
    id: n.id,
    kind: n.kind,
    target: n.applies_to.to,
    word: n.kind === "pronunciation" ? n.word : "",
    respelling: n.kind === "pronunciation" ? n.respelling : "",
    name: n.kind === "character" ? n.name : "",
    text: n.text,
    link: n.link ?? "",
    reference: n.reference ?? null,
  };
  focusAfter = "note-kind";
  render();
}

function noteForm(m: Manifest, s: Section): HTMLElement {
  const d = noteDraft!;
  const kind = el("select", { id: "note-kind", "data-key": "note-kind" }, ...([["pronunciation", "Pronunciation"], ["character", "Character"], ["viewpoint", "Point of view"], ["general", "General"]] as const).map(([v, w]) => el("option", { value: v, selected: d.kind === v }, w)));
  kind.addEventListener("change", () => {
    d.kind = kind.value as NoteKind["kind"];
    focusAfter = "note-kind";
    render();
  });
  const target = el("select", { id: "note-target" }, el("option", { value: "book", selected: d.target === "book" }, "The whole book"), el("option", { value: "section", selected: d.target === "section" }, `This section (${s.spoken_heading})`), current && el("option", { value: "block", selected: d.target === "block" }, "The passage at the reading position"));
  target.addEventListener("change", () => (d.target = target.value as "book" | "section" | "block"));
  const bind = (id: string, key: "word" | "respelling" | "name" | "link", label: string) => {
    const box = field(label, id, d[key]);
    box.querySelector("input")!.addEventListener("input", (e) => (d[key] = (e.target as HTMLInputElement).value));
    return box;
  };
  const text = el("textarea", { id: "note-text", rows: "3" }, d.text);
  text.addEventListener("input", () => (d.text = text.value));
  return el(
    "form",
    { class: "note-form", "aria-labelledby": "note-form-heading" },
    el("h4", { id: "note-form-heading" }, d.id ? "Change the note" : "A new note"),
    el("div", { class: "field" }, el("label", { for: "note-kind" }, "Kind"), kind),
    el("div", { class: "field" }, el("label", { for: "note-target" }, "Applies to"), target),
    d.kind === "pronunciation" && bind("note-word", "word", "The word as written"),
    d.kind === "pronunciation" && bind("note-respelling", "respelling", "How to say it (a respelling)"),
    d.kind === "character" && bind("note-name", "name", "Character's name"),
    el("div", { class: "field" }, el("label", { for: "note-text" }, "Note"), text),
    bind("note-link", "link", "A link for looking it up (optional)"),
    el(
      "p",
      {},
      d.reference ? `Reference clip: ${d.reference.replace(/^references\//, "")}. ` : "No reference clip. ",
      button(d.reference ? "Choose another clip..." : "Attach a clip...", () => void call<string | null>("book_attach_clip").then((r) => {
        if (r) {
          d.reference = r;
          focusAfter = "note-save";
          render();
          say("Copied the clip into the project.");
        }
      }), { class: "button button--small" }),
      d.reference && button("Remove the clip", () => {
        d.reference = null;
        render();
      }, { class: "button button--small" }),
    ),
    el(
      "div",
      { class: "actions" },
      button("Save the note", () => void saveNote(m, s), { class: "button button--primary", "data-key": "note-save" }),
      button("Cancel", () => {
        noteDraft = null;
        focusAfter = "add-note";
        render();
      }),
    ),
  );
}

async function saveNote(m: Manifest, s: Section): Promise<void> {
  const d = noteDraft!;
  let kind: NoteKind;
  if (d.kind === "pronunciation") {
    if (!d.word.trim() || !d.respelling.trim()) return say("A pronunciation note needs the word and how to say it.");
    kind = { kind: "pronunciation", word: d.word.trim(), respelling: d.respelling.trim() };
  } else if (d.kind === "character") {
    if (!d.name.trim()) return say("A character note needs the character's name.");
    kind = { kind: "character", name: d.name.trim() };
  } else kind = { kind: d.kind };
  const block = current && s.blocks.includes(current) ? current : s.blocks[0];
  const applies_to: NoteTarget = d.target === "book" ? { to: "book" } : d.target === "section" || !block ? { to: "section", id: s.id } : { to: "block", id: block };
  const body = { kind, applies_to, text: d.text.trim(), reference: d.reference, link: d.link.trim() || null };
  const ok = await apply(d.id ? { op: "edit_note", note: d.id, ...body } : { op: "add_note", ...body }, "add-note");
  if (ok) {
    noteDraft = null;
    render();
    say(d.id ? "Changed the note." : "Added the note.");
  }
  void m;
}

// ---- Revisions (3.08) -------------------------------------------------------------------------------------------

function revisions(m: Manifest): HTMLElement {
  return el(
    "details",
    { class: "revisions" },
    el("summary", {}, `Manuscript revisions (${m.revisions.length})`),
    el(
      "ul",
      {},
      ...m.revisions.map((r) =>
        el(
          "li",
          {},
          `Revision ${r.number}: ${r.source.original_name}, imported ${r.imported_at.replace("T", " ").replace("Z", " UTC")}`,
          r.locked ? " (locked)" : "",
          m.recording_revision === r.id ? " (recording against this)" : "",
          m.current_revision === r.id ? " (shown)" : "",
        ),
      ),
    ),
  );
}

async function importManuscript(): Promise<void> {
  const v = await call<BookView | null>("book_import");
  if (v) {
    previewPick = null;
    focusAfter = "preview";
    setView(v);
  }
}

// ---- Start ------------------------------------------------------------------------------------------------------

export async function startBook(): Promise<void> {
  if (!isTauri()) {
    root.replaceChildren(el("p", {}, "Book projects run in the OpenStage Narrate program; this browser preview cannot reach them."));
    return;
  }
  initPacing(render);
  await listen("book-changed", async () => {
    const v = await call<BookView>("book_view");
    previewPick = null;
    focusAfter = "preview";
    setView(v);
  });
  await listen<string>("book-error", (e) => say(e.payload));
  await listen<boolean>("drop-hover", (e) => {
    if (!showing()) return;
    dropWords.textContent = view?.project ? "Drop the manuscript to import it" : "Open or make a project first, then drop the manuscript";
    dropVeil.hidden = !e.payload;
  });
  await listen<{ playing: boolean; error: string | null }>("playback", (e) => {
    if (e.payload.error) say(e.payload.error);
    // Drawn again only when playing starts or stops, not at every report of its place.
    if (e.payload.playing === playing && !e.payload.error) return;
    playing = e.payload.playing;
    if (showing() && view?.project) render();
  });
  await initProof({
    setView: (v) => setView(v),
    render: () => render(),
    project: () => view?.project ?? null,
    section: () => view?.project?.manifest.sections.find((x) => x.id === selected) ?? null,
    showSection: (id) => choose(id),
    goToPassage: (section, block) => {
      selected = section;
      current = block;
      focusAfter = `passage-${block}`;
      render();
      saveReading(section, block);
    },
    showing,
  });
  await initDeliver({ setView: (v) => setView(v), render: () => render(), project: () => view?.project ?? null, showing });
  await initEditor({
    setView: (v) => setView(v),
    render: () => render(),
    goToPassage: (section, block) => {
      selected = section;
      current = block;
      focusAfter = `passage-${block}`;
      render();
      saveReading(section, block);
    },
    project: () => view?.project ?? null,
    boothArmed,
    boothRecording,
    boothCommand,
  });
  await initBooth({
    setView: (v) => setView(v),
    render: () => render(),
    position: () => {
      const m = view?.project?.manifest;
      const s = m?.sections.find((x) => x.id === selected) ?? m?.sections[0];
      return s ? { section: s, block: current && s.blocks.includes(current) ? current : s.blocks[0] ?? null } : null;
    },
    next: () => {
      const s = view?.project?.manifest.sections.find((x) => x.id === selected);
      if (!s) return null;
      const i = current ? s.blocks.indexOf(current) : -1;
      const id = s.blocks[i + 1];
      if (!id) return null;
      root.querySelector<HTMLElement>(`[data-block="${CSS.escape(id)}"]`)?.focus();
      return id;
    },
    goToPassage: (section, block) => {
      selected = section;
      current = block;
      focusAfter = `passage-${block}`;
      render();
      saveReading(section, block);
    },
    project: () => view?.project ?? null,
    showing,
  });
  setView(await call<BookView>("book_view"));
}


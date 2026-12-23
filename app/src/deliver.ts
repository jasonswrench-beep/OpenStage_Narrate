// Mastering and delivery on the Book tab (checklist phase 07): each section's master and whether it matches its
// edit (7.01); presets, the book's choice and each section's, and listening to a stretch through the preset or around
// it, stages bypassed, levels matched (7.02); the suggested level (7.03); the asset list, the cover and what a person
// confirms (7.04, 7.09); split points for long sections (7.05); and making the package, with progress, cancel and the
// issues found in the encoded files, each with a place to listen (7.06 to 7.08).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AssetCheck, BookView, DeliverFinished, DeliverView, MasterRow, Op, Plan, Preset, PresetChoice, ProjectView, SplitSuggestion, Stage } from "./booktypes.ts";
import { button, el, inputValue, say, type Child } from "./dom.ts";
import { clock, coverWords, db, deliveryPreset, EQ_BANDS, EQ_SHAPE_WORDS, eqFromFields, parseClock, issueWords, measuredWords, planWords, presetStages, presetWords, progressWords, readyWords, STAGE_WORDS, stateWords } from "./deliverview.ts";

export interface DeliverHooks {
  setView(v: BookView): void;
  render(): void;
  project(): ProjectView | null;
  showing(): boolean;
}

let hooks: DeliverHooks;
let open = localStorage.getItem("narrate-deliver") === "open";
let dv: DeliverView | null = null;
let stale = true;
let fetching = false;
const plans = new Map<string, Plan>();
const splits = new Map<string, SplitSuggestion[]>();
let bypass: Stage[] = [];
let matched = true;
let editing: string | null = null;
let progress: { file: number; done: number; total: number } | null = null;
let finished: DeliverFinished | null = null;

const now = () => new Date().toISOString();
const who = () => localStorage.getItem("narrate-name") || "";

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    say(e instanceof Error ? e.message : String(e));
    return undefined;
  }
}

export function deliverOpen(): boolean {
  return open;
}

export function deliverBookChanged(): void {
  stale = true;
}

export function deliverClosed(): void {
  dv = null;
  stale = true;
  plans.clear();
  splits.clear();
  finished = null;
}

async function refresh(): Promise<void> {
  if (fetching) return;
  fetching = true;
  try {
    const v = await call<DeliverView>("deliver_view");
    if (v) {
      dv = v;
      stale = false;
    }
  } finally {
    fetching = false;
  }
  hooks.render();
}

async function apply(op: Op, done?: string): Promise<void> {
  const v = await call<BookView>("book_apply", { op });
  if (!v) return;
  stale = true;
  hooks.setView(v);
  if (done) say(done);
}

function setOpen(on: boolean): void {
  open = on;
  localStorage.setItem("narrate-deliver", on ? "open" : "closed");
  stale = true;
  hooks.render();
  say(on ? "Mastering and delivery is open, below the book's details." : "Closed mastering and delivery.");
}

export function deliverToggleButton(): HTMLElement {
  return button(open ? "Close delivery" : "Master and deliver", () => setOpen(!open), { "aria-expanded": String(open), "data-key": "deliver-toggle" });
}

// ---- Masters, presets and levels (7.01 to 7.03) -----------------------------------------------------------------

async function master(section: string | null): Promise<void> {
  say(section ? "Mastering..." : "Mastering every section that needs it...");
  const v = await call<DeliverView>("deliver_master", { section });
  if (v) {
    dv = v;
    say(section ? "Mastered." : "Every section is mastered.");
    hooks.render();
  }
}

async function suggest(r: MasterRow): Promise<void> {
  const p = await call<Plan>("deliver_suggest", { section: r.section });
  if (!p) return;
  plans.set(r.section, p);
  hooks.render();
  say(planWords(p, r.trimDb).join(" "));
}

async function hear(r: MasterRow, processed: boolean, from = 0): Promise<void> {
  const m = await call<number>("deliver_listen", { section: r.section, from, processed, bypass, matched });
  if (m === undefined) return;
  const how = processed ? `as mastered${bypass.length ? `, without ${bypass.map((b) => STAGE_WORDS[b].toLowerCase()).join(" and ")}` : ""}${matched ? `, level-matched (${db(m)})` : ""}` : "unprocessed";
  say(`Playing ${r.heading} ${how}, from ${clock(from / r.rate)}.`);
}

function choiceValue(c: PresetChoice | null): string {
  if (!c || c.use === "book") return "book";
  return c.use === "unprocessed" ? "unprocessed" : `named:${c.preset}`;
}

function parseChoice(v: string): PresetChoice {
  if (v === "book") return { use: "book" };
  if (v === "unprocessed") return { use: "unprocessed" };
  return { use: "named", preset: v.slice(6) };
}

function presetSelect(id: string, label: string, value: string, withBook: boolean, onChange: (v: string) => void): HTMLElement {
  const s = el("select", { id }, ...(withBook ? [el("option", { value: "book" }, "The book's choice")] : []), el("option", { value: "unprocessed" }, "Unprocessed"), ...(dv?.presets ?? []).map((p) => el("option", { value: `named:${p.name}` }, p.name)));
  s.value = value;
  s.addEventListener("change", () => onChange(s.value));
  return el("label", { class: "inline-label", for: id }, `${label} `, s);
}

function num(id: string): number | null {
  const v = inputValue(document, id);
  if (v === "") return null;
  const n = Number(v.replace("−", "-"));
  return Number.isFinite(n) ? n : NaN;
}

function presetEditor(p: Preset): HTMLElement {
  const f = (id: string, label: string, value: number | null | undefined, hint: string) => el("div", { class: "field" }, el("label", { for: id }, label), el("input", { type: "text", inputmode: "decimal", id, value: value === null || value === undefined ? "" : String(value), "aria-describedby": `${id}-hint` }), el("span", { id: `${id}-hint`, class: "muted" }, hint));
  return el(
    "form",
    { class: "panel", "aria-label": `Preset ${p.name}` },
    el("h4", {}, `Preset: ${p.name}`),
    el(
      "div",
      { class: "field" },
      el("label", { class: "inline-label", for: "pre-hum" }, el("input", { type: "checkbox", id: "pre-hum", checked: !!p.remove_hum, "aria-describedby": "pre-hum-hint" }), " Remove mains hum"),
      el("span", { id: "pre-hum-hint", class: "muted" }, "50 or 60 Hz hum and its harmonics, found in the approved room tone; removed at those frequencies only, and nothing done when there is none"),
    ),
    f("pre-hp", "High-pass (Hz)", p.high_pass_hz, "20 to 300; empty: off"),
    f("pre-nr", "Noise reduction, at most (dB)", p.noise_reduction?.reduction_db, "0 to 30; learned from the approved room tone; empty: off"),
    f("pre-exp", "Expander opens above the room tone (dB)", p.expander?.above_room_tone_db, "0 to 30; lowers the gaps between phrases; empty: off"),
    f("pre-exr", "Expander lowers the gaps by at most (dB)", p.expander?.range_db ?? 6, "0 to 20"),
    eqFields(p),
    f("pre-cthr", "Compressor threshold (dB)", p.compressor?.threshold_db, "−60 to 0; empty: no compressor"),
    f("pre-crat", "Compressor ratio", p.compressor?.ratio ?? 2, "1 to 20"),
    f("pre-dfreq", "De-esser from (Hz)", p.de_esser?.frequency_hz, "2000 to 12000; empty: no de-esser"),
    f("pre-dthr", "De-esser threshold (dB)", p.de_esser?.threshold_db ?? -30, "−60 to 0"),
    f("pre-gain", "Gain (dB)", p.gain_db, "−24 to 24, added to each chapter's trim"),
    f("pre-lim", "Limiter ceiling (dBFS)", p.limiter?.ceiling_db, "−12 to 0; −4 leaves room under ACX's −3 for encoding; empty: no limiter"),
    el(
      "div",
      { class: "actions" },
      button("Save the preset", () => {
        const nr = num("pre-nr"), exp = num("pre-exp"), exr = num("pre-exr");
        if ([nr, exp, exr].some((x) => Number.isNaN(x))) return say("Each setting is a number, or empty for off.");
        const hp = num("pre-hp"), cthr = num("pre-cthr"), crat = num("pre-crat"), dfreq = num("pre-dfreq"), dthr = num("pre-dthr"), gain = num("pre-gain"), lim = num("pre-lim");
        if ([hp, cthr, crat, dfreq, dthr, gain, lim].some((x) => Number.isNaN(x))) return say("Each setting is a number, or empty for off.");
        const removeHum = (document.getElementById("pre-hum") as HTMLInputElement | null)?.checked ?? false;
        const value = (id: string) => (document.getElementById(id) as HTMLInputElement | HTMLSelectElement | null)?.value ?? "";
        const eq = eqFromFields(Array.from({ length: EQ_BANDS }, (_, i) => ({ shape: value(`pre-eq${i + 1}-shape`), hz: value(`pre-eq${i + 1}-hz`), gain: value(`pre-eq${i + 1}-gain`), q: value(`pre-eq${i + 1}-q`) })));
        if (typeof eq === "string") return say(eq);
        const next: Preset = {
          ...p,
          high_pass_hz: hp,
          remove_hum: removeHum,
          eq,
          noise_reduction: nr === null ? null : { reduction_db: nr },
          expander: exp === null ? null : { above_room_tone_db: exp, ratio: p.expander?.ratio ?? 2, range_db: exr ?? 6, release_ms: p.expander?.release_ms ?? 150 },
          compressor: cthr === null ? null : { threshold_db: cthr, ratio: crat ?? 2, attack_ms: 10, release_ms: 150, makeup_db: 0 },
          de_esser: dfreq === null ? null : { frequency_hz: dfreq, threshold_db: dthr ?? -30, max_reduction_db: 6 },
          gain_db: gain ?? 0,
          limiter: lim === null ? null : { ceiling_db: lim, release_ms: 100, lookahead_ms: 5 },
        };
        editing = null;
        void apply({ op: "save_preset", preset: next }, `Saved ${p.name}: ${presetWords(next)}.`);
      }, { class: "button button--primary" }),
      button("Cancel", () => {
        editing = null;
        hooks.render();
      }),
    ),
  );
}

/** The preset's bands of equalisation (7b.08): each a shape (or off), a frequency, a gain, and a width for a peak. */
function eqFields(p: Preset): HTMLElement {
  const bands = p.eq ?? [];
  const rows = Array.from({ length: EQ_BANDS }, (_, i) => {
    const b = bands[i];
    const id = `pre-eq${i + 1}`;
    const shape = el(
      "select",
      { id: `${id}-shape` },
      ...(["off", "low_shelf", "peak", "high_shelf"] as const).map((s) => el("option", { value: s, selected: (b?.shape ?? "off") === s }, s === "off" ? "Off" : EQ_SHAPE_WORDS[s].charAt(0).toUpperCase() + EQ_SHAPE_WORDS[s].slice(1))),
    );
    const input = (part: string, label: string, value: number | undefined) => el("label", { class: "inline-label", for: `${id}-${part}` }, `${label} `, el("input", { type: "text", inputmode: "decimal", id: `${id}-${part}`, class: "number-input", value: value === undefined ? "" : String(value) }));
    return el(
      "div",
      { class: "actions", role: "group", "aria-label": `Band ${i + 1}` },
      el("label", { class: "inline-label", for: `${id}-shape` }, `Band ${i + 1} `, shape),
      input("hz", "Frequency (Hz)", b?.hz),
      input("gain", "Gain (dB)", b?.gain_db),
      input("q", "Width, for a peak (Q)", b?.q),
    );
  });
  return el(
    "fieldset",
    { class: "field", "aria-describedby": "pre-eq-hint" },
    el("legend", {}, "Equalisation"),
    el("p", { id: "pre-eq-hint", class: "muted" }, `Up to ${EQ_BANDS} bands, after the expander: a low shelf raises or lowers everything below its frequency, a high shelf everything above, a peak a band around it (a higher width number is narrower). Gain −15 to +15 dB; a band left off is not used.`),
    ...rows,
  );
}

function presetsBlock(v: DeliverView): HTMLElement {
  return el(
    "section",
    { "aria-labelledby": "dl-presets" },
    el("h3", { id: "dl-presets" }, "Presets"),
    v.presets.length === 0 && el("p", { class: "muted" }, "No presets yet: masters are the performance as edited. A delivery preset removes rumble and holds the peaks under ACX's limit; each chapter's level is its trim."),
    el("ul", {}, ...v.presets.map((p) => el("li", {}, el("strong", {}, p.name), `: ${presetWords(p)}. `, button("Change", () => {
      editing = p.name;
      hooks.render();
    }, { class: "button button--small" }), button("Remove", () => void apply({ op: "remove_preset", name: p.name }, `Removed ${p.name}.`), { class: "button button--small" })))),
    editing && v.presets.find((p) => p.name === editing) ? presetEditor(v.presets.find((p) => p.name === editing)!) : null,
    el(
      "div",
      { class: "actions" },
      !v.presets.some((p) => p.name === "Delivery") && button("Add a delivery preset", () => void apply({ op: "save_preset", preset: deliveryPreset("Delivery", hooks.project()?.manifest.narrator ?? "") }, "Added the Delivery preset: high-pass 80 Hz, limiter at −4 dBFS.")),
      presetSelect("dl-book-preset", "The book is mastered with", v.bookPreset ? `named:${v.bookPreset}` : "unprocessed", false, (val) => void apply({ op: "choose_preset", section: null, choice: parseChoice(val) }, "Chose the book's preset.")),
    ),
  );
}

function sectionRow(r: MasterRow): HTMLElement {
  const plan = plans.get(r.section);
  return el(
    "li",
    { class: "deliver-row" },
    el("h4", {}, r.heading || "(no heading)", el("span", { class: "muted" }, ` ${clock(r.seconds)}`)),
    el("p", { class: `state state--${r.state}` }, `${stateWords(r)}.`, r.preset ? ` Preset: ${r.preset}.` : " Unprocessed.", ` Trim ${db(r.trimDb)}.`),
    r.master?.measured && el("p", { class: "muted" }, measuredWords(r)),
    r.hasEdit &&
      el(
        "div",
        { class: "actions" },
        button(r.state === "current" ? "Master again" : "Master", () => void master(r.section), { class: "button button--small" }),
        button("Suggest the level", () => void suggest(r), { class: "button button--small" }),
        button("Listen as mastered", () => void hear(r, true), { class: "button button--small" }),
        button("Listen unprocessed", () => void hear(r, false), { class: "button button--small" }),
        button("Stop", () => void call("stop_playback"), { class: "button button--small" }),
        presetSelect(`dl-choice-${r.section}`, "Preset", choiceValue(r.choice), true, (val) => void apply({ op: "choose_preset", section: r.section, choice: parseChoice(val) }, `Chose the preset for ${r.heading}.`)),
      ),
    plan &&
      el(
        "div",
        { class: "callout", role: "region", "aria-label": `Suggested level for ${r.heading}` },
        ...planWords(plan, r.trimDb).map((w) => el("p", {}, w)),
        button("Use this level", () => {
          plans.delete(r.section);
          void apply({ op: "set_trim", section: r.section, trim_db: plan.trim_db }, `Set ${r.heading}'s trim to ${db(plan.trim_db)}. Master it again to use it.`);
        }, { class: "button button--primary" }),
      ),
  );
}

function listeningOptions(): HTMLElement {
  const box = (id: string, label: string, checked: boolean, onChange: (on: boolean) => void) => {
    const i = el("input", { type: "checkbox", id, checked });
    i.addEventListener("change", () => onChange(i.checked));
    return el("label", { class: "inline-label", for: id }, i, ` ${label}`);
  };
  const stages: Stage[] = ["hum", "high_pass", "noise_reduction", "expander", "eq", "compressor", "de_esser", "gain", "limiter"];
  return el(
    "fieldset",
    {},
    el("legend", {}, "Listening as mastered"),
    box("dl-matched", "Match the level to the unprocessed performance (a fair comparison)", matched, (on) => (matched = on)),
    ...stages.map((s) => box(`dl-bypass-${s}`, `Bypass ${STAGE_WORDS[s].toLowerCase()}`, bypass.includes(s), (on) => (bypass = on ? [...bypass, s] : bypass.filter((x) => x !== s)))),
  );
}

// ---- The package (7.04 to 7.09) -----------------------------------------------------------------------------------

async function suggestSplit(section: string): Promise<void> {
  const s = await call<SplitSuggestion[]>("deliver_suggest_split", { section });
  if (!s) return;
  splits.set(section, s);
  hooks.render();
  say(s.length ? `${s.length} split point(s) suggested.` : "This section fits in one file.");
}

/** Who is confirming: kept with proof-listening's, so a name is written once. */
function nameField(): HTMLElement {
  const i = el("input", { type: "text", id: "dl-name", value: who(), autocomplete: "name" });
  i.addEventListener("change", () => {
    localStorage.setItem("narrate-name", i.value.trim());
    say(i.value.trim() ? `Confirmations will say ${i.value.trim()}.` : "No name: write one to confirm.");
  });
  return el("div", { class: "field" }, el("label", { for: "dl-name" }, "Your name, for what you confirm"), i);
}

const CHECK_BUTTON: Record<AssetCheck, string> = {
  credits: "I listened to the credits",
  cover: "I looked at the cover",
  file_names: "The names are right",
  sample_content: "I listened to the sample",
  continuation_headings: "I listened to each part's start",
};

function packageBlock(v: DeliverView): HTMLElement {
  const l = v.list;
  const parts = (a: (typeof l.listening)[number]) => a.parts.map((p) => el("li", {}, `${p.file_name} (${clock(p.seconds)})${p.heading ? `, starts “${p.heading}”` : ""}`));
  // Sections with a file longer than the profile allows, or already split (so the points can be looked at again).
  const long = l.listening.filter((a) => a.parts.length > 1 || a.parts.some((p) => p.seconds > v.fileLimitSeconds));
  const rateOf = (section: string) => v.sections.find((s) => s.section === section)?.rate ?? 44100;
  return el(
    "section",
    { "aria-labelledby": "dl-package" },
    el("h3", { id: "dl-package" }, "The package"),
    el("p", { role: "status" }, readyWords(l, v.encoder.found)),
    el("h4", {}, "In listening order"),
    el("ol", {}, ...l.listening.flatMap(parts)),
    el("h4", {}, "Retail sample, kept apart"),
    l.samples.length ? el("ul", {}, ...l.samples.flatMap(parts)) : el("p", { class: "muted" }, "None yet."),
    l.problems.length > 0 && el("div", { class: "callout callout--warning" }, el("h4", {}, "What stops the package"), el("ul", {}, ...l.problems.map((w) => el("li", {}, w)))),
    l.warnings.length > 0 && el("div", { class: "callout" }, el("h4", {}, "Worth fixing"), el("ul", {}, ...l.warnings.map((w) => el("li", {}, w)))),
    ...long.map((a) =>
      el(
        "div",
        { class: "callout" },
        button(`Suggest where to split ${a.spoken_heading}`, () => void suggestSplit(a.section), { class: "button button--small" }),
        splits.get(a.section) &&
          el(
            "div",
            {},
            el(
              "ol",
              {},
              ...splits.get(a.section)!.map((s, i) => {
                const at = `dl-split-${a.section}-${i}-at`;
                const heading = `dl-split-${a.section}-${i}-heading`;
                return el(
                  "li",
                  {},
                  el("p", { class: "muted" }, s.pause ? "Suggested in a pause." : "No pause was found nearby: listen and move it."),
                  el("div", { class: "field" }, el("label", { for: at }, "Split at (minutes:seconds)"), el("input", { type: "text", id: at, value: clock(s.point.at / rateOf(a.section)) })),
                  el("div", { class: "field" }, el("label", { for: heading }, "The next part starts with"), el("input", { type: "text", id: heading, value: s.point.heading })),
                );
              }),
            ),
            button("Use these split points", () => {
              const rate = rateOf(a.section);
              const points = splits.get(a.section)!.map((_, i) => ({ at: parseClock(inputValue(document, `dl-split-${a.section}-${i}-at`)), heading: inputValue(document, `dl-split-${a.section}-${i}-heading`) }));
              const bad = points.findIndex((p) => p.at === null || !p.heading);
              if (bad >= 0) return say(`Split ${bad + 1} needs a time such as 1:58:30 and a heading.`);
              // Once set, the parts above show the points; the suggestions would only disagree with them.
              splits.delete(a.section);
              void apply({ op: "set_split", section: a.section, points: points.map((p) => ({ at: Math.round(p.at! * rate), heading: p.heading })) }, "Split points set. Record each continuation heading and place it at its split point.");
            }, { class: "button button--primary" }),
          ),
      ),
    ),
    el("h4", {}, "The cover"),
    el("p", {}, v.cover ? `${v.cover.original_name} (kept in the project as ${v.cover.file}).` : "No cover picture yet.", " ", button(v.cover ? "Choose another cover..." : "Choose the cover...", () => void call<DeliverView | null>("deliver_cover").then((x) => {
      if (x) {
        dv = x;
        say("Cover added.");
        hooks.render();
      }
    }), { class: "button button--small" }), v.cover && " ", v.cover && button("Leave the cover out", () => void apply({ op: "set_cover", cover: null }, "The package has no cover now. The picture stays in the project's references folder."), { class: "button button--small" })),
    l.cover.length > 0 && el("ul", {}, ...l.cover.map((c) => el("li", {}, coverWords(c)))),
    el("h4", {}, "What you confirm"),
    nameField(),
    el(
      "ul",
      {},
      ...l.confirmations.map((c) =>
        el("li", {}, `${c.what} `, c.by ? el("strong", {}, `Confirmed by ${c.by[0]}.`) : el("span", {}, c.out_of_date ? "Confirmed before, but it has changed since. " : "Not confirmed. "), !c.by && button(CHECK_BUTTON[c.item], () => {
          if (!who()) {
            document.getElementById("dl-name")?.focus();
            return say("Write your name first, so the confirmation says who made it.");
          }
          void apply({ op: "confirm_asset", item: c.item, by: who(), at: now() }, "Confirmed.");
        }, { class: "button button--small" })),
      ),
    ),
  );
}

function makeBlock(v: DeliverView): HTMLElement {
  const running = v.running || progress !== null;
  return el(
    "section",
    { "aria-labelledby": "dl-make" },
    el("h3", { id: "dl-make" }, "Make the package"),
    el("p", {}, v.encoder.found ? `MP3 encoder: LAME ${v.encoder.version}. Files are 44.1 kHz, 192 kbps constant, mono.` : `MP3 encoder: ${v.encoder.problem}`),
    el(
      "div",
      { class: "actions" },
      button("Master every section that needs it", () => void master(null)),
      button("Make the package", () => {
        finished = null;
        progress = { file: 0, done: 0, total: 1 };
        void call("deliver_run").then((ok) => {
          if (ok === undefined) progress = null;
          hooks.render();
        });
        say("Making the package: encoding, then checking every file.");
      }, { class: "button button--primary", disabled: running || !v.encoder.found || v.list.problems.length > 0 }),
      running && button("Cancel", () => void call("deliver_cancel"), {}),
    ),
    !running && v.masterRoom && el("p", { class: "callout callout--warning" }, v.masterRoom),
    !running && v.packageRoom && el("p", { class: "callout callout--warning" }, v.packageRoom),
    progress && el("p", {}, el("progress", { max: String(progress.total), value: String(progress.done), "aria-label": "Making the package" }), " ", progressWords(progress.done, progress.total, null)),
    finished &&
      el(
        "div",
        { class: `callout${finished.promoted && finished.complete ? "" : " callout--warning"}`, role: "region", "aria-label": "The package" },
        el("p", {}, finished.error ? `Not made: ${finished.error}` : finished.promoted ? `${finished.complete ? "Ready to upload" : "Made, but incomplete: something still needs you"}. In ${finished.folder}.` : `Not delivered: a file fails a check. It is kept in ${finished.folder} to look at.`),
        !finished.error && button("Open the folder", () => void call("deliver_open_folder", { staging: !finished!.promoted }), { class: "button button--small" }),
        finished.issues.length > 0 && el("ul", {}, ...finished.issues.map((i) => el("li", {}, issueWords(i), " ", i.section !== null && i.edit_frame !== null && button("Listen here", () => {
          const r = dv?.sections.find((s) => s.section === i.section);
          if (r) void hear(r, true, Math.max(0, i.edit_frame! - 2 * r.rate));
        }, { class: "button button--small" })))),
      ),
    v.latest && el("p", { class: "muted" }, `Latest delivery: ${v.latest.folder}, ${v.latest.manifest.files.length} files, ${v.latest.manifest.complete ? "complete" : "incomplete"}.${v.latest.manifest.changes ? ` Made again: ${v.latest.manifest.changes.made_again.join(", ") || "none"}.` : ""} `, button("Open it", () => void call("deliver_open_folder", { staging: false }), { class: "button button--small" })),
  );
}

export function deliverPanel(_project: ProjectView): Child {
  if (!open) return null;
  if (stale && !fetching) void refresh();
  if (!dv) return el("section", { class: "panel deliver", "aria-labelledby": "dl-heading" }, el("h2", { id: "dl-heading" }, "Mastering and delivery"), el("p", {}, "Reading the package..."));
  return el(
    "section",
    { class: "panel deliver", "aria-labelledby": "dl-heading" },
    el("h2", { id: "dl-heading", tabindex: "-1" }, "Mastering and delivery"),
    presetsBlock(dv),
    el("section", { "aria-labelledby": "dl-sections" }, el("h3", { id: "dl-sections" }, "Sections"), listeningOptions(), el("ul", { class: "deliver-rows" }, ...dv.sections.map(sectionRow))),
    packageBlock(dv),
    makeBlock(dv),
  );
}

export async function initDeliver(h: DeliverHooks): Promise<void> {
  hooks = h;
  await listen<{ file: number; done: number; total: number }>("deliver-progress", (e) => {
    // Several files are encoded at once, so progress comes from different files in turn: the panel is drawn again
    // only when the package starts; after that only the bar moves.
    const first = progress === null;
    progress = e.payload;
    if (hooks.showing() && open) {
      const bar = document.querySelector<HTMLProgressElement>(".deliver progress");
      if (bar && !first) {
        bar.max = e.payload.total;
        bar.value = e.payload.done;
      } else hooks.render();
    }
  });
  await listen<DeliverFinished>("deliver-finished", (e) => {
    progress = null;
    finished = e.payload;
    stale = true;
    say(e.payload.error ? `The package was not made: ${e.payload.error}` : e.payload.promoted ? (e.payload.complete ? "The package is ready to upload." : "The package was made, but it is incomplete.") : "A file fails a check; the package was not delivered.");
    if (hooks.showing()) hooks.render();
  });
  await listen<[number, number]>("deliver-mastering", (e) => say(`Mastered ${e.payload[0]} of ${e.payload[1]}...`));
}

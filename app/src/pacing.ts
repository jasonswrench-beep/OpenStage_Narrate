// Scrolling the text at a reading pace (owner's request, 2026-12-03). The section's text moves up at the narrator's
// pace in words a minute, worked out from the section's height and its words (`pacePixelsPerSecond`). It holds while
// the booth's take is paused, stops when the take stops or the text runs out, and the narrator can still scroll by
// hand: the pace carries on from wherever the text is. The words and the arithmetic are in bookview.ts.

import { clampPace, pacePixelsPerSecond, paceWords, PACE_STEP, readPace, words } from "./bookview.ts";
import { button, el, say } from "./dom.ts";

let wpm = readPace(localStorage.getItem("narrate-pace"));
let running = false;
let held = false;
let last = 0;
let carry = 0;
let rate = 0;
let measured = 0;
let redraw: () => void = () => {};

/** What draws the page again when the pace's state changes (the Book tab's render). */
export function initPacing(render: () => void): void {
  redraw = render;
  // Escape always stops the text, wherever the start button has scrolled to.
  document.addEventListener("keydown", (e) => {
    if (running && e.key === "Escape") pacingStop("Stopped scrolling the text.");
  });
}

export function pacingRunning(): boolean {
  return running;
}

export function pacingToggle(): void {
  if (running) pacingStop("Stopped scrolling the text.");
  else start();
}

/** Stops scrolling; says why when there is something to say. */
export function pacingStop(words?: string): void {
  if (!running) return;
  running = false;
  if (words) say(words);
  redraw();
}

/** Holds the text still (the take is paused) or lets it move again. */
export function pacingHold(on: boolean): void {
  if (held === on) return;
  held = on;
  if (running) redraw();
}

function setPace(next: number): void {
  wpm = clampPace(next);
  localStorage.setItem("narrate-pace", String(wpm));
  measured = 0;
  say(`${wpm} words a minute.`);
  redraw();
}

function start(): void {
  if (!document.querySelector(".reading")) return say("Open a section to scroll its text.");
  running = true;
  last = 0;
  carry = 0;
  measured = 0;
  say(`Scrolling the text at ${wpm} words a minute.`);
  redraw();
  requestAnimationFrame(step);
}

function step(now: number): void {
  if (!running) return;
  const text = document.querySelector<HTMLElement>(".reading");
  if (!text) return pacingStop("Stopped scrolling: the text is no longer shown.");
  // Measured again each second, so a change of text size or spacing changes the speed on screen, not the pace.
  if (now - measured > 1000) {
    let count = 0;
    text.querySelectorAll(".passage").forEach((p) => (count += words(p.textContent ?? "")));
    rate = pacePixelsPerSecond(wpm, count, text.scrollHeight);
    measured = now;
  }
  if (last && !held && !document.hidden) {
    // A slow frame still counts in full, so a busy computer keeps the pace; a stall over a second (the computer
    // asleep) is not made up in one jump.
    carry += rate * Math.min(1, (now - last) / 1000);
    const whole = Math.floor(carry);
    if (whole >= 1) {
      window.scrollBy(0, whole);
      carry -= whole;
    }
  }
  last = now;
  if (text.getBoundingClientRect().bottom <= window.innerHeight - 24) return pacingStop("Scrolling stopped: the end of the section is on screen.");
  requestAnimationFrame(step);
}

/** Start or stop, slower and faster, and the pace in words. `key` is the booth's key for starting and stopping. */
export function paceControls(key?: string): HTMLElement {
  const label = running ? "Stop scrolling" : "Scroll the text";
  return el(
    "div",
    { class: "pace", role: "group", "aria-label": "Scrolling the text at a reading pace" },
    button(key ? `${label} (${key})` : label, pacingToggle, { class: running ? "button button--small button--primary" : "button button--small", "aria-pressed": String(running), "data-key": "pace" }),
    button("Slower", () => setPace(wpm - PACE_STEP), { class: "button button--small", "aria-label": `Slower (now ${wpm} words a minute)`, "data-key": "pace-slower" }),
    button("Faster", () => setPace(wpm + PACE_STEP), { class: "button button--small", "aria-label": `Faster (now ${wpm} words a minute)`, "data-key": "pace-faster" }),
    el("span", { class: "pace-words" }, paceWords(wpm, running, held)),
  );
}

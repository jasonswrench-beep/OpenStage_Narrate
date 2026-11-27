// The OpenStage Narrate window, Phase 00: a start page that says what this build is and proves the Rust engine is
// connected (the `engine_check` command). The checker preview's screens replace it in Phase 02.
// Accessibility: one h1, sections under h2, states always in words, the status line says the result once.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { selfTestWords, type EngineCheck } from "./engine.ts";

/** The program's version, written in by build.mjs from package.json. */
declare const __NARRATE_VERSION__: string;
const VERSION = typeof __NARRATE_VERSION__ === "string" ? __NARRATE_VERSION__ : "";

const main = document.getElementById("main")!;
const status = document.getElementById("status")!;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...children: (Node | string)[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  e.append(...children);
  return e;
}

function say(message: string): void {
  // Emptied first, so the same words said twice are still read out.
  status.textContent = "";
  window.setTimeout(() => (status.textContent = message), 50);
}

function startPage(): void {
  const engine = el("section", { class: "panel", "aria-labelledby": "engine-heading" },
    el("h2", { id: "engine-heading" }, "Audio engine"),
    el("p", { class: "muted", id: "engine-result" }, "Checking the audio engine..."),
  );
  main.replaceChildren(
    el("div", { class: "welcome" },
      el("img", { src: "logo.svg", alt: "", width: "72", height: "72" }),
      el("h1", {}, "OpenStage Narrate"),
      el("p", { class: "lede" }, "Audiobook recording and production, on your own computer."),
      el("p", {}, `Development build ${VERSION}. This build only shows that the program starts and its audio engine runs. The ACX checker is the first thing it will do.`),
    ),
    engine,
  );
  void checkEngine(engine.querySelector("#engine-result")!, engine);
}

async function checkEngine(result: HTMLElement, section: HTMLElement): Promise<void> {
  if (!isTauri()) {
    result.textContent = "The audio engine runs in the OpenStage Narrate program; this browser preview cannot reach it.";
    return;
  }
  try {
    const check = await invoke<EngineCheck>("engine_check");
    const words = selfTestWords(check);
    result.className = check.selfTest.passed ? "result result--ok" : "result result--bad";
    result.textContent = words;
    const list = el("ul", { class: "libraries" });
    list.append(el("li", {}, `Engine (narrate-core) ${check.engineVersion}`));
    for (const lib of check.libraries) list.append(el("li", {}, `${lib.name} ${lib.version} (${lib.licence})`));
    section.append(el("h3", {}, "Built with"), list);
    say(words);
  } catch (e) {
    result.className = "result result--bad";
    result.textContent = `The audio engine could not be reached: ${e instanceof Error ? e.message : String(e)}`;
    say(result.textContent);
  }
}

startPage();

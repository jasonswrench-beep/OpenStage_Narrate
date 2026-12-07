// The window: two tabs in the navy bar, "Book" (projects: phase 03) and "Check files" (the ACX checker: phase 02).
// Tabs follow the ARIA tabs pattern: arrow keys move between them, the selected one is announced, and the last one
// used is remembered.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { startBook } from "./book.ts";
import { startChecker } from "./checker.ts";
import { button, el, say, warn } from "./dom.ts";
import { GUIDES } from "./guides.ts";

type Tab = "book" | "checker";

const tabs: Record<Tab, { tab: HTMLButtonElement; panel: HTMLElement }> = {
  book: { tab: document.getElementById("tab-book") as HTMLButtonElement, panel: document.getElementById("book-view")! },
  checker: { tab: document.getElementById("tab-checker") as HTMLButtonElement, panel: document.getElementById("checker-view")! },
};
const checkerOnly = document.querySelectorAll<HTMLElement>("[data-tab=checker]");

function choose(which: Tab, focus = false): void {
  // The status line belongs to the part that said it: a checker's verdict is not left showing over the book.
  if (tabs[which].panel.hidden) document.getElementById("status")!.textContent = "";
  for (const [name, t] of Object.entries(tabs) as [Tab, (typeof tabs)[Tab]][]) {
    const on = name === which;
    t.tab.setAttribute("aria-selected", String(on));
    t.tab.tabIndex = on ? 0 : -1;
    t.panel.hidden = !on;
  }
  checkerOnly.forEach((e) => (e.hidden = which !== "checker"));
  if (focus) tabs[which].tab.focus();
  localStorage.setItem("narrate-tab", which);
  if (isTauri()) void invoke("book_set_active", { view: which });
}

for (const [name, t] of Object.entries(tabs) as [Tab, (typeof tabs)[Tab]][]) {
  t.tab.addEventListener("click", () => choose(name));
  t.tab.addEventListener("keydown", (e) => {
    if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) {
      e.preventDefault();
      const order: Tab[] = ["book", "checker"];
      const i = order.indexOf(name);
      const next = e.key === "Home" ? 0 : e.key === "End" ? order.length - 1 : (i + (e.key === "ArrowRight" ? 1 : order.length - 1)) % order.length;
      choose(order[next]!, true);
    }
  });
}

// The Guides button, on every tab: a list that opens each guide installed with the program in the web browser.
// Escape, or opening a guide, closes the list and puts the focus back on the button.
const guidesButton = document.getElementById("guides-button") as HTMLButtonElement;
const guidesPanel = document.getElementById("guides-panel")!;
function showGuides(open: boolean, refocus = false): void {
  guidesPanel.hidden = !open;
  guidesButton.setAttribute("aria-expanded", String(open));
  if (open) guidesPanel.querySelector<HTMLButtonElement>("button")?.focus();
  else if (refocus) guidesButton.focus();
}
document.getElementById("guides-list")!.replaceChildren(
  ...GUIDES.map((g, index) =>
    el(
      "li",
      {},
      button(g.title, () => {
        showGuides(false, true);
        if (!isTauri()) return say("The guides open from the OpenStage Narrate program.");
        invoke("open_guide", { index }).then(
          () => say(`Opened ${g.title} in your web browser.`),
          (e) => warn(String(e)),
        );
      }, { class: "button button--link", "data-key": `guide-${index}` }),
    ),
  ),
);
guidesButton.addEventListener("click", () => showGuides(guidesPanel.hidden));
guidesPanel.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    e.preventDefault();
    showGuides(false, true);
  }
});
document.addEventListener("click", (e) => {
  if (!guidesPanel.hidden && !(e.target as Element).closest(".guides")) showGuides(false);
});

choose(localStorage.getItem("narrate-tab") === "checker" ? "checker" : "book");
// The booth can send a take to the checker (its checkpoint excerpt, checklist 4.09).
if (isTauri()) void listen<Tab>("show-tab", (e) => choose(e.payload, true));
void startBook();
void startChecker();

// The window: two tabs in the navy bar, "Book" (projects: phase 03) and "Check files" (the ACX checker: phase 02).
// Tabs follow the ARIA tabs pattern: arrow keys move between them, the selected one is announced, and the last one
// used is remembered.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { startBook } from "./book.ts";
import { startChecker } from "./checker.ts";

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

choose(localStorage.getItem("narrate-tab") === "checker" ? "checker" : "book");
// The booth can send a take to the checker (its checkpoint excerpt, checklist 4.09).
if (isTauri()) void listen<Tab>("show-tab", (e) => choose(e.payload, true));
void startBook();
void startChecker();

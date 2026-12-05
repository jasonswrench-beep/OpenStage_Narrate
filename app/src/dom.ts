// Small helpers for drawing the window, shared by the book screens and the tabs.

export type Child = Node | string | null | undefined | false;
export type Attrs = Record<string, string | boolean | undefined>;

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...children: Child[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === false) continue;
    e.setAttribute(k, v === true ? "" : v);
  }
  for (const c of children) if (c !== null && c !== undefined && c !== false) e.append(c);
  return e;
}

export function button(label: string, onClick: () => void, attrs: Attrs = {}): HTMLButtonElement {
  const b = el("button", { type: "button", class: "button", ...attrs }, label);
  b.addEventListener("click", onClick);
  return b;
}

/** A labelled text field. */
export function field(label: string, id: string, value: string, attrs: Attrs = {}): HTMLElement {
  return el("div", { class: "field" }, el("label", { for: id }, label), el("input", { type: "text", id, value, ...attrs }));
}

export function inputValue(root: ParentNode, id: string): string {
  return (root.querySelector<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>(`#${CSS.escape(id)}`)?.value ?? "").trim();
}

const status = () => document.getElementById("status")!;

/** Until when a warning keeps the status line: an ordinary message said in the same moment, by the code that made
 * the change, is not said over it. Brief, so the answer to the next thing the person does is never hidden. */
let warnedUntil = 0;

/** Says something once on the status line (read out by screen readers). */
export function say(message: string): void {
  if (Date.now() < warnedUntil) return;
  const s = status();
  s.textContent = "";
  window.setTimeout(() => (s.textContent = message), 50);
}

/** Says a warning that the message which usually follows must not cover, such as a change that could not be saved
 * after all (a full disk): "Saved" said a moment later would be untrue. */
export function warn(message: string): void {
  warnedUntil = 0;
  say(message);
  warnedUntil = Date.now() + 250;
}

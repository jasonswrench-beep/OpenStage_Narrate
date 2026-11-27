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

/** Says something once on the status line (read out by screen readers). */
export function say(message: string): void {
  const s = status();
  s.textContent = "";
  window.setTimeout(() => (s.textContent = message), 50);
}

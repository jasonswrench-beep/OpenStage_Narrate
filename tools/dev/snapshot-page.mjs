// Saves the running window's page as a standalone HTML file (development check only), for the suite's accessibility
// checker. Optionally runs a setup expression first.   node tools/dev/snapshot-page.mjs PORT OUT.html ["JS"]
import { readFileSync, writeFileSync } from "node:fs";
// The page may not fetch its own files (its content policy forbids it), so the style sheet is read from disk.
const css = JSON.stringify(readFileSync(new URL("../../app/web/style.css", import.meta.url), "utf8"));
const [port, out, setup] = process.argv.slice(2);
let targets;
for (let i = 0; i < 60; i++) {
  try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); if (targets.some((t) => t.type === "page")) break; } catch {}
  await new Promise((r) => setTimeout(r, 250));
}
const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pending = new Map();
ws.onmessage = (m) => { const d = JSON.parse(m.data); pending.get(d.id)?.(d); };
const ev = (expression) => new Promise((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } })); });
await new Promise((r) => setTimeout(r, 1500));
if (setup) await ev(setup);
const resp = (await ev(`(async () => { const css = ${css}; const doc = document.documentElement.cloneNode(true); doc.querySelectorAll("script, link[rel=stylesheet]").forEach(n => n.remove()); const st = document.createElement("style"); st.textContent = css; doc.querySelector("head").append(st); return "<!doctype html>" + String.fromCharCode(10) + doc.outerHTML; })()`));
const html = resp.result?.result?.value;
if (typeof html !== "string") { console.error(JSON.stringify(resp).slice(0, 800)); process.exit(1); }
writeFileSync(out, html);
console.log("saved", out, html.length);
process.exit(0);

// Saves a screenshot of the running window's page over WebView2's DevTools port (development check only).
import { writeFileSync } from "node:fs";
const [port, out] = process.argv.slice(2);
let targets;
for (let i = 0; i < 40; i++) {
  try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); if (targets.length) break; } catch {}
  await new Promise(r => setTimeout(r, 250));
}
await new Promise(r => setTimeout(r, 1500));
const ws = new WebSocket(targets.find(t => t.type === "page").webSocketDebuggerUrl);
await new Promise(r => ws.onopen = r);
ws.send(JSON.stringify({ id: 1, method: "Page.captureScreenshot", params: { format: "png" } }));
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id === 1) { writeFileSync(out, Buffer.from(d.result.data, "base64")); console.log("saved", out); process.exit(0); } };

// Reads the running window's page text over WebView2's DevTools port (development check only).
const port = process.argv[2];
let targets;
for (let i = 0; i < 40; i++) {
  try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); if (targets.length) break; } catch {}
  await new Promise(r => setTimeout(r, 250));
}
const page = targets.find(t => t.type === "page");
await new Promise(r => setTimeout(r, 1500));
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise(r => ws.onopen = r);
ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: "[document.title, document.body.innerText, 'RESULT-CLASS: ' + (document.getElementById('engine-result')||{}).className].join(' || ')", returnByValue: true } }));
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id === 1) { console.log(d.result?.result?.value ?? JSON.stringify(d)); ws.close(); process.exit(0); } };

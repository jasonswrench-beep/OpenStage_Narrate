// Drives a development build of the checker through WebView2's DevTools port (development check only):
// adds files with the dev-only command, checks them in a mode, waits for the results, then prints the page's text and
// saves a screenshot. Start the program with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=PORT.
//
//   node tools/dev/drive-checker.mjs PORT OUT.png MODE PATH...       MODE is files or package
//   node tools/dev/drive-checker.mjs PORT OUT.png eval "JS"          evaluate JS in the page and print the result
import { writeFileSync } from "node:fs";

const [port, out, mode, ...rest] = process.argv.slice(2);
let targets;
for (let i = 0; i < 60; i++) {
  try {
    targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    if (targets.some((t) => t.type === "page")) break;
  } catch {}
  await new Promise((r) => setTimeout(r, 250));
}
const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pending = new Map();
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (pending.has(d.id)) {
    pending.get(d.id)(d);
    pending.delete(d.id);
  }
};
const send = (method, params = {}) => new Promise((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
const evaluate = async (expression) => {
  const d = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (d.result.exceptionDetails) throw new Error(JSON.stringify(d.result.exceptionDetails));
  return d.result.result.value;
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
await wait(1500);
// The checker is under the "Check files" tab.
await evaluate(`document.getElementById("tab-checker")?.click()`);

if (mode === "eval") {
  console.log(await evaluate(rest.join(" ")));
} else {
  const inv = (cmd, args) => evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})}).then(r => JSON.stringify(r))`);
  await inv("clear_files");
  await inv("dev_add_paths", { paths: rest });
  await inv("set_mode", { mode });
  if (mode === "package") await inv("mark_rest_as_sections");
  // Redraw from the session, then press the page's own Check button.
  await evaluate(`window.dispatchEvent(new Event("focus")); new Promise(r => setTimeout(r, 400))`);
  await evaluate(`document.querySelector('[data-key="check"]').click()`);
  for (let i = 0; i < 240; i++) {
    await wait(250);
    if (await evaluate(`!!document.getElementById("results-heading") && !document.querySelector("progress")`)) break;
  }
  await wait(500);
  console.log(await evaluate(`document.activeElement?.id + " | " + document.getElementById("status").textContent`));
  console.log(await evaluate(`document.getElementById("main").innerText`));
}
const shot = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true });
writeFileSync(out, Buffer.from(shot.result.data, "base64"));
console.log("saved", out);
process.exit(0);

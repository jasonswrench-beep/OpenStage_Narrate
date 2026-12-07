// Bundles the window's web side into web/: the script and one style sheet, the suite's shared look first
// (src/openstage-ui.css, a copy of the master in the OpenStage Author repository) and then this program's own styles.
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { GUIDES, page } from "./src/guides.ts";

// The MP3 encoder ships with the program (decision D3; the resources in tauri.windows.conf.json and
// tauri.macos.conf.json).
// Build it once if it is missing.
if (process.platform === "win32" && !existsSync("../target/lame/libmp3lame.dll")) {
  console.log("Building the MP3 encoder (tools/build-lame-dll.ps1)...");
  execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "../tools/build-lame-dll.ps1"], { stdio: "inherit" });
}
if (process.platform === "darwin" && !existsSync("../target/lame/libmp3lame.dylib")) {
  console.log("Building the MP3 encoder (tools/build-lame-dylib.sh)...");
  execFileSync("bash", ["../tools/build-lame-dylib.sh"], { stdio: "inherit" });
}

// The version the window shows.
const version = JSON.parse(readFileSync("package.json", "utf-8")).version;

await build({
  entryPoints: ["src/app.ts"],
  bundle: true,
  format: "iife",
  target: "es2022",
  outfile: "web/main.js",
  logLevel: "warning",
  define: { __NARRATE_VERSION__: JSON.stringify(version) },
});
const suite = readFileSync("src/openstage-ui.css", "utf-8");
const app = readFileSync("src/app.css", "utf-8");
writeFileSync("web/style.css", `${suite}\n\n/* ---- OpenStage Narrate ---- */\n${app}`);
console.log("Built web/main.js and web/style.css");

// The guides that ship beside the program (tauri.conf.json's resources), made from docs/ each time.
mkdirSync("../target/guides", { recursive: true });
for (const g of GUIDES) writeFileSync(`../target/guides/${g.page}`, page(g, readFileSync(`../docs/${g.source}`, "utf-8"), version));
console.log(`Built ${GUIDES.map((g) => g.page).join(" and ")} in target/guides`);

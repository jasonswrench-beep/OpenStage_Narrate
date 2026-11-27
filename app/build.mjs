// Bundles the window's web side into web/: the script and one style sheet, the suite's shared look first
// (src/openstage-ui.css, a copy of the master in the OpenStage Author repository) and then this program's own styles.
import { build } from "esbuild";
import { readFileSync, writeFileSync } from "node:fs";

// The version the window shows.
const version = JSON.parse(readFileSync("package.json", "utf-8")).version;

await build({
  entryPoints: ["src/main.ts"],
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

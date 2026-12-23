import { spawn, execFileSync } from "node:child_process";
import { existsSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

// Checklist 8.06: an uninstall whose program file cannot be deleted at first. The uninstaller's hook (app/src-tauri/
// installer-hooks.nsh) deletes it again every half second for up to 30 seconds. Deleting is denied to this account
// (icacls, on the file and on its folder), so there is no program for the uninstaller to close, as with a virus scanner:
//   1. never denied: everything goes at once;
//   2. denied for 5 s: everything goes, once the file can be deleted;
//   3. denied throughout: it gives up after about 30 s with only the program file left; installing again then works,
//      and that copy uninstalls.
// The settings folder must come through unchanged. Silent throughout; the program is not started. Refuses if the program is installed.
//   node tools/dev/drive-locked-uninstall.mjs SETUP VERSION REPORT.json

const [setup, version, out] = process.argv.slice(2);
const installDir = join(process.env.LOCALAPPDATA, "OpenStage Narrate");
const settings = join(process.env.APPDATA, "com.openstageauthor.narrate");
const exe = join(installDir, "openstage-narrate.exe");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};
const ps = (command) => execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
const entries = () => Number(ps(`@(Get-ChildItem 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall' | Where-Object { $_.GetValue('DisplayName') -eq 'OpenStage Narrate' }).Count`));
const left = () => (existsSync(installDir) ? readdirSync(installDir) : null);
const settingsNow = () => (existsSync(settings) ? readdirSync(settings).sort().join() : "none");
const icacls = (...args) => execFileSync("icacls", args, { stdio: "ignore" });
const me = process.env.USERNAME;
/** Denies this account deleting the program file (on), or takes the denial away (off). Windows also lets a file go
 * when its folder allows deleting what is in it, so that is denied too, for the folder alone. */
const denyDelete = (on) => {
  if (on) {
    icacls(installDir, "/deny", `${me}:(DC)`);
    icacls(exe, "/deny", `${me}:(D)`);
  } else {
    icacls(exe, "/remove:d", me);
    icacls(installDir, "/remove:d", me);
  }
};
const run = (file, args) => new Promise((resolve) => spawn(file, args, { stdio: "ignore" }).on("exit", resolve));
async function install() {
  const code = await run(setup, ["/S"]);
  const v = ps(`(Get-Item '${exe.replace(/'/g, "''")}').VersionInfo.ProductVersion`);
  if (code !== 0 || v !== version) throw new Error(`${version} did not install (exit code ${code}, version ${v})`);
}
/** Uninstalls silently and waits for the uninstaller's copy of itself (in the temporary folder) to end. */
async function uninstall() {
  const t = Date.now();
  await run(join(installDir, "uninstall.exe"), ["/S"]);
  for (let i = 0; i < 240; i++) {
    if (Number(ps(`@(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*_?=*OpenStage Narrate*' -and $_.Name -like '*un*' -or $_.Name -in 'Un.exe','Au_.exe','Un_A.exe' }).Count`)) === 0) break;
    await wait(100);
  }
  return (Date.now() - t) / 1000;
}

try {
  if (existsSync(installDir) || entries()) throw new Error(`OpenStage Narrate is already installed (${installDir}): uninstall it first; this test does not touch an existing install`);
  const before = settingsNow();

  await install();
  let s = await uninstall();
  check("nothing in the way: everything is gone", left() === null && entries() === 0, `${s.toFixed(1)} s; left: ${left() ?? "nothing"}`);
  if (left()) throw new Error("something was left behind");

  await install();
  denyDelete(true);
  const timer = setTimeout(() => denyDelete(false), 5000);
  s = await uninstall();
  clearTimeout(timer);
  check("deleting denied for 5 s: everything is gone, once the file could be deleted", left() === null && entries() === 0, `${s.toFixed(1)} s; left: ${left() ?? "nothing"}`);
  check("deleting denied for 5 s: it waited about 5 s, not 30", s >= 4 && s < 20, `${s.toFixed(1)} s`);

  if (existsSync(installDir)) denyDelete(false);
  await install();
  denyDelete(true);
  s = await uninstall();
  check("deleting denied throughout: it gives up after about 30 s", s >= 29 && s < 60, `${s.toFixed(1)} s`);
  check("deleting denied throughout: only the program file is left, and the Settings entry is gone", left()?.join() === "openstage-narrate.exe" && entries() === 0, `left: ${left() ?? "nothing"}`);
  if (existsSync(exe)) denyDelete(false);
  await install();
  s = await uninstall();
  check("installing again over the file left, then uninstalling: everything is gone", left() === null && entries() === 0, `left: ${left() ?? "nothing"}`);
  check("the settings folder holds what it did", settingsNow() === before);
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
  try {
    if (existsSync(exe)) denyDelete(false);
  } catch {}
}
const failed = results.filter((r) => !r.ok).length;
writeFileSync(out, JSON.stringify({ when: new Date().toISOString(), version, setup: basename(setup), results }, null, 2));
console.log(`${results.length - failed} of ${results.length} passed`);
process.exit(failed ? 1 : 0);

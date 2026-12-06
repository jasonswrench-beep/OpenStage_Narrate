import { spawn, execFileSync } from "node:child_process";
import { existsSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { installByPages } from "./installer-pages.mjs";

// Checklist 8.06: an update whose program file cannot be replaced. The installer's hook (app/src-tauri/
// installer-hooks.nsh) compares the version of the program file installed with its own, copies it again every half
// second for up to 30 seconds, and otherwise says so and ends with exit code 2. Four cases, each starting with nothing
// installed and the older version installed silently, and uninstalled at the end:
//   1. the program file held by another program (open for reading, in a console of its own): the installer closes
//      that program, as it closes the running Narrate (Windows' Restart Manager), and the update goes through;
//   2. writing and deleting the program file denied to this account (icacls), so it cannot be replaced and there is
//      no program to close (as with a lock the installer cannot end, such as a virus scanner's), silent: the
//      installer gives up after about 30 s with exit code 2 and the old program stays; with the denial taken away, a
//      second run updates. (A read-only file is no test: the installer replaces it.)
//   3. denied for 5 s only, silent: the copy is tried again and the update goes through;
//   4. denied, through the installer's pages ("Do not uninstall", so only the copy meets the file): NSIS's own copy
//      fails first and asks Abort, Retry or Ignore. With Ignore, the hook tries for 30 s, says the program could not
//      be updated (answered with OK) and ends with exit code 2; with Abort, the installer stops there. Either way the
//      old program stays and Settings, Apps shows its version.
// No book is opened and the program is not started. Refuses if the program is installed. A helper that holds a file
// must have a console of its own: the installer closes a console program by closing its console, and everything
// sharing that console (this script, the shell that started it) goes with it.
//   node tools/dev/drive-locked-update.mjs OLD-SETUP NEW-SETUP OLD-VERSION NEW-VERSION REPORT.json

const [oldSetup, newSetup, oldVersion, newVersion, out] = process.argv.slice(2);
const installDir = join(process.env.LOCALAPPDATA, "OpenStage Narrate");
const exe = join(installDir, "openstage-narrate.exe");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `: ${detail}` : ""}`);
};
const ps = (command) => execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
const entries = () => {
  const json = ps(`@(Get-ChildItem 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall' | ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { $_.DisplayName -eq 'OpenStage Narrate' } | Select-Object DisplayVersion) | ConvertTo-Json -Compress`);
  if (!json) return [];
  const v = JSON.parse(json);
  return Array.isArray(v) ? v : [v];
};
const fileVersion = () => ps(`(Get-Item '${exe.replace(/'/g, "''")}').VersionInfo.ProductVersion`);

/** Runs an installer silently, without blocking this script (a timer may change the file meanwhile); returns its exit
 * code and how long it took. */
const silent = (setup) =>
  new Promise((resolve) => {
    const t = Date.now();
    const p = spawn(setup, ["/S"], { stdio: "ignore" });
    p.on("exit", (code) => resolve({ code, seconds: (Date.now() - t) / 1000 }));
  });

async function uninstall() {
  if (!existsSync(join(installDir, "uninstall.exe"))) return;
  execFileSync(join(installDir, "uninstall.exe"), ["/S"], { stdio: "ignore" });
  for (let i = 0; i < 120 && (existsSync(installDir) || entries().length); i++) await wait(250);
}

/** Holds the installed program file for `seconds` from a console of its own: open for reading, others may only read.
 * Resolves once held, with the helper's process id. */
async function hold(seconds) {
  const flag = join(process.env.TEMP, `narrate-held-${process.pid}.flag`);
  const script = join(process.env.TEMP, `narrate-hold-${process.pid}.ps1`);
  rmSync(flag, { force: true });
  writeFileSync(script, `$ErrorActionPreference = 'Stop'
$f = [IO.File]::Open('${exe.replace(/'/g, "''")}', 'Open', 'Read', 'Read')
Set-Content -Path '${flag}' -Value held
Start-Sleep -Seconds ${seconds}
$f.Close()
`);
  // Started by Start-Process with a hidden window: a console of its own (node's detached start does not run it).
  const pid = Number(ps(`(Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', '"${script}"' -WindowStyle Hidden -PassThru).Id`));
  for (let i = 0; i < 100 && !existsSync(flag); i++) await wait(100);
  if (!existsSync(flag)) throw new Error("the helper could not hold the program file");
  rmSync(flag, { force: true });
  return pid;
}
const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};
/** Denies this account writing or deleting the program file (on), or takes the denial away (off). */
const denyWrite = (on) => execFileSync("icacls", on ? [exe, "/deny", `${process.env.USERNAME}:(W,D)`] : [exe, "/remove:d", process.env.USERNAME], { stdio: "ignore" });

async function fresh() {
  const r = await silent(oldSetup);
  if (r.code !== 0 || fileVersion() !== oldVersion) throw new Error(`${oldVersion} did not install (exit code ${r.code}, version ${fileVersion()})`);
}

try {
  if (existsSync(installDir) || entries().length) throw new Error(`OpenStage Narrate is already installed (${installDir}): uninstall it first; this test does not touch an existing install`);

  // 1. Held by another program: the installer closes it.
  await fresh();
  const holder = await hold(45);
  let r = await silent(newSetup);
  check(`held by another program, silent: ${newVersion} installs`, r.code === 0 && fileVersion() === newVersion, `exit code ${r.code} after ${r.seconds.toFixed(1)} s, version ${fileVersion()}`);
  check("held by another program, silent: the installer closed that program", !alive(holder), alive(holder) ? "still running" : "closed");
  if (alive(holder)) process.kill(holder);
  await uninstall();

  // 2. Writing denied throughout, silently.
  await fresh();
  denyWrite(true);
  r = await silent(newSetup);
  denyWrite(false);
  const v2 = fileVersion();
  check(`writing denied, silent: ${newVersion} gives up with exit code 2`, r.code === 2, `exit code ${r.code} after ${r.seconds.toFixed(1)} s`);
  check("writing denied, silent: it tried for about 30 s first", r.seconds >= 29 && r.seconds < 60, `${r.seconds.toFixed(1)} s`);
  check(`writing denied, silent: the program file is still ${oldVersion}`, v2 === oldVersion, v2);
  check(`writing denied, silent: Settings, Apps still has one entry, showing ${oldVersion} (the update did not happen)`, entries().length === 1 && entries()[0].DisplayVersion === oldVersion, `the version it shows: ${entries().map((e) => e.DisplayVersion).join(", ")}`);
  r = await silent(newSetup);
  check(`with the denial taken away, run again: ${newVersion} installs`, r.code === 0 && fileVersion() === newVersion && entries()[0]?.DisplayVersion === newVersion, `exit code ${r.code}, version ${fileVersion()}, Settings ${entries().map((e) => e.DisplayVersion).join(", ")}`);
  await uninstall();

  // 3. Writing denied for 5 s only, silently: the hook copies the file again.
  await fresh();
  denyWrite(true);
  const timer = setTimeout(() => denyWrite(false), 5000);
  r = await silent(newSetup);
  clearTimeout(timer);
  check(`writing denied for 5 s, silent: ${newVersion} installs, the copy tried again until the file could be written`, r.code === 0 && fileVersion() === newVersion, `exit code ${r.code} after ${r.seconds.toFixed(1)} s, version ${fileVersion()}`);
  check("writing denied for 5 s, silent: it waited about 5 s, not 30", r.seconds >= 4.5 && r.seconds < 20, `${r.seconds.toFixed(1)} s`);
  check(`writing denied for 5 s, silent: Settings, Apps shows ${newVersion}`, entries().length === 1 && entries()[0].DisplayVersion === newVersion, entries().map((e) => e.DisplayVersion).join(", "));
  await uninstall();

  // 4. Writing denied throughout, through the pages. NSIS's own copy fails first, with its standard question
  // ("Error opening file for writing", Abort, Retry or Ignore): answered once with Ignore, once with Abort.
  for (const answer of ["Ignore", "Abort"]) {
    await fresh();
    denyWrite(true);
    const p = await installByPages(newSetup, { keepOld: true, limit: 150000, answer: { "Error opening file for writing": answer, "could not be updated": "OK", "Installation Aborted": "Cancel" } });
    denyWrite(false);
    const v4 = fileVersion();
    const asked = p.pages.some((x) => x.texts.some((w) => w.includes("Error opening file for writing")));
    const box = p.pages.find((x) => x.texts.some((w) => w.includes("could not be updated")));
    const said = box?.texts.find((w) => w.includes("could not be updated"));
    check(`writing denied, through the pages, ${answer}: the copy's error is shown and answered with ${answer}`, asked, p.pages.map((x) => `${x.texts.find((w) => !w.startsWith("Copyright")) ?? x.window} → ${x.pressed ?? "nothing"}`).join("; ").slice(0, 900));
    if (answer === "Ignore") check("writing denied, through the pages, Ignore: then the installer says the program could not be updated", !!box, said ?? "no such message");
    check(`writing denied, through the pages, ${answer}: it ends with an error, not success`, p.code !== 0 && p.code !== null, `exit code ${p.code} after ${p.seconds.toFixed(1)} s`);
    check(`writing denied, through the pages, ${answer}: the program file is still ${oldVersion}, and Settings, Apps says ${oldVersion}`, v4 === oldVersion && entries().length === 1 && entries()[0].DisplayVersion === oldVersion, `file ${v4}, Settings ${entries().map((e) => e.DisplayVersion).join(", ")}`);
    results.push({ name: `the pages, writing denied, ${answer}`, pages: p.pages });
    await uninstall();
  }
  check("at the end, nothing is left installed", !existsSync(installDir) && entries().length === 0, existsSync(installDir) ? readdirSync(installDir).join(", ") : "");
} catch (e) {
  check("the script ran to the end", false, String(e?.stack ?? e));
  try {
    if (existsSync(exe)) denyWrite(false);
  } catch {}
}

const failed = results.filter((r) => r.ok === false).length;
const checks = results.filter((r) => "ok" in r).length;
writeFileSync(out, JSON.stringify({ when: new Date().toISOString(), oldVersion, newVersion, oldSetup: basename(oldSetup), newSetup: basename(newSetup), results }, null, 2));
console.log(`${checks - failed} of ${checks} passed`);
process.exit(failed ? 1 : 0);

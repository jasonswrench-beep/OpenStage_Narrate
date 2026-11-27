// What the window asks of the Rust engine, and how the answer is put into words. Kept apart from the page so it can
// be tested without a window (engine.test.ts).

/** The engine's answer to `engine_check` (src-tauri/src/lib.rs). */
export interface EngineCheck {
  engineVersion: string;
  libraries: { name: string; version: string; licence: string }[];
  /** The engine made a known tone in memory, wrote it as WAV, read it back and measured it. */
  selfTest: { expectedRmsDb: number; measuredRmsDb: number; expectedPeakDb: number; measuredPeakDb: number; passed: boolean };
}

/** Rounds a level for display. Decisions never use the rounded value. */
export function db(value: number): string {
  return `${value.toFixed(2).replace("-", "−")} dB`;
}

/** One sentence on the self-test, for the page and the status line. */
export function selfTestWords(check: EngineCheck): string {
  const t = check.selfTest;
  const what = `a test tone measured ${db(t.measuredRmsDb)} RMS (expected ${db(t.expectedRmsDb)}) and peaked at ${db(t.measuredPeakDb)} (expected ${db(t.expectedPeakDb)})`;
  return t.passed ? `The audio engine works: ${what}.` : `The audio engine gave a wrong answer: ${what}.`;
}

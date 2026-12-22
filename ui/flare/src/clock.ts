// The clock's owner (BASE-7). Every reading of the time and every timer of
// the app go through this module. A component that shows a time takes `now`
// as a prop whose default is this module's `now`, so a test passes a fixed
// time instead.

/** The wall-clock time now, in milliseconds since the Unix epoch. */
export function now(): number {
  return Date.now();
}

/** Runs `run` once, `ms` milliseconds from now. */
export function after(ms: number, run: () => void): void {
  // biome-ignore lint/style/noRestrictedGlobals: BASE-7: this module owns the timers.
  setTimeout(run, ms);
}

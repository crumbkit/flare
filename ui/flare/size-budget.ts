import { globSync } from "node:fs";

// The script size budgets of the reading page (APP-3), which `pnpm run size`
// checks after `pnpm run build`. size-limit measures a pattern that matches
// no file as nothing, so a renamed entry would pass its budget unseen. Each
// budget therefore names its files through built, which refuses a pattern
// that matches no file under cwd.
export function built(patterns: string[], cwd: string = import.meta.dirname): string[] {
  for (const pattern of patterns) {
    if (globSync(pattern, { cwd }).length === 0) {
      throw new Error(`${pattern} matches no built file; run pnpm run build first`);
    }
  }
  return patterns;
}

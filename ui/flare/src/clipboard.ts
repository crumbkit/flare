// The clipboard's owner (BASE-7). Every Copy button of the app, and the
// composer's copy of a draft the server did not take, write through
// writeClipboard, and no other file of ui/ reads `navigator`.

/** Writes `text` to the clipboard, and settles once the browser has it. */
export function writeClipboard(text: string): Promise<void> {
  // biome-ignore lint/style/noRestrictedGlobals: BASE-7: this module owns the clipboard.
  return navigator.clipboard.writeText(text);
}

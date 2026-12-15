import { defineConfig } from "vite";

// The pages' scripts: the reading entry, which colours code, the comments
// entry, which draws the comments section, the Inbox entry, which draws the
// Inbox page, the seen entry, which stores a reading page's seen marker, the
// sharing entry, which draws the Share button and its dialog, and the menus
// entry, which closes the header's menus with Escape and when focus leaves
// them.
// flare-server's build script embeds every file in dist/assets and serves it
// at /flare/assets/<file> with an immutable cache, so each name carries a
// content hash. The manifest names the six entry files, which the pages
// load as module scripts.
export default defineConfig({
  base: "/flare/",
  build: {
    outDir: "dist",
    emptyOutDir: true,
    assetsDir: "assets",
    manifest: true,
    // A source map would double the embedded files.
    sourcemap: false,
    // The polyfill would add an inline script, which the page's policy
    // refuses. Every browser flare supports preloads modules itself.
    modulePreload: { polyfill: false },
    rolldownOptions: {
      input: {
        reading: "src/main.ts",
        comments: "src/comments.tsx",
        inbox: "src/inbox.tsx",
        seen: "src/seen.ts",
        sharing: "src/sharing.tsx",
        menus: "src/menus.ts",
      },
      // TanStack Query marks its modules "use client" for server
      // components. The page has no server components, so the directive
      // means nothing in this bundle and its warning is left out.
      onwarn(warning, warn) {
        if (warning.code !== "MODULE_LEVEL_DIRECTIVE") warn(warning);
      },
    },
  },
});

import { built } from "./size-budget.ts";

// Each limit is 10% above the size measured after Brotli on 25 December
// 2026, which the comment beside it gives. A change that passes a limit
// either makes the scripts smaller or raises the limit with a reason.
export default [
  {
    name: "first load: the reading and comments entry scripts",
    path: built(["dist/assets/reading-*.js", "dist/assets/comments-*.js"]),
    brotli: true,
    limit: "24397 B", // measured 22,179 bytes
  },
  {
    name: "every built file",
    path: built(["dist/**/*"]),
    brotli: true,
    limit: "295131 B", // measured 268,301 bytes
  },
];

import { wireTypes } from "@crumbkit/ui/kubb";
import { defineConfig } from "kubb";

// `pnpm run schemas` writes one zod schema for each type of flare's API
// under src/api/generated/, from the JSON Schema that crates/flare-contract
// publishes. `pnpm run schemas --check` writes nothing and fails when a
// generated file is edited, missing or left over (BASE-21).
export default defineConfig([
  wireTypes({
    schema: "../../schema/flare-api.schema.json",
    root: "FlareApi",
    // Kubb deletes every other file in this folder.
    output: "src/api/generated",
    // The package module that sets zod up to run jitless before any schema
    // is built, which the reading page's policy needs.
    importPath: "@crumbkit/web/zod",
    // The page drops a field that it does not know, so an open tab outlives
    // an upgrade of the server that adds one.
    looseObjects: true,
  }),
]);

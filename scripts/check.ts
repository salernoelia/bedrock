// `bun check`: everything that must pass before a commit. Stops at the first failure.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

const hash = (p: string) => createHash("sha256").update(readFileSync(p)).digest("hex");

function step(name: string, cmd: string[], env: Record<string, string> = {}): void {
  console.log(`\n▸ ${name}`);
  const r = Bun.spawnSync(cmd, { stdout: "inherit", stderr: "inherit", env: { ...process.env, ...env } });
  if (r.exitCode !== 0) {
    console.error(`✗ ${name}`);
    process.exit(r.exitCode ?? 1);
  }
}

step("format (Rust)", ["cargo", "fmt", "--all", "--check"]);
step("format (UI)", ["bunx", "prettier", "--check", "{src,e2e,scripts}/**/*.{ts,svelte,css,tsx}", "*.config.ts"]);
step("lint (Rust)", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]);
step("lint (tokens)", ["bun", "scripts/tokens-lint.ts"]);
step("types (UI)", ["bunx", "svelte-check", "--threshold", "error", "--fail-on-warnings"]);
step("tests (Rust)", ["cargo", "test", "--workspace"]);
step("tests (UI)", ["bunx", "vitest", "run"]);
step("tests (UI, in browsers)", ["bunx", "playwright", "test"]);

const before = hash("src/lib/bindings.ts");
step("bindings", ["cargo", "test", "-p", "bedrock", "export_bindings"]);
if (hash("src/lib/bindings.ts") !== before) {
  console.error("✗ src/lib/bindings.ts was stale and has been regenerated; review and commit it");
  process.exit(1);
}

step("UI gate", ["bunx", "impeccable", "detect", "src/"], { IMPECCABLE_TELEMETRY: "0", DO_NOT_TRACK: "1" });
console.log("\n✓ all checks passed");

// Rejects literal colors, font sizes and radii outside src/lib/tokens.css: tokens are the one source.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { posix } from "node:path";

const RULES: Array<[RegExp, string]> = [
  [/#[0-9a-fA-F]{3,8}\b(?![\w-])/, "literal color"],
  [/\b(rgb|rgba|hsl|hsla)\(\s*\d/, "literal color"],
  [/font-size:\s*\d+(\.\d+)?(px|rem)/, "literal font size"],
  [/border-radius:\s*[1-9]\d*px/, "literal radius"],
];

function* files(dir: string): Generator<string> {
  for (const name of readdirSync(dir)) {
    const p = posix.join(dir, name);
    if (statSync(p).isDirectory()) yield* files(p);
    else if (
      /\.(svelte|css|ts|tsx)$/.test(name) &&
      !name.endsWith(".test.ts") &&
      p !== "src/lib/tokens.css" &&
      p !== "src/lib/bindings.ts" &&
      !p.startsWith("src/dev/")
    )
      yield p;
  }
}

let failures = 0;
for (const file of files("src")) {
  const lines = readFileSync(file, "utf8").split("\n");
  lines.forEach((line, i) => {
    // Inside CSS only: style blocks, .css files and CodeMirror theme objects.
    if (/^\s*(\/\/|\*|\/\*)/.test(line)) return;
    for (const [re, what] of RULES) {
      if (re.test(line)) {
        console.error(`${file}:${i + 1}: ${what}: ${line.trim()}`);
        failures++;
      }
    }
  });
}
if (failures) process.exit(1);

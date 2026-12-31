// Stops if CODE_INDEX.md names something that is gone, or leaves out a source file.
import { execSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";

const index = readFileSync("CODE_INDEX.md", "utf8");
const files = execSync("git ls-files -co --exclude-standard", { encoding: "utf8" })
  .split("\n")
  .filter((f) => /\.(rs|ts|svelte|mjs|ps1|nsh)$/.test(f) && existsSync(f));
const code = files.map((f) => readFileSync(f, "utf8")).join("\n");
const words = new Set(code.match(/\w+/g));

const gone = [...index.matchAll(/`(?:\w+::)?(\w+)`/g)].map((m) => m[1]).filter((name) => !words.has(name));
const missing = files.filter((f) => !/(\.spec|\.test|\.config)\.ts$/.test(f) && !index.includes(f.split("/").pop()));

for (const name of gone) console.error(`CODE_INDEX.md names ${name}, which is not in the code.`);
for (const file of missing) console.error(`CODE_INDEX.md does not name ${file}.`);
process.exit(gone.length || missing.length ? 1 : 0);

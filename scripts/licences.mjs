// Writes THIRD-PARTY-LICENSES.txt: the notices for all open source code inside the app.
// Run it after a dependency change. scripts/release.ps1 does so too.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = join(import.meta.dirname, "..");
const run = (command, ...args) => execFileSync(command, args, { cwd: join(root, "src-tauri"), encoding: "utf8", maxBuffer: 1e8 });
const read = (file) => readFileSync(file, "utf8").replaceAll("\r\n", "\n").trim();
const extra = (name) => join(root, "scripts/licences", name);
const isLicence = (file) => /^(licen[sc]e|copying|copyright|notice|unlicense)/i.test(file);
const licenceFiles = (dir) => readdirSync(dir, { withFileTypes: true }).filter((f) => f.isFile() && isLicence(f.name)).map((f) => join(dir, f.name));

const target = "x86_64-pc-windows-msvc";
const { packages } = JSON.parse(run("cargo", "metadata", "--format-version", "1", "--filter-platform", target));
const linked = new Set(run("cargo", "tree", "-e", "normal,no-proc-macro", "--target", target, "--prefix", "none", "--format", "{p}").match(/^\S+ v\S+/gm));

/** @type {{ name: string, licence: string, source: string, files: string[] }[]} */
const parts = packages
  .filter((p) => p.source && linked.has(`${p.name} v${p.version}`))
  .map((p) => {
    const dir = dirname(p.manifest_path);
    // Some packages leave the text out; theirs is kept in scripts/licences.
    const files = [...licenceFiles(dir), ...[extra(`${p.name}.txt`)].filter(existsSync)];
    if (p.name === "hidapi") files.push(join(dir, "etc/hidapi/LICENSE-orig.txt"));
    return { name: `${p.name} ${p.version}`, licence: p.license, source: `https://crates.io/crates/${p.name}/${p.version}`, files };
  });

for (const name of ["svelte", "@tauri-apps/api"]) {
  const dir = join(root, "node_modules", name);
  const { version, license } = JSON.parse(read(join(dir, "package.json")));
  parts.push({ name: `${name} ${version}`, licence: license, source: `https://www.npmjs.com/package/${name}/v/${version}`, files: licenceFiles(dir) });
}

// Parts that no package list names.
const rust = run("rustc", "--version").split(" ")[1];
const rustTexts = join(run("rustc", "--print", "sysroot").trim(), "share/doc/rust/licenses");
parts.push(
  {
    name: `Rust standard library ${rust}`,
    licence: "MIT OR Apache-2.0, with parts under the other texts below",
    source: `https://github.com/rust-lang/rust/tree/${rust}/library`,
    files: ["MIT", "Apache-2.0", "LLVM-exception", "Unicode-3.0"].map((name) => join(rustTexts, `${name}.txt`)),
  },
  {
    name: "Microsoft WebView2 loader",
    licence: "BSD-3-Clause",
    source: "https://www.nuget.org/packages/Microsoft.Web.WebView2",
    files: [extra("webview2-loader.txt")],
  },
  {
    name: "nsis_tauri_utils (in the installer only)",
    licence: "MIT OR Apache-2.0",
    source: "https://github.com/tauri-apps/nsis-tauri-utils",
    files: [extra("nsis_tauri_utils.txt")],
  },
);

const missing = parts.filter((p) => !p.files.length);
if (missing.length) throw new Error(`No licence text for:\n${missing.map((p) => `${p.name} (${p.licence}) ${p.source}`).join("\n")}`);

/** Each text once, with the parts that use it. */
const texts = Map.groupBy(
  parts.flatMap((p) => p.files.map((file) => ({ name: p.name, text: read(file) }))),
  (t) => t.text,
);
const line = "=".repeat(80);
writeFileSync(
  join(root, "THIRD-PARTY-LICENSES.txt"),
  [
    "QK100 Configurator contains the open source code listed here. Thank you to everyone who wrote it.",
    "The source code of each part is at its link.",
    parts.map((p) => `${p.name}\n  ${p.licence}\n  ${p.source}`).join("\n"),
    ...[...texts].map(([text, uses]) => `${line}\n${uses.map((u) => u.name).join(", ")}\n${line}\n\n${text}`),
  ].join("\n\n") + "\n",
);
console.log(`${parts.length} parts, ${texts.size} licence texts`);

// Builds the setup file for Windows: node scripts/make-installer.mjs
// Needs the tools and companion.apk in bin/, see docs/BUILDING.md.
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const tauri = path.join(root, "src-tauri");
const fail = (text) => {
  console.error(text);
  process.exit(1);
};
for (const f of ["adb.exe", "scrcpy.exe", "scrcpy-server", "companion.apk"])
  if (!fs.existsSync(path.join(root, "bin", f))) fail(`bin/${f} is missing, see docs/BUILDING.md.`);

// ---------- licences of everything built into the program ----------
const texts = new Map(); // licence text -> parts under it
const add = (name, licence, dir) => {
  const files = fs.readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|unlicense)/i.test(f) && fs.statSync(path.join(dir, f)).isFile());
  const text = files.length ? files.map((f) => fs.readFileSync(path.join(dir, f), "utf8").replaceAll("\r\n", "\n").trim()).join("\n\n") : `Licence: ${licence ?? "see its own page"}`;
  texts.set(text, [...(texts.get(text) ?? []), `${name} (${licence ?? "see text"})`]);
};
const target = "x86_64-pc-windows-msvc";
const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--filter-platform", target], { cwd: tauri, maxBuffer: 1 << 28 }));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const seen = new Set();
const visit = (id) => {
  if (seen.has(id)) return;
  seen.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) visit(d.pkg);
};
visit(meta.resolve.root);
for (const p of meta.packages.filter((p) => seen.has(p.id) && p.source).sort((a, b) => a.name.localeCompare(b.name))) add(`${p.name} ${p.version}`, p.license, path.dirname(p.manifest_path));
const lock = JSON.parse(fs.readFileSync(path.join(root, "package-lock.json"), "utf8"));
for (const [dir, p] of Object.entries(lock.packages)) if (dir && !p.dev && !p.devOptional && !p.optional && fs.existsSync(path.join(root, dir))) add(`${dir.replace(/^.*node_modules\//, "")} ${p.version}`, p.license, path.join(root, dir));
const line = "=".repeat(80);
fs.writeFileSync(
  path.join(root, "bin", "THIRD-PARTY.txt"),
  `Libraries built into MiroGlide, with their licences.\n\n${[...texts].map(([text, names]) => `${line}\n${names.join("\n")}\n${line}\n\n${text}\n`).join("\n")}`,
);
console.log(`Licences of ${[...texts.values()].flat().length} libraries written.`);

// ---------- build ----------
// The compiler writes the paths of source files into the program; they must not name the person who builds it.
const home = os.homedir();
const flags = [`--remap-path-prefix=${home}=home`, `--remap-path-prefix=${root}=miroglide`, `--remap-path-prefix=${path.join(process.env.CARGO_HOME ?? path.join(home, ".cargo"), "registry", "src")}=crates`];
const built = spawnSync("npx", ["tauri", "build", "--bundles", "nsis", "--config", path.join("src-tauri", "tauri.installer.conf.json")], {
  cwd: root,
  stdio: "inherit",
  shell: true,
  env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") },
});
if (built.status !== 0) fail("The build failed.");

// ---------- check ----------
const out = path.join(process.env.CARGO_TARGET_DIR ?? path.join(tauri, "target"), "release");
const user = os.userInfo().username;
for (const f of [path.join(out, "miroglide.exe"), path.join(root, "bin", "companion.apk"), path.join(root, "bin", "THIRD-PARTY.txt")]) {
  const found = fs.readFileSync(f).toString("latin1").match(new RegExp(`[\\\\/]Users[\\\\/]+${user}`, "gi"));
  if (found) fail(`${f} contains the path of your user folder (${found.length} times).`);
}
const { version } = JSON.parse(fs.readFileSync(path.join(tauri, "tauri.conf.json"), "utf8"));
const setup = path.join(out, "bundle", "nsis", `MiroGlide_${version}_x64-setup.exe`);
console.log(`\n${setup}\nSHA-256 ${createHash("sha256").update(fs.readFileSync(setup)).digest("hex")}`);

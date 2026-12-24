// Cargo resolves workspace, nested and target-specific declarations in metadata.
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

export const checkCrates = ({ workspace_root, packages }) => {
  const problems = [];
  const renderer = join(workspace_root, "crates", "merlion-render");
  for (const name of ["merlion-render", "merlion-cli", "merlion-wasm"]) {
    const manifest = `crates/${name}/Cargo.toml`;
    const pkg = packages.find((p) => p.name === name && p.manifest_path === join(workspace_root, manifest));
    if (!pkg) {
      problems.push(`${manifest}: missing workspace crate`);
      continue;
    }
    for (const dep of pkg.dependencies) {
      if (dep.kind === "dev" || dep.kind === "build") continue;
      if (name !== "merlion-render" && dep.name === "merlion-render" && dep.path === renderer && dep.source === null) continue;
      problems.push(`${manifest}: unexpected runtime dependency ${dep.name}`);
    }
  }
  return problems;
};

// A published package ships what "files" names and nothing else (specs/supply-chain.md), so
// every package needs the list, with at least one entry that is not a `!` exclusion.
export const checkPackage = (file, { dependencies, files }) => {
  const problems = [];
  if (!dependencies || typeof dependencies !== "object" || Array.isArray(dependencies) || Object.keys(dependencies).length) {
    problems.push(`${file}: "dependencies" must be {}`);
  }
  const listed = Array.isArray(files) && files.every((f) => typeof f === "string" && f !== "");
  if (!listed || !files.some((f) => !f.startsWith("!"))) {
    problems.push(`${file}: "files" must be a non-empty allow-list`);
  }
  return problems;
};

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const metadata = execFileSync("cargo", ["metadata", "--locked", "--no-deps", "--format-version", "1"], { cwd: root, encoding: "utf8" });
  const problems = checkCrates(JSON.parse(metadata));
  for (const entry of readdirSync(join(root, "packages"), { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const file = `packages/${entry.name}/package.json`;
    problems.push(...checkPackage(file, JSON.parse(readFileSync(join(root, file), "utf8"))));
  }
  for (const problem of problems) console.error(problem);
  if (problems.length) process.exitCode = 1;
}

// Checks that the Tauri npm packages and the Rust crates they talk to are on the same
// major.minor version. `tauri build` refuses to run otherwise, but nothing else notices, and
// Dependabot updates the two sides in separate pull requests.
// Usage (in app/): node scripts/tauri-versions-check.mjs

import fs from "node:fs";
import path from "node:path";

const read = (file) => fs.readFileSync(path.resolve(file), "utf8").replaceAll("\r\n", "\n");

const crates = new Map(
  [...read("../Cargo.lock").matchAll(/^name = "(tauri(?:-plugin-[^"]+)?)"\nversion = "([^"]+)"/gm)].map(
    (m) => [m[1], m[2]],
  ),
);
// Resolved packages, e.g. "  '@tauri-apps/api@2.13.0':"; a package may be there in several versions
const packages = new Map(
  [...read("pnpm-lock.yaml").matchAll(/^ {2}'@tauri-apps\/(api|plugin-[^@']+)@([^('"]+)/gm)].map(
    (m) => [`${m[1]}@${m[2]}`, { name: m[1], version: m[2] }],
  ),
);

const minor = (version) => version.split(".").slice(0, 2).join(".");
const errors = [];
let compared = 0;
for (const { name, version } of packages.values()) {
  const crate = name === "api" ? "tauri" : `tauri-${name}`;
  const crateVersion = crates.get(crate);
  if (!crateVersion) continue;
  compared++;
  if (minor(crateVersion) !== minor(version)) {
    errors.push(`${crate} ${crateVersion} (Cargo.lock) : @tauri-apps/${name} ${version} (pnpm-lock.yaml)`);
  }
}
// Finding nothing means that the format of a lock file has changed
if (compared === 0) errors.push("No Tauri packages found in Cargo.lock and app/pnpm-lock.yaml");

if (errors.length > 0) {
  console.error("Tauri crates and npm packages must have the same major.minor version:");
  for (const e of errors) console.error(`  ${e}`);
  console.error('Update the side that is behind: "pnpm update <package>" in app/ or "cargo update -p <crate>".');
  process.exit(1);
}
console.log(`Tauri versions OK (${compared} packages match their crates)`);

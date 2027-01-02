// Installs a packed npm package into an empty project and runs sessions with it.
//
//   node scripts/smoke_npm.mjs operantkit-experiment-KIND.tgz    KIND is web or nodejs
import assert from "node:assert/strict";
import { execSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const archive = resolve(process.argv[2]);
const web = archive.endsWith("-web.tgz");
const fixtures = new URL("../tests/fixtures/okl/", import.meta.url);

const CASES = [
  ["fr3", "FR3", { exitReinforcers: 5, rateHz: 5, seed: 1 }],
  ["vi30", 'VI 30-s @algorithm("fleshler-hoffman", seed=7)', { exitTime: 600, rateHz: 1, seed: 2 }],
  [
    "conc",
    'Conc(VI 30-s, VI 60-s, COD=2-s) @algorithm("fleshler-hoffman", seed=3)',
    { exitTime: 600, rateHz: 0.5, seed: 4 },
  ],
];

const dir = mkdtempSync(join(tmpdir(), "operantkit-experiment-"));
try {
  writeFileSync(join(dir, "package.json"), '{"private": true, "type": "module"}');
  execSync(`npm install --no-audit --no-fund --offline "${archive}"`, { cwd: dir, stdio: "pipe" });
  const root = join(dir, "node_modules", "operantkit-experiment");
  for (const name of ["LICENSE", "README.md", "THIRD-PARTY-LICENSES.txt", "RUST-STANDARD-LIBRARY-COPYRIGHT.html"])
    assert.ok(existsSync(join(root, name)), `${name} is missing`);
  const notices = readFileSync(join(root, "THIRD-PARTY-LICENSES.txt"), "utf8");
  for (const crate of ["contingency", "contingency-dsl", "experiment-io", "js-sys", "serde_json", "session-recorder", "wasm-bindgen"])
    assert.match(notices, new RegExp(`^${crate} \\d\\S*: \\S`, "m"), `${crate} is not in THIRD-PARTY-LICENSES.txt`);

  // Resolved as a program in that project would resolve it.
  const entry = join(dir, "entry.mjs");
  writeFileSync(entry, 'export * from "operantkit-experiment";\nexport { default } from "operantkit-experiment";\n');
  const loaded = await import(pathToFileURL(entry));
  const pkg = loaded.runVirtual ? loaded : loaded.default;
  if (web) await pkg.default({ module_or_path: readFileSync(join(root, "operantkit_experiment_bg.wasm")) });

  for (const [name, schedule, options] of CASES) {
    assert.equal(pkg.runVirtual(schedule, options), readFileSync(new URL(`${name}.txt`, fixtures), "utf8"), name);
    console.log("ok", name);
  }
  const session = new pkg.Session("FR 2", { exitReinforcers: 1 });
  session.start(0);
  session.respond(0.5);
  session.respond(1);
  assert.equal(session.state, "REINFORCING");
  console.log("ok Session");
} finally {
  rmSync(dir, { recursive: true, force: true });
}

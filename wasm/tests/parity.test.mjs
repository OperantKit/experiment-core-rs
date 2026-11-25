// The npm package against the logs that `operant run` wrote and against the
// `operant-rs` command. `scripts/test_wasm.sh` builds both and sets PKG and
// OPERANT_RS.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

const pkg = createRequire(import.meta.url)(process.env.PKG);
const fixtures = new URL("../../tests/fixtures/okl/", import.meta.url);

// name, schedule, options
const CASES = [
  ["fr3", "FR3", { exitReinforcers: 5, rateHz: 5, seed: 1 }],
  ["vi30", 'VI 30-s @algorithm("fleshler-hoffman", seed=7)', { exitTime: 600, rateHz: 1, seed: 2 }],
  [
    "conc",
    'Conc(VI 30-s, VI 60-s, COD=2-s) @algorithm("fleshler-hoffman", seed=3)',
    { exitTime: 600, rateHz: 0.5, seed: 4 },
  ],
  ["fttick", "FT 0.3-s", { exitReinforcers: 4, rateHz: 1, seed: 11 }],
  ["fi10", "FI 10-s", { exitReinforcers: 10, rateHz: 2, seed: 5 }],
  ["vr5", 'VR 5 @algorithm("fleshler-hoffman", seed=9)', { exitReinforcers: 20, rateHz: 3, seed: 10 }],
  ["ext", "EXT", { exitTime: 60, rateHz: 1, seed: 6 }],
  ["ft", "FT 5-s", { exitReinforcers: 3, rateHz: 0.2, seed: 8 }],
  [
    "cut",
    'VI 10-s @algorithm("fleshler-hoffman", seed=4)',
    { exitReinforcers: 50, name: 'cut "short"', reinforcerDuration: 2, maxDuration: 40 },
  ],
  [
    "lines",
    '@algorithm("fleshler-hoffman", seed=5)\nLH = 2-s\nConc(VI 10-s, FR 5, COD=1-s)',
    { exitTime: 60, rateHz: 2, seed: 3 },
  ],
];

const FLAGS = {
  exitReinforcers: "--exit-reinforcers",
  exitTime: "--exit-time",
  rateHz: "--virtual-rate-hz",
  seed: "--seed",
  name: "--name",
  reinforcerDuration: "--reinforcer-duration",
  maxDuration: "--max-duration",
  maxSteps: "--max-steps",
};

function operantRs(schedule, options) {
  const dir = mkdtempSync(join(tmpdir(), "operant-rs-"));
  try {
    const log = join(dir, "log.txt");
    const args = ["run", "--schedule", schedule, "--output", log];
    for (const [key, value] of Object.entries(options)) args.push(FLAGS[key], String(value));
    execFileSync(process.env.OPERANT_RS, args, { env: {}, stdio: "pipe" });
    return readFileSync(log, "utf8");
  } finally {
    rmSync(dir, { recursive: true });
  }
}

for (const [name, schedule, options] of CASES) {
  test(`runVirtual: ${name}`, () => {
    const log = pkg.runVirtual(schedule, options);
    assert.equal(log, operantRs(schedule, options));
    assert.equal(log, readFileSync(new URL(`${name}.txt`, fixtures), "utf8"));
  });
}

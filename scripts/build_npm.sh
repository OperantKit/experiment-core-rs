#!/usr/bin/env bash
# Builds the npm package `operantkit-experiment` with wasm-pack.
#
# usage: build_npm.sh TARGET [OUT]   TARGET is web, bundler or nodejs.
#
# Needs wasm-pack, Node and the Rust target wasm32-unknown-unknown.
set -euo pipefail
cd "$(dirname "$0")/.."

target="${1:?TARGET is missing}"
out="${2:-$PWD/pkg}"
wasm-pack build --release --target "$target" --out-dir "$out" \
    --out-name operantkit_experiment -- --features wasm --locked
# wasm-pack names the package after the crate.
node -e '
    const fs = require("fs");
    const path = process.argv[1] + "/package.json";
    const json = JSON.parse(fs.readFileSync(path));
    json.name = "operantkit-experiment";
    fs.writeFileSync(path, JSON.stringify(json, null, 2) + "\n");
' "$out"

#!/usr/bin/env bash
# Builds the npm package for Node, then runs the tests in wasm/tests.
#
# Needs what build_npm.sh needs.
set -euo pipefail
cd "$(dirname "$0")/.."

out="${OUT:-$PWD/pkg-node}"
scripts/build_npm.sh nodejs "$out"
PKG="$out/operantkit_experiment.js" node --test wasm/tests/*.test.mjs

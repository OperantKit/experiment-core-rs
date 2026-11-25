#!/usr/bin/env bash
# Checks that DIR holds exactly the files of a release, none empty, and writes
# SHA256SUMS into it.
#
# usage: release_sums.sh DIR
set -euo pipefail
cd "${1:?DIR is missing}"

want="operant-rs-aarch64-apple-darwin.tar.gz
operant-rs-x86_64-apple-darwin.tar.gz
operant-rs-x86_64-pc-windows-msvc.zip
operant-rs-x86_64-unknown-linux-gnu.tar.gz
operantkit-experiment-nodejs.tgz
operantkit-experiment-web.tgz"

if [ "$(LC_ALL=C ls)" != "$want" ]; then
    diff <(echo "$want") <(LC_ALL=C ls) >&2 || true
    exit 1
fi
for file in $want; do
    test -s "$file" || { echo "$file is empty" >&2; exit 1; }
done
if command -v sha256sum >/dev/null; then sum=(sha256sum); else sum=(shasum -a 256); fi
# shellcheck disable=SC2086 # one file per word
"${sum[@]}" $want | tee SHA256SUMS

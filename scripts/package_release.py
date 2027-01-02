#!/usr/bin/env python3
"""Packs what a GitHub Release holds, with the licenses of what is inside.

    package_release.py npm KIND PKG OUT        OUT/operantkit-experiment-KIND.tgz

PKG is what
`build_npm.sh KIND` wrote; its package.json gets the extra files, so it is
changed. Needs cargo and npm. The licenses of the crates that are
linked in go into THIRD-PARTY-LICENSES.txt, those of the Rust standard library
into RUST-STANDARD-LIBRARY-COPYRIGHT.html.
"""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCS = ["LICENSE", "README.md", "README.ja.md"]
NOTICE = ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")


def output(*command: str) -> str:
    return subprocess.run(
        command, cwd=ROOT, check=True, stdout=subprocess.PIPE, encoding="utf-8"
    ).stdout


def license_files(package: dict) -> list[Path]:
    """The license files beside the manifest of a crate. A crate that is one of several
    in a git repository can have them at the root of the repository."""
    directory = Path(package["manifest_path"]).parent
    from_git = (package["source"] or "").startswith("git+")
    while True:
        files = [
            f
            for f in sorted(directory.iterdir())
            if f.is_file() and f.name.upper().startswith(NOTICE)
        ]
        if files or not from_git or (directory / ".git").exists():
            return files
        directory = directory.parent


def third_party(feature: str, target: str) -> str:
    """The license texts of the crates in a build, root crate excluded."""
    meta = json.loads(
        output(
            "cargo", "metadata", "--format-version", "1", "--locked",
            "--features", feature, "--filter-platform", target,
        )
    )  # fmt: skip
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    linked, todo = set(), [root]
    while todo:
        package = todo.pop()
        if package not in linked:
            linked.add(package)
            for dep in nodes[package]["deps"]:
                # Build and dev dependencies are not in the binary.
                if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                    todo.append(dep["pkg"])
    linked.remove(root)

    parts = []
    for package in sorted((packages[i] for i in linked), key=lambda p: (p["name"], p["version"])):
        name = f"{package['name']} {package['version']}"
        texts = license_files(package)
        if not texts:
            sys.exit(f"{name} ({package['license']}) has no license file")
        rule = "=" * 72
        parts.append(f"{rule}\n{name}: {package['license']}\n{package['repository'] or ''}\n{rule}\n")
        parts += [f"--- {f.name}\n\n{f.read_text('utf-8').strip()}\n" for f in texts]
    return "\n".join(parts)


def std_notice() -> Path:
    """The copyright notices of the Rust standard library."""
    sysroot = Path(output("rustc", "--print", "sysroot").strip())
    path = sysroot / "share/doc/rust/COPYRIGHT-library.html"
    if not path.is_file():
        sys.exit(f"{path} is missing")
    return path


def add_notices(directory: Path, feature: str, target: str) -> list[str]:
    (directory / "THIRD-PARTY-LICENSES.txt").write_bytes(
        third_party(feature, target).replace("\r\n", "\n").encode()
    )
    shutil.copyfile(std_notice(), directory / "RUST-STANDARD-LIBRARY-COPYRIGHT.html")
    for name in DOCS:
        shutil.copyfile(ROOT / name, directory / name)
    return ["THIRD-PARTY-LICENSES.txt", "RUST-STANDARD-LIBRARY-COPYRIGHT.html"]


def pack_npm(kind: str, pkg: Path, out: Path) -> Path:
    manifest = json.loads((pkg / "package.json").read_text("utf-8"))
    notices = add_notices(pkg, "wasm", "wasm32-unknown-unknown")
    manifest["files"] = sorted({*manifest["files"], *notices, *DOCS})
    (pkg / "package.json").write_bytes((json.dumps(manifest, indent=2) + "\n").encode())
    with tempfile.TemporaryDirectory() as temporary:
        npm = shutil.which("npm")  # npm.cmd on Windows
        if npm is None:
            sys.exit("npm is missing")
        subprocess.run(
            [npm, "pack", "--silent", "--pack-destination", temporary],
            cwd=pkg, check=True, stdout=subprocess.DEVNULL,
        )  # fmt: skip
        (packed,) = Path(temporary).glob("*.tgz")
        archive = out / f"operantkit-experiment-{kind}.tgz"
        shutil.copyfile(packed, archive)
    return archive


def main() -> None:
    if len(sys.argv) != 5 or sys.argv[1] != "npm":
        sys.exit(__doc__)
    _, _, name, source, out = sys.argv
    out_dir = Path(out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    print(pack_npm(name, Path(source).resolve(), out_dir))


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Writes the license of every third-party crate built into Wallpapr's three
programs, with each crate's own license files, to the path given.

    scripts/dependency-licenses.py target/dist/dependency-licenses.txt

Run from the repository after a build, so Cargo has the sources.
"""
import json
import pathlib
import subprocess
import sys

BINARIES = {"wallpaprd", "wallpapr-cli", "wallpapr-app"}
LICENSE_FILES = ("license", "licence", "copying", "notice", "unlicense")


def main(out):
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked"],
            capture_output=True, text=True, check=True,
        ).stdout
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [p["id"] for p in meta["packages"] if p["name"] in BINARIES and p["source"] is None]
    seen = set()
    while todo:
        pid = todo.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for dep in nodes[pid]["deps"]:
            kinds = {k["kind"] for k in dep["dep_kinds"]}
            if kinds & {None, "build"}:
                todo.append(dep["pkg"])
    third = sorted(
        (packages[p] for p in seen if packages[p]["source"] is not None),
        key=lambda p: (p["name"], p["version"]),
    )
    parts = [
        "Wallpapr includes the following third-party crates. Each is listed with "
        "its license and the license files it ships.\n"
    ]
    for p in third:
        parts.append("=" * 78)
        parts.append(f"{p['name']} {p['version']}: {p.get('license') or 'see license file'}")
        if p.get("repository"):
            parts.append(p["repository"])
        parts.append("")
        root = pathlib.Path(p["manifest_path"]).parent
        files = sorted(f for f in root.iterdir() if f.is_file() and f.name.lower().startswith(LICENSE_FILES))
        if not files:
            parts.append(f"(The package has no license file; its license is {p.get('license')}.)\n")
        for f in files:
            parts.append(f"--- {f.name}")
            parts.append(f.read_text(errors="replace").rstrip() + "\n")
    path = pathlib.Path(out)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(parts))
    print(f"{path}: {len(third)} crates")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])

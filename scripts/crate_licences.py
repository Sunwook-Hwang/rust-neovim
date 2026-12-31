#!/usr/bin/env python3
"""Copy the license texts of the Rust crates that the editor is linked with.

Usage: crate_licences.py <directory>

The directory gets a folder for each crate, and README.txt with the list of them.
"""

import json
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
TEXTS = ("LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")
# Crates that come without the text: where it is here, by the address of their source.
ELSEWHERE = {"https://github.com/madsmtm/objc2": ROOT / "third_party/objc2"}


def linked_crates():
    """The crates from elsewhere that the workspace needs at run time, on this platform."""
    version = subprocess.check_output(["rustc", "-vV"], text=True)
    host = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host]
    data = json.loads(subprocess.check_output(command, cwd=ROOT, text=True))
    packages = {package["id"]: package for package in data["packages"]}
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    seen, todo = set(), list(data["workspace_members"])
    while todo:
        here = todo.pop()
        if here not in seen:
            seen.add(here)
            todo += [d["pkg"] for d in nodes[here]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    found = [packages[i] for i in seen if packages[i]["source"]]
    return sorted(found, key=lambda package: (package["name"], package["version"]))


def texts_of(crate):
    here = Path(crate["manifest_path"]).parent
    texts = sorted(f for f in here.iterdir() if f.is_file() and f.name.upper().startswith(TEXTS))
    if not texts and crate["repository"] in ELSEWHERE:
        texts = sorted(ELSEWHERE[crate["repository"]].iterdir())
    if not texts:
        raise SystemExit(f"crate_licences: {crate['name']} {crate['version']} has no license text")
    return texts


def main():
    dest = Path(sys.argv[1])
    lines = ["The Rust crates that rust-neovim is linked with, and their licenses:", ""]
    for crate in linked_crates():
        name = f"{crate['name']}-{crate['version']}"
        (dest / name).mkdir(parents=True, exist_ok=True)
        for text in texts_of(crate):
            shutil.copyfile(text, dest / name / text.name)
        lines.append(f"{name}: {crate['license'] or 'see its text'}, {crate['repository'] or 'crates.io'}")
    (dest / "README.txt").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()

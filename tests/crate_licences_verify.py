#!/usr/bin/env python3
"""A package gets the license text of each Rust crate it is linked with."""

from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]

with tempfile.TemporaryDirectory() as directory:
    dest = Path(directory) / "crates"
    subprocess.run([sys.executable, str(ROOT / "scripts/crate_licences.py"), str(dest)], check=True)
    listed = [line.split(":")[0] for line in (dest / "README.txt").read_text().splitlines()[2:]]
    folders = sorted(folder for folder in dest.iterdir() if folder.is_dir())
    assert listed and sorted(listed) == [folder.name for folder in folders], (listed, folders)
    assert any(name.startswith("memchr-") for name in listed), listed
    for folder in folders:
        assert any(text.stat().st_size > 200 for text in folder.iterdir()), f"no license text: {folder.name}"
print(f"crate_licences_verify: ok ({len(listed)} crates)")

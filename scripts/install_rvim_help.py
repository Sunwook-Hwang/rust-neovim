#!/usr/bin/env python3
"""Install the repo-owned rvi help files (runtime/doc/rvim*.txt) into a runtime and rebuild its
help tags: runtime/doc and the doc directory of every bundled pack plugin (netrw, matchit).

Usage: install_rvim_help.py <runtime_dir> <nvim_binary>
Used by promote.py (build/stable) and package-portable.py (release packages).
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def doc_dirs(runtime: Path) -> list[Path]:
    """Every directory `:help` searches in a shipped runtime (C: runtime/CMakeLists.txt)."""
    return [runtime / "doc", *sorted(runtime.glob("pack/dist/opt/*/doc"))]


def install(runtime: Path, nvim: Path) -> None:
    doc = runtime / "doc"
    if not doc.is_dir() or doc.is_symlink():
        raise SystemExit(f"install_rvim_help: {doc} is not a writable runtime doc directory")
    files = sorted((ROOT / "runtime/doc").glob("rvim*.txt"))
    if not files:
        raise SystemExit("install_rvim_help: no runtime/doc/rvim*.txt in the repo")
    for src in files:
        shutil.copy2(src, doc / src.name)
    dirs = doc_dirs(runtime)
    proc = subprocess.run(
        [str(nvim), "--clean", "-i", "NONE", "--headless",
         *(arg for d in dirs for arg in ("-c", f"helptags {d}")), "-c", "qa!"],
        capture_output=True, text=True, timeout=60,
        env=os.environ | {"VIMRUNTIME": str(runtime)}, stdin=subprocess.DEVNULL,
    )
    out = proc.stdout + proc.stderr
    if proc.returncode != 0 or "E154" in out or "E670" in out:
        raise SystemExit(f"install_rvim_help: helptags failed (rc={proc.returncode}):\n{out}")
    missing = [str(d) for d in dirs if not (d / "tags").is_file()]
    if missing:
        raise SystemExit(f"install_rvim_help: no tags file written in {', '.join(missing)}")
    tags = (doc / "tags").read_text(encoding="utf-8", errors="replace")
    if "\nrvim\trvim.txt\t" not in "\n" + tags:
        raise SystemExit(f"install_rvim_help: {doc / 'tags'} has no rvim tag")


def stage(dest: Path, nvim: Path) -> Path:
    """Stage repo runtime/ under dest with generated help tags; the tracked runtime/ has none."""
    runtime = dest / "runtime"
    runtime.mkdir()
    for entry in (ROOT / "runtime").iterdir():
        # install() writes tags into these two: copy them so the tracked files stay clean.
        if entry.name in ("doc", "pack"):
            shutil.copytree(entry, runtime / entry.name)
        else:
            (runtime / entry.name).symlink_to(entry)
    install(runtime, nvim)
    return runtime


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    install(Path(sys.argv[1]), Path(sys.argv[2]))

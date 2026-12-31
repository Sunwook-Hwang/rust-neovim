#!/usr/bin/env python3
# mode: no-binary (compares files)
"""The Lua files of the runtime that rvim changed keep every line of nvim's at its number.

An error, a traceback and `debug.getinfo()` name a line, and a plugin that asks for one gets nvim's. So a change is
made on an existing line, marked `-- rvim`, or behind the last function, before `return M`.
"""

from __future__ import annotations

import sys
from pathlib import Path

from _editor_env import oracle_path

ROOT = Path(__file__).resolve().parents[1]
OURS = ROOT / "runtime/lua"
# These are rewritten: their lines are not nvim's.
OWN = {"vim/diagnostic.lua"} | {f"vim/treesitter{name}" for name in (".lua", "/")}


def moved(nvim: list[str], ours: list[str]) -> list[str]:
    """What is wrong with `ours`, a changed copy of `nvim`."""
    end = len(nvim)
    while end and (not nvim[end - 1].strip() or nvim[end - 1].startswith("return ")):
        end -= 1
    wrong = [
        f"line {number + 1} is {(ours[number] if number < len(ours) else 'missing').strip()[:80]!r}, not {nvim[number].strip()[:80]!r}"
        for number in range(end)
        if number >= len(ours) or (ours[number] != nvim[number] and "rvim" not in ours[number])
    ]
    if ours[len(ours) - (len(nvim) - end) :] != nvim[end:]:
        wrong.append("the end is not nvim's")
    return wrong


def main() -> int:
    if moved(["a", "b", "return M"], ["a", "b -- rvim: x", "more", "return M"]) or not moved(["a", "b"], ["a", "new", "b"]):
        print("FAIL: this test does not see a line that has moved")
        return 1
    oracle = oracle_path()
    if oracle is None:
        print("SKIP: nvim 0.12.6 is not available")
        return 0
    theirs = Path(oracle).resolve().parents[1] / "share/nvim/runtime/lua"
    if not theirs.is_dir():
        print(f"SKIP: {theirs} is not there")
        return 0
    seen = failed = 0
    for path in sorted(OURS.rglob("*.lua")):
        name = path.relative_to(OURS).as_posix()
        if not (theirs / name).exists() or any(name == own or own.endswith("/") and name.startswith(own) for own in OWN):
            continue
        seen += 1
        wrong = moved((theirs / name).read_text(encoding="utf-8").splitlines(), path.read_text(encoding="utf-8").splitlines())
        failed += bool(wrong)
        for line in wrong[:3]:
            print(f"  {name}: {line}")
    print(f"FAIL: {failed} of {seen} files" if failed else f"ok: {seen} files keep nvim's lines")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

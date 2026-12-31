#!/usr/bin/env python3
"""The message about a damaged ShaDa entry is the one of nvim 0.12.6, also where it has no detail (#686).

nvim prints [NULL] for the detail that is missing. Every kind of entry is read with a value that is cut off,
missing, or of the wrong type. A message about an autocommand or a job whose name is not set has the same source.
Usage: shada_damaged_entry_message_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
KEYS = [b"sm", b"sp", b"n", b"f", b"rc", b"rt", b"rw", b"ru", b"l", b"c", b"zz"]
VALUES = [b"", b"\xc4\x09", b"\xc4\x09/f", b"\xd9", b"\xc1", b"\x91", b"\xc3", b"\xa1x", b"\x05", b"\xff", b"\xc4\x01x", b"\x90", b"\xcb\x00"]


def entries() -> list[bytes]:
    bodies = [b"", b"\xc1", b"\x91\x01", b"\x80", b"\x81", b"\x82\xa1n\x61", b"\x81\x01\x01", b"\x91", b"\x93\x00\xc4\x01a", b"\xc4\x09"]
    bodies += [b"\x81" + bytes([0xA0 + len(key)]) + key + value for key in KEYS for value in VALUES]
    return [b"\x01\x01\x01\x80" + bytes([kind, 1, len(body)]) + body for kind in range(1, 13) for body in bodies]


def messages(binary: str, directory: Path, files: list[bytes]) -> list[str]:
    directory.mkdir()
    for index, content in enumerate(files):
        (directory / f"{index}.shada").write_bytes(content)
    script = (
        "set shada='9 nomore\nlet g:o = []\n"
        f"for g:i in range({len(files)})\n  let v:errmsg = ''\n  silent! exe 'rshada!' g:i .. '.shada'\n"
        "  call add(g:o, g:i .. ' ' .. v:errmsg)\nendfor\n"
        "call add(g:o, execute('verbose doautocmd User None', 'silent!'))\n"
        "call writefile(split(join(g:o, \"\\n\"), \"\\n\"), 'out')\nqa!\n")
    (directory / "s.vim").write_text(script)
    done = subprocess.run([binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.vim"], cwd=directory,
                          env=editor_env(binary, directory), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False)
    out = directory / "out"
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL: {binary}: exit {done.returncode}: {done.stderr.decode(errors='replace')[-600:]}")
    return out.read_text(errors="replace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve())
    oracle = oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    files = entries()
    with tempfile.TemporaryDirectory(prefix="shada-damaged-") as temporary:
        want = messages(str(oracle), Path(temporary) / "nvim", files)
        got = messages(rvim, Path(temporary) / "rvim", files)
    different = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in different[:8]:
        print(f"  nvim: {a[:300]}\n  rvim: {b[:300]}")
    if different or len(want) != len(got) or not any("[NULL]" in line for line in want):
        print(f"FAIL: {len(different)} of {len(want)} messages differ, {len(got)} from rvim")
        return 1
    print(f"ok: {len(want)} messages")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

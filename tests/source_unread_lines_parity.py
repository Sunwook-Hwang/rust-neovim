#!/usr/bin/env python3
"""An active :source sees in-place writes beyond its stdio read-ahead, and nothing written after its end."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
PREFIX = (
    b"lua local f=assert(vim.uv.fs_open('owned.vim','r+',0)); "
    b"assert(vim.uv.fs_write(f,'new',vim.g.source_offset)==3); assert(vim.uv.fs_close(f))\n"
)
BODY = PREFIX + (b'"' + b'a' * 74 + b'\n') * 256 + b"let g:source_value = '"


def run(binary: Path, cwd: Path, runtime: Path | None) -> list:
    (cwd / "owned.vim").write_bytes(BODY + b"old'\n")
    env = editor_env(str(binary.resolve()))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    result = subprocess.run(
        [str(binary.resolve()), "--headless", "--clean", "-i", "NONE", "-n",
         "-c", f"let g:source_offset = {len(BODY)}", "-c", "source owned.vim",
         "-c", "lua local lines=vim.fn.readfile('owned.vim'); "
               "io.write(vim.json.encode({vim.g.source_value, lines[#lines]}) .. '\\n')",
         "-c", "qa!"],
        cwd=cwd, env=env, capture_output=True, text=True, timeout=30,
    )
    assert result.returncode == 0, f"{binary}: {result.stderr}"
    assert (cwd / "owned.vim").read_bytes() == BODY + b"new'\n", "in-place write did not occur"
    return json.loads(result.stdout)


def appended(binary: Path, cwd: Path, runtime: Path | None, padding: int, newline: bytes) -> list:
    """What a script leaves behind that adds a line to itself with its last line."""
    script = cwd / "grows.vim"
    text = b"let g:ran = ['script']\n" + (b'"' + b"a" * 74 + b"\n") * padding
    script.write_bytes(text + b"call writefile(['', 'call add(g:ran, \"added\")'], 'grows.vim', 'a')" + newline)
    env = editor_env(str(binary.resolve()))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    result = subprocess.run(
        [str(binary.resolve()), "--headless", "--clean", "-i", "NONE", "-n", "-c", "source grows.vim",
         "-c", "lua io.write(vim.json.encode({vim.g.ran, #vim.fn.readfile('grows.vim')}) .. '\\n')", "-c", "qa!"],
        cwd=cwd, env=env, capture_output=True, text=True, timeout=30,
    )
    assert result.returncode == 0 and not result.stderr, f"{binary}: {result.stderr}"
    return json.loads(result.stdout)


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim")
    expected = ["new", "let g:source_value = 'new'"]
    with TemporaryDirectory(prefix="source-unread-") as tmp:
        cwd = Path(tmp)
        if ORACLE.is_file():
            assert run(ORACLE, cwd, None) == expected
        got = run(binary, cwd, ROOT / "runtime")
        assert got == expected, f"sourced {got!r}, expected {expected!r}"
        for padding in (0, 60, 300):
            for newline in (b"\n", b""):
                got = appended(binary, cwd, ROOT / "runtime", padding, newline)
                assert got[0] == ["script"], f"{padding} {newline!r}: text added after the end ran: {got!r}"
                if ORACLE.is_file():
                    want = appended(ORACLE, cwd, None, padding, newline)
                    assert got == want, f"{padding} {newline!r}: {got!r}, nvim {want!r}"
    print("source_unread_lines_parity: in-place edit visible to :source, text after its end not run")


if __name__ == "__main__":
    main()

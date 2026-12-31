#!/usr/bin/env python3
"""An empty 'filetype' does not count as "FileType was triggered" (Neovim #41711).

Upstream v0.12.6 dd292204e4: apply_autocmds sets b_did_filetype for a FileType
event only when 'filetype' is not empty, so a later :setfiletype still works.
Cases:
1. upstream filetype_spec: a FileType event fired on the empty buffer during
   BufReadPre of a nested :edit must not stop filetype detection (markdown).
   Red before the fix: 'filetype' stays empty.
2. Guard (same on 0.12.5): after :doautocmd FileType in a buffer with an
   empty 'filetype', did_filetype() is 0 and :setf c sets 'filetype'.
The results must match nvim 0.12.6.

Usage: setfiletype_empty_filetype_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
filetype on
autocmd FileType * :
autocmd BufReadPre * ++once doautoall FileType
exe 'autocmd User X ++nested edit ' .. fnameescape($PROBE_MD)
doautocmd User X
let g:out = ['nested:' .. &filetype]
enew
doautocmd FileType
let g:out += ['did:' .. did_filetype()]
setf c
let g:out += ['setf:' .. &filetype]
call writefile(g:out, $PROBE_OUT)
qa!
"""
EXPECTED = ["nested:markdown", "did:0", "setf:c"]


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        md = tmp_path / "f.md"
        md.write_text("# hi\n")
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE)
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out), PROBE_MD=str(md))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60)
        return out.read_text().splitlines() if out.is_file() else [f"<exit {proc.returncode}> {proc.stderr[-200:]}"]


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("setfiletype_empty_filetype_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if got != EXPECTED:
        print(f"setfiletype_empty_filetype_parity: FAIL\n  got  {got}\n  want {EXPECTED}")
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file():
        want = run(ORACLE, None)
        if want != got:
            print(f"setfiletype_empty_filetype_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"setfiletype_empty_filetype_parity: ok ({note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

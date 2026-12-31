#!/usr/bin/env python3
"""netrw writes `.netrwhist` entries through string(), as Neovim v0.12.6 does.

runtime/pack/dist/opt/netrw/autoload/netrw.vim carries Neovim 60ee2a5e29
(vim-patch 9.2.0495), upstream since the v0.12.6 runtime sync. A history
entry holding `'` must come out quoted. The oracle for this is
v0.12.6 (build/baseline is v0.12.5, which still writes the entry unquoted);
when the pinned Neovim 0.12.6 is available, its output must
match too.

Usage: netrw_dirhist_quote_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
EXPECTED = "let g:netrw_dirhist_1='/tmp/a''b'"
PROBE = """\
let g:netrw_dirhistmax = 10
packadd netrw
runtime autoload/netrw.vim
let g:netrw_dirhistcnt = 1
let g:netrw_dirhist_1 = "/tmp/a'b"
let s:sid = filter(getscriptinfo({'name': 'netrw.vim'}), 'v:val.name =~# "autoload/netrw.vim$"')[0].sid
call call(printf('<SNR>%d_NetrwBookHistSave', s:sid), [])
qa!
"""


def history_line(binary: Path, runtime: Path | None) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.vim"
        probe.write_text(PROBE)
        env = dict(os.environ, XDG_STATE_HOME=str(Path(tmp) / "state"))
        env.pop("VIMRUNTIME", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                       env=env, capture_output=True, timeout=30, check=False)
        # stdpath('state') is state/nvim for Neovim and state/rvim for rvi.
        lines = [line for hist in (Path(tmp) / "state").glob("*/netrw/.netrwhist")
                 for line in hist.read_text().splitlines()]
        return next((line for line in lines if line.startswith("let g:netrw_dirhist_1=")), "<no history written>")


def default_binary() -> Path:
    for cand in (ROOT / "build/reovim/bin/nvim", ROOT / "target/release/rvi"):
        if cand.is_file():
            return cand
    raise SystemExit("netrw_dirhist_quote_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    got = history_line(rvi, ROOT / "runtime")
    if got != EXPECTED:
        print(f"netrw_dirhist_quote_parity: FAIL: rvi wrote {got!r}, want {EXPECTED!r}")
        return 1
    oracle = pinned_nvim()
    note = "no v0.12.6 oracle"
    if oracle.is_file():
        want = history_line(oracle, None)
        if want != got:
            print(f"netrw_dirhist_quote_parity: FAIL: nvim 0.12.6 wrote {want!r}, rvi {got!r}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"netrw_dirhist_quote_parity: ok ({note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""menu_get() tells :noremenu from :menu <script> (Neovim #41686).

Upstream v0.12.6 17b908fc8e: 'noremap' is 1 only for REMAP_NONE (-1) and
'sid' only for REMAP_SCRIPT (-2). Before, both were bit tests of the same
negative value, so :noremenu and :menu <script> both reported noremap=1 sid=1.
The results must match nvim 0.12.6.

Usage: menu_get_noremap_sid_parity.py [rvi-binary]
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
noremenu Test.x x
menu <script> Test.y y
menu Test.z z
let g:out = []
for m in menu_get('Test')[0].submenus
  let n = m.mappings.n
  let g:out += [m.name .. ' noremap=' .. n.noremap .. ' sid=' .. n.sid]
endfor
call writefile(g:out, $PROBE_OUT)
qa!
"""
EXPECTED = ['x noremap=1 sid=0', 'y noremap=0 sid=1', 'z noremap=0 sid=0']


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE)
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60)
        return out.read_text().splitlines() if out.is_file() else [f"<exit {proc.returncode}> {proc.stderr[-200:]}"]


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("menu_get_noremap_sid_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if got != EXPECTED:
        print(f"menu_get_noremap_sid_parity: FAIL\n  got  {got}\n  want {EXPECTED}")
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file():
        want = run(ORACLE, None)
        if want != got:
            print(f"menu_get_noremap_sid_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"menu_get_noremap_sid_parity: ok ({note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

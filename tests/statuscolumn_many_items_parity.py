#!/usr/bin/env python3
"""'statuscolumn' with more items than the item array holds (Neovim #41640).

Upstream v0.12.6 (04197decd6) grows the statusline item array after the
items `%s`/`%C` and a left-aligned `%l` add mid-item. Without that growth, the
writes land past the array. These are the two cases from upstream's
statuscolumn_spec. The screen must match nvim 0.12.6, and on macOS the probe
also runs under libgmalloc with MALLOC_STRICT_SIZE=1, where a write past the
array hits a guard page and the editor dies. libgmalloc covers only
allocations made through the system malloc; the Rust global allocator is
mimalloc, which libgmalloc does not see.

Usage: statuscolumn_many_items_parity.py [rvi-binary]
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
PROBE = r"""
func Rows(n)
  return map(range(1, a:n), {_, r -> join(map(range(1, 8), {_, c -> screenstring(r, c)}), '')})
endfunc
set nonumber signcolumn=yes
let &statuscolumn = repeat('%=', 99) .. '%s'
normal! 5G
redraw!
let g:out = ['sign'] + Rows(13)
func Statuscolumn()
  return repeat('%=', v:relnum == 0 ? 149 : 99) .. '%l '
endfunc
set number numberwidth=4 relativenumber
set statuscolumn=%!Statuscolumn()
redraw!
let g:out += ['number'] + Rows(13)
call writefile(g:out + ['alive'], $PROBE_OUT)
qa!
"""
# nvim 0.12.6 on an 80x24 headless grid.
EXPECTED = (
    ["sign"] + ["  aaaaa "] * 13
    + ["number"] + [f"    {n} aa" for n in (4, 3, 2, 1)] + ["5     aa"]
    + [f"    {n} aa" for n in range(1, 9)]
    + ["alive"]
)


GMALLOC = Path("/usr/lib/libgmalloc.dylib")


def run(binary: Path, runtime: Path | None, guard: bool = False) -> tuple[list[str], str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        text = tmp_path / "f.txt"
        text.write_text("aaaaa\n" * 13)
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE)
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if guard:
            env.update(DYLD_INSERT_LIBRARIES=str(GMALLOC), MALLOC_STRICT_SIZE="1")
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe), str(text)],
                              env=env, capture_output=True, text=True, timeout=60)
        return (out.read_text().splitlines() if out.is_file() else [f"<exit {proc.returncode}>"]), proc.stderr


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("statuscolumn_many_items_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    got, _ = run(rvi, runtime)
    guarded = "no libgmalloc"
    if GMALLOC.is_file():
        guarded_out, _ = run(rvi, runtime, guard=True)
        if guarded_out != got:
            print(f"statuscolumn_many_items_parity: FAIL under libgmalloc (item write past the array): {guarded_out}")
            return 1
        guarded = "libgmalloc clean"
    if got != EXPECTED:
        print(f"statuscolumn_many_items_parity: FAIL: screen\n  got  {got}\n  want {EXPECTED}")
        return 1
    oracle = pinned_nvim()
    note = "no v0.12.6 oracle"
    if oracle.is_file():
        want, _ = run(oracle, None)
        if want != got:
            print(f"statuscolumn_many_items_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"statuscolumn_many_items_parity: ok ({note}, {guarded})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""RS-059: mapping lookup decodes the typed keys once per lookup, not once per candidate map.

Part 1 (parity): typed sequences with plain, special (`<C-x>`, `<M-a>`, `<F5>`, `<Plug>`) and
prefix-sharing mappings, plus 'langmap', must fire the same mappings in the same order as
official nvim.

Part 2 (cost): 600 Normal-mode maps share the 11-key prefix `<Space>abcdefghij`, so every
lookup used to re-decode up to 12 typed keys for each of the 600 candidates. Typing 1500 such
sequences must not retire more than 0.70x of nvim's instructions (macOS; now 0.66x to 0.68x: the decoded prefix is compared as a
slice; 1.00x with a look at the decoder per byte, 1.91x with a decode per candidate). The bound is for the release binary:
the profile that `make build-verify` uses for its quick build does 8 % more work here. Each side counts as the median of
five runs.

usage: map_decode_once_regression.py [--bin BIN | BIN]; the cost part needs a release binary.
"""
from __future__ import annotations

import argparse
import json
import os
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path
from _work_meter import available, lua_work

# mode: Lua startup (NVIM_APPNAME=nvim); the probes use `lua` in both engines.
PARITY = r"""
vim.g.hits = {}
local function hit(name) return '<Cmd>call add(g:hits, "' .. name .. '")<CR>' end
local maps = {
  {'n', '<Space>a', 'sa'}, {'n', '<Space>ab', 'sab'}, {'n', '<Space>abc', 'sabc'},
  {'n', '<C-x>y', 'cxy'}, {'n', '<M-a>', 'ma'}, {'n', '<F5>', 'f5'}, {'n', 'gz', 'gz'},
  {'n', '<Plug>(x)', 'plug'}, {'n', 'Q', '<Plug>(x)', true}, {'n', 'ö', 'oe'},
  {'n', '<C-Space>', 'cspace'}, {'n', 'zq', 'zq'},
}
for _, m in ipairs(maps) do
  if m[4] then vim.keymap.set(m[1], m[2], m[3], {remap = true})
  else vim.keymap.set(m[1], m[2], hit(m[3])) end
end
vim.o.timeout = false
local seqs = {'<Space>abc', '<Space>ab<Esc>', '<C-x>y', '<M-a>', '<F5>', 'gz', 'Q', 'ö',
  '<C-Space>', '<Space>a<Esc>', 'zq'}
for _, s in ipairs(seqs) do vim.api.nvim_feedkeys(vim.keycode(s), 'xt', false) end
vim.o.langmap = 'qz,zq'
vim.api.nvim_feedkeys('zq', 'xt', false)
local f = assert(io.open(os.getenv('OUT'), 'w')) f:write(vim.json.encode(vim.g.hits)) f:close()
"""

COST_SETUP = r"""
vim.g.c = 0
for i = 0, 599 do
  vim.keymap.set('n', string.format('<Space>abcdefghij%03d', i), '<Cmd>let g:c += 1<CR>')
end
vim.o.timeout = false
"""
COST = r"""
vim.api.nvim_feedkeys(vim.keycode(string.rep('<Space>abcdefghij599', 1500)), 'xt', false)
return vim.g.c
"""


def run(binary: str, td: Path, tag: str, lua: str) -> str:
    out = td / f"{tag}.out"
    probe = td / f"{tag}.lua"
    probe.write_text(lua)
    env = editor_env(binary, NVIM_APPNAME="nvim", OUT=str(out), XDG_STATE_HOME=str(td / "state"))
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-i", "NONE", "-c", f"luafile {probe}", "-c", "qa!"],
        env=env, cwd=td, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120,
    )
    if not out.is_file():
        raise SystemExit(f"FAIL: {tag} wrote no result (rc={proc.returncode})\n{proc.stderr[-2000:]}")
    return out.read_text()


MOST = 0.70
RUNS = 5


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("binary", nargs="?")
    ap.add_argument("--bin")
    a = ap.parse_args()
    rvi = str(Path(a.bin or a.binary or os.environ.get("RVIM_BIN") or "build/reovim/bin/nvim").resolve())
    ref = oracle_path()
    if not ref:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="rs059-") as d:
        td = Path(d)
        got = json.loads(run(rvi, td, "rvi-parity", PARITY))
        want = json.loads(run(ref, td, "nvim-parity", PARITY))
        if got != want:
            print(f"FAIL: fired mappings differ from nvim\n rvi:  {got}\n nvim: {want}", file=sys.stderr)
            return 1
    if not available():
        print(f"map_decode_once_regression: parity {len(want)} hits ok; SKIP cost: no instruction counter here")
        return 0
    runs = [[lua_work(b, editor_env(b), COST_SETUP, COST) for _ in range(RUNS)] for b in (rvi, ref)]
    fired = {count for side in runs for _, count in side}
    assert fired == {1500}, f"mapping count {fired}"
    r, n = (statistics.median(work for work, _ in side) for side in runs)
    ratio = r / n
    print(f"map_decode_once_regression: parity {len(want)} hits ok; 1500 lookups x 600 maps "
          f"rvi {r / 1e6:.0f}M nvim {n / 1e6:.0f}M instructions, ratio {ratio:.4f}")
    if ratio > MOST:
        print(f"FAIL: shared-prefix mapping lookup costs {ratio:.4f}x of nvim (want <= {MOST}x)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

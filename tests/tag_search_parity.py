#!/usr/bin/env python3
"""Parity and benchmark for RS-132 (tag / :help file search)."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from _work_meter import LUA_WORK, available  # noqa: E402


ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
RUNTIME = Path(__file__).resolve().parent.parent / "runtime"

LUA_PROBE = LUA_WORK + r"""
local ok, err = xpcall(function()
local out_path = vim.env.PROBE_OUT
local tmpdir = vim.env.PROBE_TMP
local res = {}
-- Without a tags file every :help fails with E433, and the error would leave the editor waiting for input.
vim.cmd('helptags ' .. vim.fn.fnameescape(vim.env.PROBE_RTP .. '/doc'))
vim.o.rtp = vim.env.PROBE_RTP .. ',' .. vim.o.rtp
-- The help ftplugin needs the vimdoc parser, which a plain cargo build does not have.
vim.cmd('filetype plugin off')

-- 1. Build a sorted ctags file (5,000 entries) and verify taglist() parity
local tags_path = tmpdir .. '/tags'
local lines = {
  '!_TAG_FILE_FORMAT\t2\t/extended format/',
  '!_TAG_FILE_SORTED\t1\t/0=unsorted, 1=sorted, 2=foldcase/',
}
for i = 1, 5000 do
  table.insert(lines, string.format('sym_%05d\tsrc/f%02d.c\t/^int sym_%05d(/;"\tf', i, i % 20, i))
end
local tf = assert(io.open(tags_path, 'w'))
tf:write(table.concat(lines, '\n') .. '\n')
tf:close()

vim.o.tags = tags_path
res.exact = vim.fn.taglist('^sym_02500$')
res.first = vim.fn.taglist('^sym_00001$')
res.last = vim.fn.taglist('^sym_05000$')
res.miss = vim.fn.taglist('^sym_99999$')
res.prefix_count = #vim.fn.taglist('^sym_0123')

-- 2. Verify cache invalidation when tags file is modified
table.insert(lines, 'zzz_added\tsrc/new.c\t/^int zzz_added(/;"\tf')
tf = assert(io.open(tags_path, 'w'))
tf:write(table.concat(lines, '\n') .. '\n')
tf:close()
res.after_update = vim.fn.taglist('^zzz_added$')

-- 3. Verify :help tag resolution parity
local help_targets = { 'nvim', 'matchparen', ':sort', 'vim.keymap.set' }
res.help_files = {}
for _, target in ipairs(help_targets) do
  vim.cmd('help ' .. target)
  table.insert(res.help_files, vim.fn.fnamemodify(vim.api.nvim_buf_get_name(0), ':t'))
  vim.cmd('helpclose')
end

-- 4. Micro-benchmark: 200 exact tag lookups + 50 :help lookups
local work0 = work()
local t0 = vim.uv.hrtime()
for i = 1, 200 do
  local idx = ((i * 23) % 5000) + 1
  local got = vim.fn.taglist(string.format('^sym_%05d$', idx))
  assert(#got == 1)
end
local t1 = vim.uv.hrtime()
res.tag200_work = work() - work0

for i = 1, 20 do
  vim.cmd('help ' .. help_targets[(i % #help_targets) + 1])
  vim.cmd('helpclose')
end
local t2 = vim.uv.hrtime()

res.tag200_ms = (t1 - t0) / 1e6
res.help20_ms = (t2 - t1) / 1e6

local f = assert(io.open(out_path, 'w'))
f:write(vim.json.encode(res))
f:close()
end, debug.traceback)
if not ok then
  io.stderr:write(tostring(err) .. '\n')
  vim.cmd('cquit 1')
end
vim.cmd('qa!')
"""


def run_probe(binary: Path, tmpdir: str, label: str, vimruntime: Path | None = None) -> dict:
    lua_path = os.path.join(tmpdir, f"probe_{label}.lua")
    out_path = os.path.join(tmpdir, f"out_{label}.json")
    sub_tmp = os.path.join(tmpdir, "work")
    os.makedirs(sub_tmp, exist_ok=True)
    # doc/tags is build output, so each editor indexes its own copy of the help files.
    rtp = os.path.join(tmpdir, f"rtp_{label}")
    shutil.copytree(RUNTIME / "doc", os.path.join(rtp, "doc"), ignore=shutil.ignore_patterns("tags*"))
    with open(lua_path, "w", encoding="utf-8") as f:
        f.write(LUA_PROBE)
    env = lua_env()
    env["PROBE_OUT"] = out_path
    env["PROBE_TMP"] = sub_tmp
    env["PROBE_RTP"] = rtp
    if vimruntime:
        env["VIMRUNTIME"] = str(vimruntime)
    else:
        env.pop("VIMRUNTIME", None)
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-u", "NONE", "-S", lua_path],
        env=env,
        capture_output=True,
        text=True,
        stdin=subprocess.DEVNULL,
        timeout=30,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"{label} ({binary}) exited {proc.returncode}\n"
            f"stdout: {proc.stdout}\nstderr: {proc.stderr}"
        )
    with open(out_path, encoding="utf-8") as f:
        return json.load(f)


def main() -> int:
    rvi_bin = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    if not ORACLE.is_file():
        print(f"FAIL: nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory(prefix="tag-parity-") as tmpdir:
        rvi = run_probe(rvi_bin, tmpdir, "rvi", vimruntime=RUNTIME)
        ref = run_probe(ORACLE, tmpdir, "nvim")

    for key in ("exact", "first", "last", "miss", "prefix_count", "after_update", "help_files"):
        if rvi[key] != ref[key]:
            print(f"FAIL: mismatch on {key}", file=sys.stderr)
            print("  rvi:", json.dumps(rvi[key]), file=sys.stderr)
            print("  ref:", json.dumps(ref[key]), file=sys.stderr)
            return 1

    if available() and rvi["tag200_work"] > ref["tag200_work"] * 1.1:
        print(
            f"FAIL: 200 taglist() lookups took {rvi['tag200_work']:.0f}M instructions, nvim {ref['tag200_work']:.0f}M",
            file=sys.stderr,
        )
        return 1

    print(
        f"PASS tag_search_parity: tag200 {rvi['tag200_work']:.0f}M instructions vs nvim={ref['tag200_work']:.0f}M, rvi={rvi['tag200_ms']:.2f}ms vs nvim={ref['tag200_ms']:.2f}ms; "
        f"help20 rvi={rvi['help20_ms']:.2f}ms vs nvim={ref['help20_ms']:.2f}ms"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for WS-M2 (multi-threaded SIMD parallel search: /, ?, :g, :v, :vimgrep)."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE_LUA = r"""
local api = vim.api
vim.o.swapfile = false
vim.o.wrapscan = true

-- Build a 60,000-line buffer (> PARALLEL_MIN_LINES=16,384) with deterministic needles,
-- UTF-8 multibyte text, combining marks, case variants, and anchored lines.
local N = 60000
local lines = {}
for i = 1, N do
  if i == 12345 then
    lines[i] = 'prefix_hit alpha NEEDLE_UPPER tail'
  elseif i == 25000 then
    lines[i] = '한글_타겟_매치 combining e\204\129 end'
  elseif i == 30000 then
    lines[i] = 'exact_anchor_line'
  elseif i == 40000 then
    lines[i] = 'needle_hit_one and needle_hit_two suffix_hit'
  elseif i == 55555 then
    lines[i] = '  needle_hit_last with \226\132\170 kelvin'
  else
    lines[i] = string.format('line_%06d filler_text_without_target_value_%d', i, i % 97)
  end
end

local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
local tmp_path = vim.fn.tempname() .. '.txt'
api.nvim_buf_set_name(buf, tmp_path)
vim.cmd('silent write!')

local results = {}

-- 1) Forward `/` and backward `?` literal search + wrapscan + @/ + hlsearch
vim.o.ignorecase = false
vim.o.smartcase = false
api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd('/needle_hit')
results.fwd_1 = api.nvim_win_get_cursor(0)
results.reg_slash = vim.fn.getreg('/')
vim.cmd('normal! n')
results.fwd_2 = api.nvim_win_get_cursor(0)
vim.cmd('normal! n')
results.fwd_wrap = api.nvim_win_get_cursor(0)
vim.cmd('normal! N')
results.bwd_wrap = api.nvim_win_get_cursor(0)

-- Backward `?` from end of buffer
api.nvim_win_set_cursor(0, { N, 0 })
vim.cmd('?needle_hit')
results.bwd_1 = api.nvim_win_get_cursor(0)

-- 2) ignorecase + smartcase
vim.o.ignorecase = true
vim.o.smartcase = true
api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd('/needle_upper')
results.ic_match = api.nvim_win_get_cursor(0)
api.nvim_win_set_cursor(0, { 1, 0 })
local ok_sc = pcall(vim.cmd, '/Needle_Upper')
results.sc_nomatch = not ok_sc

-- 3) UTF-8 multibyte literal search (case-sensitive)
vim.o.ignorecase = false
api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd('/한글_타겟_매치')
results.utf8_match = api.nvim_win_get_cursor(0)

-- 4) Anchored ^prefix, suffix$, ^exact$
api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd('/^prefix_hit')
results.anchor_prefix = api.nvim_win_get_cursor(0)
api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd('/suffix_hit$')
results.anchor_suffix = api.nvim_win_get_cursor(0)
api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd('/^exact_anchor_line$')
results.anchor_exact = api.nvim_win_get_cursor(0)

-- 5) Complex regex fallback (must produce identical match)
api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd('/needle_hit_\\(one\\|last\\)')
results.regex_fallback = api.nvim_win_get_cursor(0)

-- 5b) Lookaround regex patterns (v0.4.2 #1): must not over-filter via extract_regex_must_literal
api.nvim_buf_set_lines(buf, 1499, 1500, false, { 'prefix fobar suffix' })
vim.o.ignorecase = false
vim.o.smartcase = false
results.lookaround = {}
for idx, pat in ipairs({
  [[foo\@!bar]],
  [[\vfoo@!bar]],
  [[fox\@<!bar]],
  [[\vfox@<!bar]],
}) do
  api.nvim_win_set_cursor(0, { 1, 0 })
  results.lookaround[idx] = vim.fn.search(pat, 'W')
end

-- 6) :vimgrep (with and without `g` flag) -> deterministic ascending (lnum, col)
vim.o.ignorecase = true
vim.o.smartcase = false
vim.cmd('silent vimgrep /needle_hit/gj ' .. vim.fn.fnameescape(tmp_path))
local qf_g = vim.fn.getqflist()
results.vimgrep_g = {}
for _, item in ipairs(qf_g) do
  results.vimgrep_g[#results.vimgrep_g + 1] = { item.lnum, item.col, item.end_col }
end
vim.cmd('silent vimgrep /needle_hit/j ' .. vim.fn.fnameescape(tmp_path))
local qf_nog = vim.fn.getqflist()
results.vimgrep_nog = {}
for _, item in ipairs(qf_nog) do
  results.vimgrep_nog[#results.vimgrep_nog + 1] = { item.lnum, item.col, item.end_col }
end

-- 7) :global / :vglobal deterministic mark & delete
vim.o.ignorecase = true
vim.o.smartcase = false
local g_hits = {}
vim.cmd('silent g/needle_hit/lua _G._gh = _G._gh or {}; _G._gh[#_G._gh + 1] = vim.fn.line(".")')
results.global_ic_lines = _G._gh or {}

vim.o.ignorecase = false
local orig_count = api.nvim_buf_line_count(buf)
vim.cmd('silent g/needle_hit/d')
results.after_global_del_count = api.nvim_buf_line_count(buf)
results.deleted_count = orig_count - results.after_global_del_count

-- :vglobal on a range
vim.cmd('silent 24998,25003v/한글_타겟_매치/d')
results.after_vglobal_range_count = api.nvim_buf_line_count(buf)

os.remove(tmp_path)
print('RESULT_JSON=' .. vim.json.encode(results))
"""


def run_probe(
    binary: Path,
    runtime: Path | None,
    threads: int | None = None,
    large_file: bool = False,
) -> dict:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    if threads is not None:
        env["RVIM_SEARCH_THREADS"] = str(threads)
    else:
        env.pop("RVIM_SEARCH_THREADS", None)
    if large_file:
        env["RVIM_LARGE_FILE_THRESHOLD"] = "65536"
    else:
        env.pop("RVIM_LARGE_FILE_THRESHOLD", None)

    with tempfile.TemporaryDirectory(prefix="wsm2-parity-") as td:
        script = Path(td) / "probe.lua"
        body = PROBE_LUA
        if large_file:
            # Force LargeFileStore load by writing the 60k lines to disk first and opening via :edit!
            # plus keep an edited Owned span and a dirty current line before searching.
            lf_path = Path(td) / "lf_60k.txt"
            body = (
                f"local _lf_path = {json.dumps(str(lf_path))}\n"
                + PROBE_LUA.replace(
                    "api.nvim_buf_set_lines(buf, 0, -1, false, lines)",
                    "do local _f = assert(io.open(_lf_path, 'wb')); _f:write(table.concat(lines, '\\n') .. '\\n'); _f:close() end\n"
                    "vim.cmd('edit! ' .. vim.fn.fnameescape(_lf_path))\n"
                    "buf = api.nvim_get_current_buf()\n"
                    "api.nvim_buf_set_lines(buf, 5, 6, false, { 'line_00006 owned_cow_edit NEEDLE_HIT_COW' })\n"
                    "vim.cmd('10')\n"
                    "vim.cmd('normal! A_DIRTY_CUR')",
                    1,
                )
            )
        script.write_text(
            "local _ok, _err = xpcall(function()\n"
            + body
            + "\nend, debug.traceback)\n"
            + "if not _ok then io.stderr:write('LUA_ERR: ' .. tostring(_err) .. '\\n'); vim.cmd('cq!') end\n"
            + "vim.cmd('qa!')\n",
            encoding="utf-8",
        )
        proc = subprocess.run(
            [
                str(binary),
                "--clean",
                "--headless",
                "-u",
                "NONE",
                "-n",
                "-i",
                "NONE",
                "-S",
                str(script),
            ],
            capture_output=True,
            stdin=subprocess.DEVNULL,
            text=True,
            env=env,
            timeout=60,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{binary} failed (rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
            )
        for line in (proc.stderr + "\n" + proc.stdout).splitlines():
            pos = line.find("RESULT_JSON=")
            if pos >= 0:
                return json.loads(line[pos + len("RESULT_JSON=") :])
        raise RuntimeError(
            f"{binary} produced no RESULT_JSON:\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <path-to-rvi>", file=sys.stderr)
        return 2
    rvim = Path(sys.argv[1]).resolve()
    if not ORACLE.exists():
        print(f"FAIL: pinned nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1

    for lf in (False, True):
        want = run_probe(ORACLE, None, large_file=lf)
        for t in (1, 4):
            got = run_probe(rvim, ROOT / "runtime", threads=t, large_file=lf)
            if got != want:
                print(f"FAIL [large_file={lf} threads={t}]: mismatch vs nvim 0.12.6", file=sys.stderr)
                print("WANT:", json.dumps(want, indent=2, sort_keys=True), file=sys.stderr)
                print("GOT: ", json.dumps(got, indent=2, sort_keys=True), file=sys.stderr)
                return 1

    print(
        "PASS wsm2_parallel_search_parity "
        "(60k lines memline + LargeFileStore: /, ?, wrapscan, ic/smartcase, UTF-8, anchors, regex fallback, :vimgrep g/nog, :g/:v; threads=1 & 4 exact match with nvim 0.12.6)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Parity and benchmark for RS-126 (autocmd pattern fast-path: *, *.ext, prefix*, literal)."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, oracle_path


LUA_PROBE = r"""
local out_path = vim.env.PROBE_OUT
local res = {}

local hits = {}
local aug = vim.api.nvim_create_augroup('Rs126Parity', { clear = true })

local function add(ev, pat, tag)
  vim.api.nvim_create_autocmd(ev, {
    group = aug,
    pattern = pat,
    callback = function(args)
      table.insert(hits, tag .. ':' .. (args.match or ''))
    end,
  })
end

add('User', '*', 'any')
add('User', '*.lua', 'ext_lua')
add('User', '*.rs', 'ext_rs')
add('User', 'init*', 'pref_init')
add('User', 'exact_name', 'lit_exact')
add('User', 'a?b.txt', 'glob_q')
add('User', 'dir/*.lua', 'glob_dir')

for _, pat in ipairs({
  'init.lua',
  'foo/bar.lua',
  'dir/baz.lua',
  'main.rs',
  'exact_name',
  'EXACT_NAME',
  'axb.txt',
  '',
}) do
  vim.api.nvim_exec_autocmds('User', { group = aug, pattern = pat })
end

-- Also test fileignorecase=true vs false on *.lua and literal
local saved_fic = vim.o.fileignorecase
vim.o.fileignorecase = true
vim.api.nvim_exec_autocmds('User', { group = aug, pattern = 'UPPER.LUA' })
vim.api.nvim_exec_autocmds('User', { group = aug, pattern = 'EXACT_NAME' })
vim.o.fileignorecase = false
vim.api.nvim_exec_autocmds('User', { group = aug, pattern = 'UPPER.LUA' })
vim.o.fileignorecase = saved_fic

res.hits = hits
vim.api.nvim_del_augroup_by_id(aug)

local function read_stats()
  vim.api.nvim_create_augroup('Rs126Flush', { clear = true })
  local p = vim.env.RVI_AU_PAT_STATS
  if not p or p == '' then return nil end
  local f = io.open(p, 'r')
  if not f then return nil end
  local line = f:read('*l') or ''
  f:close()
  local c, e = line:match('(%d+)%s+(%d+)')
  return c and { tonumber(c), tonumber(e) } or nil
end

res.stats_before = read_stats()

-- Micro-benchmark: register 200 fast-path autocmds (*, *.lua, literals) + 30 duplicate complex globs
local baug = vim.api.nvim_create_augroup('Rs126Bench', { clear = true })
local count = 0
local t0 = vim.uv.hrtime()
for i = 1, 100 do
  vim.api.nvim_create_autocmd('User', {
    group = baug,
    pattern = '*',
    callback = function() count = count + 1 end,
  })
end
for i = 1, 50 do
  vim.api.nvim_create_autocmd('User', {
    group = baug,
    pattern = '*.lua',
    callback = function() count = count + 1 end,
  })
end
for i = 1, 50 do
  vim.api.nvim_create_autocmd('User', {
    group = baug,
    pattern = 'ft_' .. i,
    callback = function() count = count + 1 end,
  })
end
local t1 = vim.uv.hrtime()

for _ = 1, 200 do
  vim.api.nvim_exec_autocmds('User', { group = baug, pattern = 'src/main.lua' })
end
local t2 = vim.uv.hrtime()

res.bench_count = count
res.reg_ms = (t1 - t0) / 1e6
res.fire_ms = (t2 - t1) / 1e6
vim.api.nvim_del_augroup_by_id(baug)
res.stats_after_fast = read_stats()

-- Verify interning: 30 registrations of the same complex glob compile ONCE total
local gaug = vim.api.nvim_create_augroup('Rs126Intern', { clear = true })
for _ = 1, 30 do
  vim.api.nvim_create_autocmd('User', {
    group = gaug,
    pattern = 'sub/?/file_[0-9].lua',
    callback = function() end,
  })
end
vim.api.nvim_del_augroup_by_id(gaug)
res.stats_after_intern = read_stats()

local f = assert(io.open(out_path, 'w'))
f:write(vim.json.encode(res))
f:close()
vim.cmd('qa!')
"""


def run_probe(binary: str, tmpdir: str, label: str) -> dict:
    lua_path = os.path.join(tmpdir, f"probe_{label}.lua")
    out_path = os.path.join(tmpdir, f"out_{label}.json")
    with open(lua_path, "w", encoding="utf-8") as f:
        f.write(LUA_PROBE)
    env = editor_env(binary)
    env["PROBE_OUT"] = out_path
    if label == "rvi":
        env["RVI_AU_PAT_STATS"] = os.path.join(tmpdir, "au_stats.txt")
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-S", lua_path],
        env=env,
        capture_output=True,
        text=True,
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
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim"
    ref_bin = oracle_path()
    if not ref_bin:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory(prefix="au-pat-parity-") as tmpdir:
        rvi = run_probe(rvi_bin, tmpdir, "rvi")
        ref = run_probe(ref_bin, tmpdir, "nvim")

    for key in ("hits", "bench_count"):
        if rvi[key] != ref[key]:
            print(f"FAIL: mismatch on {key}", file=sys.stderr)
            print("  rvi:", json.dumps(rvi[key]), file=sys.stderr)
            print("  ref:", json.dumps(ref[key]), file=sys.stderr)
            return 1

    sb, sf, si = rvi.get("stats_before"), rvi.get("stats_after_fast"), rvi.get("stats_after_intern")
    if not (sb and sf and si):
        print("FAIL: missing RVI_AU_PAT_STATS counters", file=sys.stderr)
        return 1
    fast_compiles, fast_execs = sf[0] - sb[0], sf[1] - sb[1]
    intern_compiles = si[0] - sf[0]
    if fast_compiles != 0 or fast_execs != 0 or intern_compiles != 1:
        print(
            f"FAIL: counter check failed: fast_compiles={fast_compiles} (want 0), "
            f"fast_execs={fast_execs} (want 0), intern_compiles={intern_compiles} (want 1)",
            file=sys.stderr,
        )
        return 1

    print(
        f"PASS autocmd_pattern_parity: "
        f"fast_compiles={fast_compiles} fast_execs={fast_execs} intern30_compiles={intern_compiles}; "
        f"reg200 rvi={rvi['reg_ms']:.2f}ms vs nvim={ref['reg_ms']:.2f}ms; "
        f"fire200x200 rvi={rvi['fire_ms']:.2f}ms vs nvim={ref['fire_ms']:.2f}ms"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

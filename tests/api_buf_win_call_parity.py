#!/usr/bin/env python3
"""nvim_buf_call / nvim_win_call match nvim 0.12.6, including errors raised inside the callback.

Regression: BufCallGuard/WinCallGuard::enter ran try_enter() on their own TryState and then
returned the guard by value, so the global message list pointed at a dead stack slot and
try_leave() freed garbage (`malloc: pointer being freed was not allocated`, SIGABRT).
Release builds hid it (the guard was built in place); the debug rvi aborted on the first
`vim.api.nvim_buf_call(0, function() end)`. Pass a debug binary to exercise that build too.

Usage: api_buf_win_call_parity.py [rvi-binary ...]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
local out = {}
local function rec(tag, ...)
  local vals = {...}
  for i, v in ipairs(vals) do
    if type(v) == 'string' then vals[i] = v:gsub('\n.*', ''):gsub('editor"%]:%d+', 'editor"]:N'):gsub('%S*probe%.lua', 'probe.lua') end
  end
  out[#out + 1] = tag .. ' => ' .. vim.inspect(vals):gsub('%s+', ' ')
end
local scratch = vim.api.nvim_create_buf(false, true)
rec('buf ret', vim.api.nvim_buf_call(scratch, function() return vim.api.nvim_get_current_buf() == scratch end))
rec('buf cur', vim.api.nvim_buf_call(0, function() return 42 end))
rec('buf nil', vim.api.nvim_buf_call(0, function() end))
rec('buf echoerr', pcall(vim.api.nvim_buf_call, scratch, function() vim.cmd('echoerr "boom"') end))
rec('buf E492', pcall(vim.api.nvim_buf_call, scratch, function() vim.cmd('notacommand') end))
rec('buf error()', pcall(vim.api.nvim_buf_call, scratch, function() error('lua boom') end))
rec('buf throw', pcall(vim.api.nvim_buf_call, scratch, function() vim.cmd('throw "thrown"') end))
rec('buf nested', vim.api.nvim_buf_call(scratch, function()
  return vim.api.nvim_buf_call(0, function() return 'inner' end)
end))
rec('buf two errs', pcall(vim.api.nvim_buf_call, scratch, function()
  vim.cmd('silent! notacmd')
  vim.cmd('echoerr "second"')
end))
rec('buf invalid', pcall(vim.api.nvim_buf_call, 9999, function() end))
local hidden = vim.fn.bufadd('api_buf_call_hidden.txt')
rec('buf hidden', vim.api.nvim_buf_call(hidden, function() return vim.fn.bufname() end))
vim.cmd('new')
local w2 = vim.api.nvim_get_current_win()
vim.cmd('wincmd p')
rec('win ret', vim.api.nvim_win_call(w2, function() return vim.api.nvim_get_current_win() == w2 end))
rec('win echoerr', pcall(vim.api.nvim_win_call, w2, function() vim.cmd('echoerr "wboom"') end))
rec('win error()', pcall(vim.api.nvim_win_call, w2, function() error('wlua') end))
rec('win nested', vim.api.nvim_win_call(w2, function()
  return vim.api.nvim_buf_call(scratch, function() return 'deep' end)
end))
rec('win invalid', pcall(vim.api.nvim_win_call, 9999, function() end))
rec('after', vim.api.nvim_get_current_win() ~= w2, vim.v.errmsg)
for i = 1, 50 do
  pcall(vim.api.nvim_buf_call, scratch, function() vim.cmd('echoerr "loop' .. i .. '"') end)
  pcall(vim.api.nvim_win_call, w2, function() error('loop' .. i) end)
end
rec('loop done', vim.api.nvim_get_current_win() ~= w2)
vim.fn.writefile(out, os.getenv('PROBE_OUT'))
vim.cmd('qa!')
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        out = Path(tmp) / "out"
        env = dict(os.environ, PROBE_OUT=str(out), XDG_STATE_HOME=str(Path(tmp) / "state"))
        env.pop("VIMRUNTIME", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-n", "-l", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60, cwd=tmp,
                              stdin=subprocess.DEVNULL)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8", errors="replace").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("api_buf_win_call_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    binaries = [Path(a).resolve() for a in sys.argv[1:]] or [default_binary()]
    want = run(ORACLE, None) if ORACLE.is_file() else None
    status = 0
    for rvi in binaries:
        got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
        if len(got) < 18 or not got[-1].startswith("loop done"):
            print(f"api_buf_win_call_parity: FAIL ({rvi}): probe did not finish\n  " + "\n  ".join(got))
            status = 1
        elif want is None:
            print(f"api_buf_win_call_parity: ok ({rvi}; no v0.12.6 oracle; probe ran)")
        elif want != got:
            diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
            print(f"api_buf_win_call_parity: FAIL ({rvi}; {len(want)} vs {len(got)} lines, "
                  f"{len(diff)} differ)\n" + "\n".join(diff[:10]))
            status = 1
        else:
            print(f"api_buf_win_call_parity: ok ({rvi}; {len(got)} checks match nvim 0.12.6)")
    return status


if __name__ == "__main__":
    sys.exit(main())

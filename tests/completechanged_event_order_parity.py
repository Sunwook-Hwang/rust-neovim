#!/usr/bin/env python3
"""CompleteChanged order, mode and item against pinned nvim 0.12.6.

Collecting matches from another buffer as one batch used to show the popup menu before
nvim does: CompleteChanged fired once too early, in mode "i", with the wrong item. Each
case types keys one by one and records every completion event for each match source,
direction and 'completeopt'.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

# Runs in the oracle and drives BINARY over RPC.
DRIVER = r"""
local binary, runtime, dir, out_path = arg[1], arg[2], arg[3], arg[4]
vim.fn.writefile({ 'foodict', 'foobar', 'fozzy' }, dir .. '/words')
vim.fn.writefile({ 'foofile1' }, dir .. '/foofile1')
vim.fn.writefile({ 'foofile2' }, dir .. '/foofile2')

local setup = [[
  local dir = ...
  vim.cmd.cd(dir)
  vim.o.hidden = true
  vim.o.dictionary = dir .. '/words'
  _G.log = {}
  for _, ev in ipairs({ 'CompleteChanged', 'CompleteDone', 'CompleteDonePre' }) do
    vim.api.nvim_create_autocmd(ev, { callback = function()
      local item = ev == 'CompleteChanged' and vim.v.event.completed_item or vim.v.completed_item
      table.insert(_G.log, table.concat({
        ev, vim.fn.mode(1), item.word or '-', vim.v.event.size or '-', vim.fn.pumvisible(),
        vim.fn.complete_info({ 'selected' }).selected, vim.api.nvim_get_current_line(),
      }, '|'))
    end })
  end
  function _G.Func(findstart, base)
    if findstart == 1 then return 0 end
    return { 'foofunc1', 'foofunc2' }
  end
  vim.o.completefunc = 'v:lua.Func'
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'foobar foobaz', 'fooqux', 'foobar two' })
]]

local layouts = {
  other_window = 'vnew',
  other_buffer = 'enew',
  two_buffers = "enew | call setline(1, ['foobaz fooalpha', 'foobeta']) | enew",
  unloaded = "enew | call setline(1, ['foounl fooalpha']) | file unl | set nohidden | bunload! 1 | enew!",
  same_buffer = 'normal! Go',
  both = "vnew | call setline(1, ['foolocal', 'foobar', '']) | normal! G",
}
local layout_names = { 'other_window', 'other_buffer', 'two_buffers', 'unloaded', 'same_buffer', 'both' }

local cases = {}
local function case(layout, cot, keys, extra)
  cases[#cases + 1] = { layout = layout, cot = cot, keys = keys, extra = extra or '' }
end
local cots = {
  'menu,popup', 'menuone', 'menuone,noselect', 'menuone,noinsert', 'menu,longest', 'menuone,longest',
  'menuone,fuzzy', 'menuone,fuzzy,noselect', 'menuone,fuzzy,nosort', 'menuone,preinsert', 'menuone,nearest', '',
}
for _, layout in ipairs(layout_names) do
  for _, cot in ipairs(cots) do
    case(layout, cot, { 'i', 'fo', '<C-n>', '<C-n>', '<C-n>', 'o', '<BS>', '<C-e>', '<Esc>' })
    case(layout, cot, { 'i', 'fo', '<C-p>', '<C-p>', '<C-y>', '<Esc>' })
  end
  for _, keys in ipairs({
    { 'i', 'foob', '<C-n>', 'a', '<C-n>', '<C-p>', '<Down>', '<Up>', '<PageDown>', '<CR>', '<Esc>' },
    { 'i', 'foobaz', '<C-n>', '<Esc>' },
    { 'i', 'nomatch', '<C-n>', '<C-p>', '<Esc>' },
    { 'i', 'fo', '<C-x>', '<C-n>', '<C-n>', '<Esc>' },
    { 'i', 'fo', '<C-x>', '<C-i>', '<C-n>', '<Esc>' },
    { 'i', 'foo', '<C-x>', '<C-l>', '<C-n>', '<Esc>' },
    { 'i', 'fo', '<C-x>', '<C-k>', '<C-n>', '<Esc>' },
    { 'i', 'foo', '<C-x>', '<C-f>', '<C-n>', '<Esc>' },
    { 'i', 'fo', '<C-x>', '<C-u>', '<C-n>', '<C-p>', '<Esc>' },
  }) do
    case(layout, 'menu,popup', keys)
    case(layout, 'menuone,noselect', keys)
  end
  for _, extra in ipairs({
    'set ignorecase infercase', 'set complete=.,w,b,u,t,i,k', 'set complete=w,b^1', 'set complete=b,.', 'set complete=k,Fv:lua.Func,b',
    'set autocomplete autocompletedelay=0',
  }) do
    case(layout, 'menuone', { 'i', 'f', 'o', '<C-n>', '<C-n>', '<C-p>', '<Esc>' }, extra)
    case(layout, 'menuone', { 'i', 'f', 'o', '<C-p>', '<C-p>', '<C-n>', '<Esc>' }, extra)
  end
end

local result = {}
for _, c in ipairs(cases) do
  local job = vim.fn.jobstart({ binary, '--clean', '-n', '--headless', '--embed' }, {
    rpc = true,
    env = runtime ~= '' and { VIMRUNTIME = runtime } or nil,
  })
  local function call(...) return vim.rpcrequest(job, ...) end
  call('nvim_exec_lua', setup, { dir })
  call('nvim_command', layouts[c.layout])
  call('nvim_command', 'set completeopt=' .. c.cot)
  if c.extra ~= '' then call('nvim_command', c.extra) end
  call('nvim_exec_lua', '_G.log = {}', {})
  local steps = {}
  for _, key in ipairs(c.keys) do
    call('nvim_input', key)
    local mode = call('nvim_get_mode')
    if mode.blocking then
      steps[#steps + 1] = key .. ' (pending)'
    else
      local log = call('nvim_exec_lua', 'local l = _G.log; _G.log = {}; return l', {})
      steps[#steps + 1] = key .. ' ' .. table.concat(log, ' ; ')
    end
  end
  result[#result + 1] = { name = ('%s cot=%s %s %s'):format(c.layout, c.cot, c.extra, table.concat(c.keys)), steps = steps }
  vim.fn.jobstop(job)
end
local f = assert(io.open(out_path, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[dict]:
    home = tmp / tag
    work = home / "work"
    work.mkdir(parents=True)
    script = home / "driver.lua"
    script.write_text(DRIVER)
    out = home / "out.json"
    env = {k: v for k, v in os.environ.items() if k not in ("VIMRUNTIME", "VIM", "NVIM")}
    for var in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
        env[var] = str(home / var)
    runtime = "" if binary == ORACLE.resolve() else str(ROOT / "runtime")
    done = subprocess.run(
        [str(ORACLE), "--clean", "-n", "--headless", "-l", str(script), str(binary), runtime, str(work), str(out)],
        cwd=home,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=600,
    )
    if done.returncode != 0 or not out.is_file():
        raise SystemExit(f"FAIL {tag} rc={done.returncode}\n{done.stdout[-2000:]}\n{done.stderr[-4000:]}")
    return json.loads(out.read_text())


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} BINARY")
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="completechanged-") as directory:
        tmp = Path(directory).resolve()
        want = run(ORACLE.resolve(), tmp, "nvim")
        got = run(binary, tmp, "rvim")
    if not any("CompleteChanged|ic|foobar" in step for case in want for step in case["steps"]):
        raise SystemExit("FAIL nvim recorded no CompleteChanged for foobar")
    bad = [(a, b) for a, b in zip(want, got, strict=True) if a != b]
    for a, b in bad[:8]:
        print(f"DIFF {a['name']}")
        for x, y in zip(a["steps"], b["steps"]):
            if x != y:
                print(f"  nvim {x}\n  rvim {y}")
                break
    if bad:
        raise SystemExit(f"FAIL {len(bad)} of {len(want)} cases differ from nvim 0.12.6")
    print(f"PASS completechanged_event_order_parity ({len(want)} cases match nvim 0.12.6)")


if __name__ == "__main__":
    main()

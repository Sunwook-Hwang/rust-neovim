#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for what a completion says about itself while keys are typed.

- complete_check() in a CompleteChanged autocommand finds a waiting key: the next key searches again (#710).
- 'completetimeout' and 'autocompletetimeout' end the scan of a big dictionary or thesaurus file (#711).
- cmdcomplete_info() keeps the original text after CTRL-A, CTRL-E and a search without a match (#753).

The oracle drives each editor through RPC, because only an editor that waits for keys completes.

usage: completion_state_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env, oracle_path, same_directory

WORDS = 1500000
DRIVER = r"""
local fn = vim.fn
local chan = fn.jobstart({ vim.env.EDITOR_UNDER_TEST, '--clean', '-n', '-i', 'NONE', '--embed' }, { rpc = true })
local function call(method, ...) return vim.rpcrequest(chan, method, ...) end
call('nvim_ui_attach', 80, 24, {})
local function lua(code, ...) return call('nvim_exec_lua', code, { ... }) end
-- Types `keys`. What `result` gives is read by a mapping, so when all keys were worked off.
lua([[
vim.g.keys_done = 0
vim.keymap.set({ 'n', 'i', 'c' }, '<F12>', '<Cmd>lua Seen()<CR>')
]])
local count = 0
local function keys(typed)
  count = count + 1
  call('nvim_input', typed .. '<F12>')
  assert(vim.wait(20000, function() return call('nvim_get_var', 'keys_done') == count end, 2), typed)
  return lua('return Result')
end
local function seen(code) lua('function Seen() Result = ' .. code .. ' vim.g.keys_done = vim.g.keys_done + 1 end') end
local out = { same = {}, items = {} }

-- #710
for _, menu in ipairs({ 'menuone,noselect', 'menuone', 'menuone,noinsert', 'menuone,longest' }) do
  for name, body in pairs({ check = 'call complete_check()', nothing = '' }) do
    seen([[(function() local i = vim.fn.complete_info({ 'selected', 'pum_visible', 'items' })
      return { i.selected, i.pum_visible, #i.items, vim.api.nvim_get_current_line() } end)()]])
    call('nvim_command', 'set shortmess+=c completeopt=' .. menu)
    call('nvim_buf_set_lines', 0, 0, -1, false, { 'foo1 foo2 fooa1 fooa2 fooa3', '' })
    call('nvim_command', 'autocmd! CompleteChanged * ' .. body)
    local states = { keys('<C-\\><C-n>2Gifoo') }
    for _, typed in ipairs({ '<C-n>', '<Down>a', '<C-n>', '<C-n>', '<C-p><BS>', '<Up><Up>', '<C-n>a', '<C-y>' }) do
      states[#states + 1] = keys(typed)
    end
    out.same['check: ' .. menu .. ', ' .. name] = states
    keys('<Esc>')
  end
end
call('nvim_command', 'autocmd! CompleteChanged')

-- #711
local words = {}
for i = 1, WORDS do words[i] = ('word%07d'):format(i) end
fn.writefile(words, 'words')
seen("#vim.fn.complete_info({ 'items' }).items")
for name, how in pairs({
  dictionary = { 'complete=k,. completetimeout=20', 'wo', '<C-n>' },
  thesaurus = { 'complete=s,. completetimeout=20', 'word000', '<C-n>' },
  automatic = { 'autocomplete complete=k,. autocompletetimeout=20', 'wo', '' },
}) do
  call('nvim_command', 'enew! | set noautocomplete completeopt=menuone dictionary=words thesaurus=words | set ' .. how[1])
  keys('A' .. how[2]:sub(1, -2))
  call('nvim_input', how[2]:sub(-1))
  -- A key that waits would end the scan too.
  vim.wait(500)
  if how[3] ~= '' then
    call('nvim_input', how[3])
    vim.wait(500)
  end
  out.items[name] = keys('')
  keys('<C-e><Esc>')
end
call('nvim_command', 'set noautocomplete completetimeout& complete&')

-- #753
seen('{ vim.fn.cmdcomplete_info(), vim.fn.getcmdline() }')
call('nvim_command', 'enew! | set incsearch wildoptions=pum wildcharm=<Tab>')
call('nvim_buf_set_lines', 0, 0, -1, false, { 'the', 'theother', 'thethere', 'other' })
for _, start in ipairs({ ':colo d', ':colo nothinglikeit', ':syntax o', '/the', '/nothing' }) do
  for _, typed in ipairs({ '<C-a>', '<Tab><C-e>', '<Tab><C-y>', '<Tab><Tab>', '<C-d>', '<C-l>', '<Tab><C-a>', '<Tab>x<C-a>', '<Tab>x' }) do
    out.same['line: ' .. start .. typed] = { keys(start), keys(typed), keys('<BS>'), keys('<Esc>') }
  end
end
fn.writefile({ vim.json.encode(out) }, 'out.json')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with same_directory() as home:
        driver = home / "driver.lua"
        driver.write_text(DRIVER.replace("WORDS", str(WORDS)), encoding="utf-8")
        result = subprocess.run(
            [str(oracle_path()), "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {driver}", "-c", "cquit"],
            env=editor_env(binary, home, EDITOR_UNDER_TEST=str(binary)), cwd=home, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=240,
        )
        out = home / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    want, got = run(oracle_path()), run(Path(sys.argv[1]).resolve())
    failed = [name for name in want["same"] if want["same"][name] != got["same"][name]]
    for name in failed[:4]:
        print(f"--- {name}\nnvim {json.dumps(want['same'][name])}\nrvim {json.dumps(got['same'][name])}")
    for name, items in want["items"].items():
        assert 0 < items < WORDS, f"nvim read the whole file: {name} {items}"
        if not 0 < got["items"][name] < WORDS:
            print(f"--- {name}: the scan did not stop, {got['items'][name]} items")
            failed.append(name)
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want['same']) + 3} differ: {'; '.join(failed)}")
    print(f"PASS: completions tell their state as nvim does ({len(want['same']) + 3} cases)")


if __name__ == "__main__":
    main()

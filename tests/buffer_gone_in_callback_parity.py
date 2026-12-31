#!/usr/bin/env python3
"""A buffer wiped, deleted or unloaded inside a callback, while the command that runs it still holds the buffer, equals nvim."""
from __future__ import annotations

import argparse
import concurrent.futures
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

EVENTS = {
    "BufAdd": "vim.cmd('badd fresh')",
    "BufNew": "vim.cmd('edit fresh')",
    "BufNewFile": "vim.cmd('edit fresh')",
    "BufReadPre": "vim.cmd('edit two')",
    "BufReadPost": "vim.cmd('edit two')",
    "BufReadCmd": "vim.cmd('edit two')",
    "BufEnter": "vim.cmd('buffer ' .. other)",
    "BufLeave": "vim.cmd('buffer ' .. other)",
    "BufWinEnter": "vim.cmd('buffer ' .. other)",
    "BufWinLeave": "vim.cmd('buffer ' .. other)",
    "BufHidden": "vim.cmd('buffer ' .. other)",
    "BufUnload": "vim.cmd('bunload! ' .. held)",
    "BufDelete": "vim.cmd('bdelete! ' .. held)",
    "BufWipeout": "vim.cmd('bwipeout! ' .. held)",
    "BufFilePre": "vim.cmd('file renamed')",
    "BufFilePost": "vim.cmd('file renamed')",
    "BufWritePre": "vim.cmd('write')",
    "BufWritePost": "vim.cmd('write')",
    "BufWriteCmd": "vim.cmd('write')",
    "FileType": "vim.cmd('setfiletype held')",
    "Syntax": "vim.cmd('set syntax=held')",
    "OptionSet": "vim.cmd('set shiftwidth=3')",
    "TextChanged": "vim.cmd('normal! ix') vim.api.nvim_exec_autocmds('TextChanged', {})",
    "InsertEnter": "vim.api.nvim_feedkeys('ix\\27', 'xt', false)",
    "InsertLeave": "vim.api.nvim_feedkeys('ix\\27', 'xt', false)",
    "WinLeave": "vim.cmd('new')",
    "WinEnter": "vim.cmd('new')",
    "WinClosed": "vim.cmd('new') vim.cmd('close')",
    "TabLeave": "vim.cmd('tabnew')",
    "TabClosed": "vim.cmd('tabnew') vim.cmd('tabclose')",
    "QuickFixCmdPost": "vim.cmd('vimgrep /b/ one two')",
    "User": "vim.api.nvim_exec_autocmds('User', { pattern = 'Held', buffer = nil })",
}
# Callbacks that are no event: how each is installed (`strike` does the damage) and what runs it.
OTHERS = {
    "on_lines": ("vim.api.nvim_buf_attach(held, false, { on_lines = strike })",
                 "vim.api.nvim_buf_set_lines(held, 0, 1, true, { 'new', 'lines' })"),
    "on_bytes": ("vim.api.nvim_buf_attach(held, false, { on_bytes = strike })",
                 "vim.api.nvim_buf_set_text(held, 0, 0, 0, 1, { 'x' })"),
    "on_detach": ("vim.api.nvim_buf_attach(held, false, { on_detach = strike })", "vim.cmd('edit!')"),
    "tagfunc": ("_G.F = function() strike() return { { name = 'x', filename = 'two', cmd = '1' } } end "
                "vim.bo.tagfunc = 'v:lua.F'", "vim.cmd('tag x')"),
    "foldexpr": ("_G.F = function() strike() return 1 end vim.wo.foldexpr = 'v:lua.F()'",
                 "vim.wo.foldmethod = 'expr' vim.cmd('normal! zR') result.level = vim.fn.foldlevel(1)"),
    "indentexpr": ("_G.F = function() strike() return 2 end vim.bo.indentexpr = 'v:lua.F()'", "vim.cmd('normal! ==')"),
    "formatexpr": ("_G.F = function() strike() return 0 end vim.bo.formatexpr = 'v:lua.F()'", "vim.cmd('normal! gqq')"),
    "omnifunc": ("_G.F = function(first) strike() return first == 1 and 0 or { 'word' } end vim.bo.omnifunc = 'v:lua.F'",
                 "vim.api.nvim_feedkeys(vim.keycode('A<C-x><C-o><Esc>'), 'xt', false)"),
    "operatorfunc": ("_G.F = strike vim.o.operatorfunc = 'v:lua.F'", "vim.cmd('normal! g@l')"),
    "SwapExists": ("vim.cmd('set shortmess-=A updatecount=200 swapfile directory=.') vim.cmd('edit two') local file = io.open('.two.swp', 'rb') "
                   "local swap = file:read('a') file:close() "
                   "vim.cmd('bwipeout! | buffer ' .. held) file = io.open('.two.swp', 'wb') "
                   # Bytes 25 to 28 are the process ID: the swap file of this editor itself is no reason to ask.
                   "file:write(swap:sub(1, 24), ('\\0'):rep(4), swap:sub(29)) file:close() vim.api.nvim_create_autocmd("
                   "'SwapExists', { group = vim.api.nvim_create_augroup('Held', {}), callback = strike })",
                   "vim.cmd('edit two')"),
    "edit, leaving": ("vim.api.nvim_create_autocmd({ 'BufLeave', 'WinLeave' }, { group = vim.api.nvim_create_augroup('Held', {}), "
                      "callback = strike })", "vim.cmd('edit two')"),
    "edit, the buffer to enter": ("vim.cmd('badd two') vim.api.nvim_create_autocmd('BufLeave', { group = vim.api.nvim_create_augroup('Held', {}), "
                                  "callback = function() held = vim.fn.bufnr('two') strike() end })", "vim.cmd('edit two')"),
    # Entries of one file in a row ask for its buffer once.
    "quickfix entries": ("vim.api.nvim_create_autocmd('BufNew', { group = vim.api.nvim_create_augroup('Held', {}), "
                         "callback = function(args) held = args.buf strike() end })",
                         "vim.fn.setqflist({}, 'r', { efm = '%f:%l:%m', lines = { 'x:1:a', 'x:2:b', 'x:3:c', 'y:1:d', 'x:4:e' } }) "
                         "result.entries = vim.tbl_map(function(item) return { item.bufnr, item.lnum } end, vim.fn.getqflist())"),
    "cmdwin": ("vim.api.nvim_create_autocmd('CmdwinEnter', { group = vim.api.nvim_create_augroup('Held', {}), callback = strike })",
               "vim.api.nvim_feedkeys(vim.keycode('q:<C-c><C-c>'), 'xt', false)"),
    "bufdo": ("", "vim.cmd('bufdo lua strike()')"),
    "windo": ("vim.cmd('split')", "vim.cmd('windo lua strike()')"),
    "global": ("", "vim.cmd('global/./lua strike()')"),
    "substitute": ("_G.F = function() strike() return 'z' end", "vim.cmd([[%s/b/\\=v:lua.F()/]])"),
    "buf_call": ("", "vim.api.nvim_buf_call(held, strike)"),
    "prompt": ("vim.bo.buftype = 'prompt' vim.fn.prompt_setcallback(held, function() strike() end)",
               "vim.api.nvim_feedkeys(vim.keycode('ihello<CR><Esc>'), 'xt', false)"),
    "timer": ("", "vim.fn.timer_start(1, strike) vim.wait(2000, function() return struck > 0 end, 5)"),
    "schedule": ("", "vim.schedule(strike) vim.wait(2000, function() return struck > 0 end, 5)"),
}
DAMAGE = {
    "wipe": "pcall(vim.cmd, 'bwipeout! ' .. held)",
    "delete": "pcall(vim.cmd, 'bdelete! ' .. held)",
    "unload": "pcall(vim.api.nvim_buf_delete, held, { force = true, unload = true })",
    "wipe current": "pcall(vim.cmd, 'bwipeout!')",
    "wipe all": "pcall(vim.cmd, '%bwipeout!')",
    # The new buffers can have the memory of the wiped one: nothing of what the command still does may reach them.
    "wipe and reuse": "pcall(function() if struck > 1 then return end vim.cmd('bwipeout! ' .. held) for i = 1, 3 do "
                      "local new = vim.api.nvim_create_buf(true, false) "
                      "vim.api.nvim_buf_set_lines(new, 0, -1, true, { 'p', 'q', 'r', 's' }) "
                      "vim.api.nvim_buf_set_text(new, i, 0, i, 1, { 'changed' }) "
                      "vim.api.nvim_buf_set_mark(new, 'a', i + 1, 0, {}) vim.api.nvim_buf_set_mark(new, '<', 1, 0, {}) "
                      "vim.api.nvim_buf_set_mark(new, '>', i, 0, {}) end end)",
}
SCRIPT = r"""
local function main()
local result = { log = {} }
vim.cmd('set shortmess+=A shada= noswapfile')
vim.fn.writefile({ 'a b', 'b c', 'c d' }, 'one')
vim.fn.writefile({ 'b two' }, 'two')
vim.cmd('silent edit three | silent edit one | set hidden')
_G.held = vim.api.nvim_get_current_buf()
_G.other = vim.fn.bufnr('three')
_G.struck = 0
local function plain(text) return (tostring(text):gsub('[^ ]*/([^/ ]*)', '%1')) end
function _G.strike()
  struck = struck + 1
  if struck > 3 then return end
  local ok, message = @DAMAGE@
  table.insert(result.log, { ok, plain(message), vim.api.nvim_buf_is_valid(held), vim.api.nvim_buf_is_loaded(held) })
end
@SETUP@
local ok, message = pcall(function() @STEP@ end)
result.ok, result.message = ok, plain(message)
vim.cmd('silent! autocmd! Held')
local function state()
  local buffers = {}
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    table.insert(buffers, { buf, vim.fs.basename(vim.api.nvim_buf_get_name(buf)), vim.api.nvim_buf_is_loaded(buf), vim.bo[buf].buflisted,
      vim.bo[buf].modified, vim.api.nvim_buf_get_lines(buf, 0, -1, false), vim.fn.getchangelist(buf),
      vim.fn.getmarklist(buf), vim.fn.undotree(buf).seq_last, #vim.fn.undotree(buf).entries })
  end
  return { buffers, vim.api.nvim_get_current_buf(), vim.fn.winnr('$'), vim.fn.tabpagenr('$'), vim.fn.bufnr('#'),
    vim.api.nvim_win_get_cursor(0), vim.fn.mode(1), plain(vim.v.errmsg), plain(vim.fn.execute('messages')), struck }
end
result.state = state()
-- The editor still works on what is left.
result.after = { pcall(vim.cmd, 'silent! only | silent! enew! | normal! ihello') }
result.after[2] = plain(result.after[2])
result.end_state = state()
local out = io.open(vim.env.OUT, 'w') out:write(vim.json.encode(result)) out:close()
vim.cmd('qa!')
end
-- OptionSet and others are not sent before the editor has started.
vim.api.nvim_create_autocmd('VimEnter', { callback = function()
  vim.schedule(function() if not pcall(main) then vim.cmd('cquit 9') end end)
end })
"""


def cases() -> dict[str, str]:
    scripts = {}
    callbacks = {name: (f"vim.api.nvim_create_autocmd('{name}', {{ group = vim.api.nvim_create_augroup('Held', {{}}), "
                        "callback = strike })", step) for name, step in EVENTS.items()}
    for name, (setup, step) in {**callbacks, **OTHERS}.items():
        for how, damage in DAMAGE.items():
            scripts[f"{name}, {how}"] = SCRIPT.replace("@DAMAGE@", damage).replace("@SETUP@", setup).replace("@STEP@", step)
    return scripts


def outcome(binary: str, script: str) -> str:
    with tempfile.TemporaryDirectory(prefix="buffer-gone-") as directory:
        (Path(directory) / "script.lua").write_text(script, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-c", "luafile script.lua"],
            cwd=directory, env=editor_env(binary, directory, OUT="out.json"), capture_output=True, text=True,
            timeout=60, stdin=subprocess.DEVNULL, check=False)
        out = Path(directory) / "out.json"
        if done.returncode or not out.exists():
            return f"exit {done.returncode}"
        return json.dumps(json.loads(out.read_text(encoding="utf-8")), sort_keys=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    parser.add_argument("--only", default="", help="run only the cases with this text in their name")
    options = parser.parse_args()
    oracle, failures = oracle_path(), 0
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    chosen = {name: script for name, script in cases().items() if options.only in name}
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        expected = pool.map(lambda script: outcome(oracle, script), chosen.values())
        actual = pool.map(lambda script: outcome(options.binary, script), chosen.values())
        for name, want, got in zip(chosen, expected, actual):
            if want != got or want.startswith("exit"):
                failures += 1
                print(f"FAIL {name}\n  nvim: {want[:700]}\n  rvim: {got[:700]}")
    print(f"{len(chosen) - failures}/{len(chosen)} cases equal nvim")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())

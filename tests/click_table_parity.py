#!/usr/bin/env python3
"""Clicks on status lines, winbars, status columns and tab lines act as in nvim 0.12.6.

Covers a click function that closes the clicked window, tables of lines that got narrower or are
not drawn any more, floats, and windows that were moved or closed.

Usage: click_table_parity.py RVIM
"""
import pathlib
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ORACLE = pinned_nvim()
SCRIPT = r"""
local out, steps = {}, {}
local function log(...) out[#out + 1] = table.concat(vim.tbl_map(tostring, { ... }), ' ') end
local function windows() return #vim.api.nvim_tabpage_list_wins(0) .. '/' .. #vim.api.nvim_list_tabpages() end
function _G.Hit(id, clicks, button, mods)
  local m = vim.fn.getmousepos()
  log('hit', id, clicks, button, '[' .. mods .. ']', m.winid ~= 0, m.screenrow, m.screencol)
end
function _G.CloseIt(id) log('close', id); vim.api.nvim_win_close(vim.fn.getmousepos().winid, true); vim.cmd('redraw!') end
function _G.Retable(id) log('retable', id); vim.o.statusline = 'plain'; vim.cmd('redraw!'); collectgarbage() end
vim.cmd([[
func! VHit(id, clicks, button, mods)
  call v:lua.Hit('v' .. a:id, a:clicks, a:button, a:mods)
endfunc
]])
local function step(name, setup, row, col, button, mods)
  steps[#steps + 1] = function()
    log('--', name)
    local ok, err = pcall(setup)
    if not ok then log(err) end
    vim.cmd('redraw!')
    if type(row) == 'function' then row, col = row() end
    vim.api.nvim_input_mouse(button or 'left', 'press', mods or '', 0, row, col)
    vim.api.nvim_input_mouse(button or 'left', 'release', mods or '', 0, row, col)
    -- A right click where nothing is clickable opens the popup menu, which waits for a key.
    if button == 'right' then vim.api.nvim_input('<Esc>') end
  end
end
local function nop() end
local function info(win) return vim.fn.getwininfo(win or vim.api.nvim_get_current_win())[1] end
local function on_status(col) return function() local i = info(); return i.winrow + i.height - 1 + i.winbar, col end end

step('statusline', function()
  vim.o.laststatus = 2; vim.o.columns = 80; vim.o.lines = 24; vim.o.mouse = 'a'
  vim.o.statusline = 'ab%7@v:lua.Hit@CLICK%Tcd%8@VHit@more%X%3Ttab%T%=right'
end, 22, 3)
for _, col in ipairs { 0, 1, 2, 6, 7, 8, 9, 12, 13, 15, 40, 79 } do step('status col ' .. col, nop, 22, col) end
step('right with mods', nop, 22, 3, 'right', 'CS')
step('middle', nop, 22, 10, 'middle')
step('wide text before', function() vim.o.statusline = '한글%1@v:lua.Hit@漢%T|%2@v:lua.Hit@' end, 22, 4)
step('wide second cell', nop, 22, 5)
step('after wide', nop, 22, 6)
step('empty label at the end', nop, 22, 7)
step('truncated', function() vim.o.statusline = '%1@v:lua.Hit@' .. ('x'):rep(60) .. '%<%2@v:lua.Hit@' .. ('y'):rep(60) end, 22, 78)
step('truncated start', nop, 22, 2)
step('split narrower', function() vim.o.statusline = '%5@v:lua.Hit@%f all%=end'; vim.cmd('vsplit') end, 22, 10)
step('right window', nop, 22, 60)
step('only', function() vim.cmd('only') end, 22, 60)
step('function changes the statusline', function() vim.o.statusline = '%5@v:lua.Retable@again' end, 22, 2)
step('plain now', nop, 22, 2)
step('function closes its window', function() vim.cmd('split'); vim.o.statusline = '%5@v:lua.CloseIt@bye' end, on_status(1))
step('closed', function() log(windows()) end, 22, 1)
step('unknown function', function() vim.o.statusline = '%5@NoSuchFunc@text' end, 22, 1)
step('global statusline', function() vim.o.statusline = 'a%5@v:lua.Hit@text%T'; vim.o.laststatus = 3; vim.cmd('vsplit') end, 22, 2)
step('global, other window current', function() vim.cmd('wincmd l') end, 22, 3)
step('global, no click', nop, 22, 70)
step('laststatus=0', function() vim.o.laststatus = 0; vim.cmd('only') end, 22, 2)
step('winbar', function() vim.o.laststatus = 2; vim.wo.winbar = 'w%4@v:lua.Hit@inbar%T plain' end, 0, 2)
step('winbar plain', nop, 0, 9)
step('winbar moved', function() vim.cmd('split | wincmd K | vsplit | wincmd L') end, function() local i = info(); return i.winrow - 1, i.wincol + 1 end)
step('winbar closes', function() vim.wo.winbar = '%4@v:lua.CloseIt@x' end, function() local i = info(); return i.winrow - 1, i.wincol - 1 end)
step('winbar off', function() log(windows()); vim.cmd('only'); vim.wo.winbar = '' end, 0, 2)
step('statuscolumn', function() vim.wo.statuscolumn = '%3@v:lua.Hit@%l %T|'; vim.fn.setline(1, { 'a', 'b', 'c' }) end, 1, 0)
step('statuscolumn unclickable', nop, 1, 4, 'right')
step('statuscolumn popup', nop, 1, 1, 'right')
step('statuscolumn rightleft', function() vim.wo.rightleft = true end, 1, 79)
step('statuscolumn narrower', function() vim.wo.rightleft = false; vim.wo.statuscolumn = '%2@v:lua.Hit@x' end, 0, 0)
step('statuscolumn gone', function() vim.wo.statuscolumn = ''; vim.wo.number = true end, 0, 0)
step('float', function()
  Float = vim.api.nvim_open_win(0, true, { relative = 'editor', row = 3, col = 5, width = 20, height = 4 })
  vim.wo.winbar = '%6@v:lua.Hit@float'; vim.wo.statuscolumn = ''
end, 3, 7)
step('float to split', function() vim.api.nvim_win_set_config(Float, { split = 'above', win = vim.fn.win_getid(1) }); vim.api.nvim_set_current_win(Float) end, 0, 1)
step('default tabline', function() vim.cmd('only'); vim.wo.winbar = ''; vim.cmd('tabnew | tabnew') end, 0, 1)
step('tab clicked', function() log(vim.fn.tabpagenr()) end, 0, 60)
step('behind the tabs', function() log(vim.fn.tabpagenr()) end, 0, 60, 'left', 'C')
step('close tab', function() log(vim.fn.tabpagenr()) end, 0, 79)
step('closed tab', function() log(vim.fn.tabpagenr(), windows()) end, 0, 1, 'middle')
step('custom tabline', function() log(windows()); vim.o.showtabline = 2; vim.cmd('tabnew'); vim.o.tabline = '%1Tone%2Ttwo%T-%1Xx%X%9@v:lua.Hit@fn%T%999Xc' end, 0, 1)
step('custom second', function() log(vim.fn.tabpagenr()) end, 0, 4)
step('custom function', function() log(vim.fn.tabpagenr()) end, 0, 9)
step('custom close one', nop, 0, 7)
step('custom close current', function() log(windows()); vim.cmd('tabnew') end, 0, 10)
step('custom empty', function() log(windows()) end, 0, 50)
step('narrow screen', function() vim.o.columns = 30 end, 0, 9)
step('wide screen', function() vim.o.columns = 100 end, 0, 9)
step('end', nop, 5, 5)

local index = 0
local function run()
  index = index + 1
  log('mode', vim.api.nvim_get_mode().mode, vim.v.errmsg); vim.v.errmsg = ''
  if not steps[index] then
    log('done')
    vim.fn.writefile(out, vim.env.OUT)
    vim.cmd('qa!')
  end
  steps[index]()
  vim.fn.writefile(out, vim.env.OUT)
  vim.defer_fn(run, 25)
end
vim.o.mousetime = 0
vim.defer_fn(run, 50)
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        script, out = pathlib.Path(home, "t.lua"), pathlib.Path(home, "out")
        script.write_text(SCRIPT)
        try:
            subprocess.run(
                [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
                env=editor_env(binary, home, OUT=str(out)),
                stdin=subprocess.DEVNULL,
                cwd=home,
                capture_output=True,
                timeout=60,
            )
        except subprocess.TimeoutExpired:
            pass
        # Error texts name the script by a shortened path.
        text = re.sub(r"\S*/t\.lua", "t.lua", out.read_text()) if out.exists() else ""
        lines = text.splitlines()
        if lines[-1:] != ["done"]:
            sys.exit(f"FAIL: {binary} stopped after {lines[-3:]}")
        return lines


ours, oracle = run(str(pathlib.Path(sys.argv[1]).resolve())), run(str(ORACLE))
wrong = [(a, b) for a, b in zip(ours, oracle) if a != b]
for a, b in wrong[:10]:
    print(f"rvim: {a}\nnvim: {b}")
if wrong or len(ours) != len(oracle):
    sys.exit(f"FAIL: {len(wrong)} lines differ, {len(ours)} lines against {len(oracle)}")
hits = sum(line.startswith("hit") for line in ours)
if hits < 20:
    sys.exit(f"FAIL: only {hits} clicks reached a function")
print(f"PASS: {len(ours)} lines, {hits} function clicks")

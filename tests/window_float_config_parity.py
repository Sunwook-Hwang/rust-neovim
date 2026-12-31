#!/usr/bin/env python3
"""The configuration of a window acts as in nvim 0.12.6.

Covers nvim_open_win(), nvim_win_set_config(), nvim_win_get_config(), nvim_win_close(), :fclose and
the resize commands on floats: the error of every bad key, and that a refused change leaves the
window as it was; titles and footers as text and as chunks with several highlights, set, kept,
replaced and dropped by border "none"; every border form; 'winborder'; anchors, zindex, relative
places; float to split and back; and what the screen shows, with its highlights. A second editor
with a multigrid UI covers external windows, the place events, and the mouse on the grid of a float.

Usage: window_float_config_parity.py RVIM
"""
import json
import pathlib
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim
from embed_input_flush_parity import EmbedSession

ORACLE = pinned_nvim()

COMMON = r"""
local fn, api, cmd = vim.fn, vim.api, vim.cmd
local out = io.open(vim.env.OUT, 'w')
local function say(...)
  local t = {}
  for i = 1, select('#', ...) do
    local v = select(i, ...)
    t[i] = type(v) == 'string' and v or vim.inspect(v, { newline = ' ', indent = '' })
  end
  out:write((table.concat(t, ' '):gsub('%S*t%.lua:%d+: ', ''):gsub('\n', '\\n')), '\n')
end
vim.o.lines, vim.o.columns = 24, 80
vim.opt.shortmess:append 'I'
api.nvim_buf_set_lines(0, 0, -1, true, fn.map(fn.range(1, 40), '"line " .. v:val .. " of the text below"'))
api.nvim_set_hl(0, 'One', { fg = 0x112233, bold = true })
api.nvim_set_hl(0, 'Two', { bg = 0x445566, italic = true })
local buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buf, 0, -1, true, { 'first line', 'second' })
local function open(config, enter)
  local ok, win = pcall(api.nvim_open_win, buf, enter or false, config)
  if not ok then say('open', config, 'E', win) return end
  return win
end
local function base(more)
  return vim.tbl_extend('force', { relative = 'editor', row = 3, col = 5, width = 12, height = 3 }, more or {})
end
local function get(name, win) say(name, api.nvim_win_get_config(win), api.nvim_win_get_position(win)) end
local function set(win, config)
  local ok, wrong = pcall(api.nvim_win_set_config, win, config)
  say('set', config, ok and 'ok' or wrong)
end
-- The screen, with the highlight of each run of cells.
local function screen(name)
  cmd 'redraw!'
  for row = 0, vim.o.lines - 1 do
    local parts, last = {}, nil
    for col = 0, vim.o.columns - 1 do
      local cell = api.nvim__inspect_cell(1, row, col)
      local hl = vim.inspect(cell[2], { newline = '', indent = '' })
      if hl ~= last then parts[#parts + 1], last = '<' .. hl .. '>', hl end
      parts[#parts + 1] = cell[1]
    end
    say(name, row, (table.concat(parts):gsub('%s+$', '')))
  end
end
"""

ERRORS = r"""
local bad = {
  { relative = 'nowhere' }, { relative = 'editor' }, { relative = 'editor', row = 1 }, { row = 1 }, { col = 1 },
  { bufpos = { 1, 1 } }, { relative = 'win', bufpos = { 1 } }, { relative = 'win', bufpos = { 'a', 1 } },
  { anchor = 'XX' }, { anchor = '' }, { width = 0 }, { height = -1 }, { width = 'a' }, { external = true },
  { external = true, relative = 'editor', row = 1, col = 1 }, { split = 'left', vertical = true },
  { split = 'up' }, { split = 'left' }, { vertical = true }, { win = 99999 }, { relative = 'win', win = 99999, row = 1, col = 1 },
  { zindex = 0 }, { zindex = -4 }, { split = 'left', zindex = 3 }, { title = {} }, { title = 3 }, { title = '' },
  { title = { { 'a', 'One', 3 } } }, { title = { {} } }, { title = { { 1 } } }, { title = { 'a' } }, { title = { { 'a', {} } } },
  { title = { { 'a', { 'One', false } } } }, { title_pos = 'left' }, { title = 'a', title_pos = 'middle' },
  { title = 'x', split = 'left' }, { footer = 'x', split = 'left' }, { footer = {} }, { footer = false }, { footer_pos = 'left' },
  { footer = 'a', footer_pos = 'Left' }, { border = 'thick' }, { border = {} }, { border = { 'a', 'b', 'c' } },
  { border = { 'ab' } }, { border = { 1 } }, { border = { {} } }, { border = { { 1 } } }, { border = { { 'a', 'b', 'c' } } },
  { border = { { 'a', {} } } }, { border = { '', '-', '', '|', '', '-', '', '|' } }, { border = 'single', split = 'left' }, { border = 3 },
  { style = 'big' }, { style = 3 }, { noautocmd = 3 }, { noautocmd = true }, { hide = 3 }, { focusable = 'x' }, { nokey = 1 },
  { _cmdline_offset = 'x' }, { fixed = 2 },
}
local split = api.nvim_get_current_win()
local float = open(base { title = { { 'T', 'One' }, { 'x', { 'One', 'Two' } } }, footer = 'foot', border = 'single', zindex = 60 })
for _, config in ipairs(bad) do
  local win = open(vim.tbl_extend('keep', vim.deepcopy(config), config.split and {} or base()))
  if win then get('opened', win) api.nvim_win_close(win, true) end
  for _, target in ipairs { float, split } do set(target, vim.deepcopy(config)) get('after', target) end
end
set(float, { relative = 'win', win = float, row = 1, col = 1 })
say(pcall(api.nvim_win_get_config, 4242)) say(pcall(api.nvim_win_set_config, 4242, {})) say(pcall(api.nvim_win_close, 4242, true))
say(pcall(api.nvim_open_win, 4242, false, base()))
for _, value in ipairs { 'thick', 'single,', '+,-,+,|,+,-,+,|', '+,-,+,|,+,-,+', '+,-,+,|,,-,+,|', 'ab,-,+,|,+,-,+,|', ',-,+,|,+,-,+,|', 'bold', '' } do
  say(value, pcall(function() vim.o.winborder = value end)) say(value, pcall(function() vim.o.pumborder = value end))
  local win = open(base()) if win then get('winborder', win) api.nvim_win_close(win, true) end
end
"""

CHANGES = r"""
local titles = {
  'plain', '', { { 'one', 'One' } }, { { 'a' }, { 'b', 'Two' }, { 'c', { 'One', 'Two' } }, { '', 'One' } }, { { 'tab\tand \1', { 'One' } } },
  '日本語', { { '日本', 'One' }, { 'é', 'Two' } }, 'a title that is much longer than its window', { { 'much longer', 'One' }, { ' than the window', 'Two' } },
  { { 'h', 0 }, { 'i', { 'One', 'Two', 'One' } } }, 'nul\0after',
}
local float = open(base { border = 'single' })
for _, title in ipairs(titles) do
  for _, pos in ipairs { 'left', 'center', 'right' } do
    set(float, { title = title, title_pos = pos }) set(float, { footer = title, footer_pos = pos })
    get('titled', float) screen 'titled'
  end
  set(float, { title = title }) get('position kept', float)
end
set(float, { border = 'none' }) get('no border', float) set(float, { border = 'double' }) get('border again', float)
set(float, { title = 'back' }) get('title again', float) screen 'again'
for _, border in ipairs { 'none', 'single', 'double', 'rounded', 'solid', 'shadow', 'bold', '', { '+' }, { 'a', 'b' }, { 'a', 'b', 'c', 'd' },
  { '╔', '═', '╗', '║', '╝', '═', '╚', '║' }, { { 'a', 'One' }, { 'b', 'Two' } }, { '', '', '', '|', '', '', '', '|' }, { '', '-', '', '', '', '-', '', '' }, { '' } } do
  set(float, { border = border }) get('border', float) screen 'border'
  set(float, { title = 'T', footer = 'F' }) screen 'border and texts'
end
vim.wo[float].winhighlight = 'FloatBorder:One,FloatTitle:Two' set(float, { border = 'single', title = 'hl' }) screen 'winhighlight'
vim.wo[float].winblend = 30 screen 'winblend' vim.wo[float].winblend = 0
for _, anchor in ipairs { 'NW', 'ne', 'Sw', 'SE' } do
  for _, place in ipairs { { 0, 0 }, { 10, 30 }, { 23.5, 79.9 }, { -2, -3 } } do
    set(float, { relative = 'editor', anchor = anchor, row = place[1], col = place[2] }) get('anchor', float) screen 'anchor'
  end
end
set(float, base { fixed = true, row = 22, col = 75 }) screen 'fixed'
for _, relative in ipairs { 'win', 'cursor', 'mouse', 'tabline', 'laststatus' } do
  set(float, { relative = relative, row = 1, col = 2, anchor = 'NW' }) get(relative, float) screen(relative)
end
set(float, { relative = 'win', bufpos = { 0, 0 } }) get('bufpos', float) set(float, { relative = 'win', bufpos = { -1, 4 }, row = 1, col = 1 }) get('no bufpos', float)
set(float, { relative = 'win', bufpos = { 90, 1 }, anchor = 'SW' }) get('bufpos behind the end', float) screen 'bufpos'
local other = open { relative = 'win', win = float, row = 1, col = 1, width = 6, height = 1, zindex = 40, border = 'rounded', title = 'child' }
get('child', other) screen 'child below' set(other, { zindex = 90 }) screen 'child above'
set(float, base { row = 8 }) screen 'parent moved' set(other, { hide = true }) screen 'hidden' get('hidden', other) set(other, { hide = false }) screen 'shown'
api.nvim_win_set_width(float, 20) api.nvim_win_set_height(float, 5) get('resized', float)
api.nvim_win_call(float, function() cmd 'resize +2' cmd 'vertical resize -4' end) get('resize command', float)
set(float, { style = 'minimal' }) get('minimal', float) say(vim.wo[float].signcolumn, vim.wo[float].fillchars) set(float, { style = '' }) get('style', float)
set(float, { focusable = false }) get('focusable', float) set(float, { mouse = true }) get('mouse', float)
vim.wo[float].statusline = 'STATUS' vim.o.laststatus = 2 screen 'statusline' vim.wo[float].statusline = '' screen 'no statusline'
-- To a split and back.
set(float, { split = 'right', win = 0 }) get('split', float) screen 'split' set(float, { width = 30 }) get('split width', float)
set(float, { split = 'above', win = 0 }) get('above', float) set(float, base { title = 'again', border = 'single' }) get('float', float) screen 'float again'
api.nvim_win_call(float, function() cmd 'wincmd J' end) get('wincmd J', float)
set(float, base { title = 'third' }) get('no border, but a title', float)
local split = open { split = 'left', win = 0, width = 9, style = 'minimal' } get('opened as split', split)
set(split, base { width = 7 }) get('split to float', split)
cmd 'tabnew' set(float, { relative = 'win', win = 0, row = 1, col = 1 }) get('other tab page', float) cmd 'tabclose!'
"""

CLOSES = r"""
local function floats()
  local t = {}
  for _, win in ipairs(api.nvim_list_wins()) do
    local config = api.nvim_win_get_config(win)
    if config.relative ~= '' then t[#t + 1] = { config.zindex, config.title and config.title[1][1] } end
  end
  return t
end
for round = 1, 3 do
  for i = 1, 6 do open(base { row = i, zindex = 40 + (i * 7) % 10, border = 'single', title = { { 'n' .. i, 'One' } }, footer = 'f' }) end
  say('open', floats()) cmd 'fclose' say('fclose', floats()) cmd '2fclose' say('2fclose', floats()) cmd 'fclose!' say('fclose!', floats())
end
say(pcall(cmd, 'fclose'))
-- A window that is closed, or changed, while its configuration is set.
for _, event in ipairs { 'WinNew', 'WinEnter', 'BufEnter', 'WinLeave' } do
  for _, act in ipairs { 'close', 'set' } do
    local id = api.nvim_create_autocmd(event, { callback = function()
      for _, win in ipairs(api.nvim_list_wins()) do
        if api.nvim_win_get_config(win).relative ~= '' then
          if act == 'close' then pcall(api.nvim_win_close, win, true) else api.nvim_win_set_config(win, { title = 'changed', border = 'bold' }) end
        end
      end
    end })
    local win = open(base { title = 'mine', border = 'single' }, true) if win and api.nvim_win_is_valid(win) then get(event .. act, win) end
    local ok, wrong = pcall(function() cmd 'tabnew' cmd 'tabclose' end) say(ok, wrong)
    api.nvim_del_autocmd(id) cmd 'fclose!' say('left', floats())
  end
end
-- Many windows in the place of closed ones: nothing of the old configuration shows.
for i = 1, 300 do
  local win = open(i % 3 == 0 and base() or base { title = { { 'a' .. i, { 'One', 'Two' } } }, footer = 'b' .. i, border = { '+', '-' } })
  if i % 5 == 0 then set(win, { title = 'again' .. i, border = 'single' }) set(win, { footer = 7 }) end
  if i % 50 < 3 then get('reused', win) end
  if i % 7 == 0 then api.nvim_win_set_config(win, { split = 'below', win = 0 }) end
  api.nvim_win_close(win, true)
end
local info = open(base { title = 'w', border = 'single' })
cmd 'only' say('only', floats(), #api.nvim_list_wins())
"""

GRIDS = r"""
local fn, api = vim.fn, vim.api
local buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buf, 0, -1, true, { 'first line', 'second', 'third' })
local float = { relative = 'editor', row = 3, col = 5, width = 12, height = 3, border = 'single', title = 'T' }
_G.wins = {}
_G.wins[1] = api.nvim_open_win(buf, false, float)
float.mouse, float.row, float.zindex = false, 12, 70
_G.wins[2] = api.nvim_open_win(buf, false, float)
_G.wins[3] = api.nvim_open_win(buf, false, { external = true, width = 9, height = 2 })
"""

FLOAT_TOPLINE = r"""
local b10 = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(b10, 0, -1, true, fn.map(fn.range(1, 10), '"row " .. v:val'))
api.nvim_set_current_buf(b10)
local cfg = { relative = 'editor', row = 1, col = 1, width = 40, height = 20 }
local function report(tag, ls, w)
  local info = fn.getwininfo(w)[1]
  say(tag, ls, info.topline, info.height)
end
for _, ls in ipairs { 1, 2, 3 } do
  vim.o.laststatus = ls
  vim.wo[0].statusline = ''
  api.nvim_win_set_cursor(0, { 5, 0 })
  local w1 = api.nvim_open_win(0, true, cfg)
  report('open', ls, w1)
  api.nvim_win_close(w1, true)

  cmd 'split'
  api.nvim_win_set_cursor(0, { 5, 0 })
  local w2 = api.nvim_get_current_win()
  api.nvim_win_set_config(w2, cfg)
  report('split_to_float', ls, w2)
  api.nvim_win_close(w2, true)

  cmd 'split'
  api.nvim_win_set_cursor(0, { 5, 0 })
  local w3 = api.nvim_get_current_win()
  vim.wo[w3].statusline = 'CUSTOM'
  api.nvim_win_set_config(w3, cfg)
  report('split_own_stl', ls, w3)
  api.nvim_win_close(w3, true)

  vim.wo[0].statusline = 'CUSTOM'
  api.nvim_win_set_cursor(0, { 5, 0 })
  local w4 = api.nvim_open_win(0, true, cfg)
  report('open_from_own_stl', ls, w4)
  api.nvim_win_close(w4, true)
  vim.wo[0].statusline = ''
end
"""


def run(binary, steps):
    with tempfile.TemporaryDirectory(prefix="rvim-float-config-") as directory:
        home = pathlib.Path(directory).resolve()
        script, out = home / "t.lua", home / "out"
        body = f"local ok, wrong = xpcall(function() {steps} end, debug.traceback)"
        script.write_text(f"{COMMON}{body}\nif not ok then say('error in the test', wrong) end\nout:close() cmd 'qa!'\n")
        try:
            result = subprocess.run(
                [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
                env=editor_env(binary, str(home), OUT=str(out)),
                stdin=subprocess.DEVNULL,
                cwd=home,
                capture_output=True,
                timeout=240,
            )
        except subprocess.TimeoutExpired as error:
            sys.exit(f"FAIL: {binary} did not end: {error.stderr}")
        if result.returncode or not out.exists():
            sys.exit(f"FAIL: {binary} ended with {result.returncode} {result.stderr[-300:]}")
        return out.read_text(errors="replace").splitlines()


def grids(binary):
    """What a multigrid UI is told of floats, and where a click on their grids goes."""
    with tempfile.TemporaryDirectory(prefix="rvim-float-grids-") as directory:
        command = [binary, "--embed", "--clean", "-n", "-i", "NONE"]
        editor = EmbedSession(command, editor_env(binary, directory), capture_redraw=True)
        lines = []
        lua = lambda code: editor.request("nvim_exec_lua", [code, []])
        def step(name, code):
            lines.append(f"{name}: {json.dumps(lua(code), default=str, sort_keys=True)}")
            editor.request("nvim_command", ["redraw"])
            for event in editor.redraw_events:
                if event[0] in ("win_float_pos", "win_external_pos", "win_hide", "win_close"):
                    lines.extend(f"{name}: {json.dumps([event[0], call], default=str, sort_keys=True)}" for call in event[1:])
            editor.redraw_events.clear()
        try:
            options = {"rgb": True, "ext_linegrid": True, "ext_multigrid": True}
            editor.request("nvim_ui_attach", [80, 24, options])
            step("open", GRIDS + " return _G.wins")
            configs = "return vim.tbl_map(vim.api.nvim_win_get_config, _G.wins)"
            step("configs", configs)
            step("move", "vim.api.nvim_win_set_config(_G.wins[1], { relative = 'win', win = 0, row = 6, col = 7, anchor = 'SE', zindex = 80 })")
            step("inside", "vim.api.nvim_win_set_config(_G.wins[3], { relative = 'editor', row = 1, col = 40 })")
            step("outside", "vim.api.nvim_win_set_config(_G.wins[2], { external = true })")
            step("errors", "return { select(2, pcall(vim.api.nvim_win_set_config, _G.wins[2], { external = true, win = 0 })), select(2, pcall(vim.api.nvim_win_set_config, 0, { external = true })) }")
            step("back", "vim.api.nvim_win_set_config(_G.wins[2], { relative = 'editor', row = 12, col = 5, mouse = false })")
            step("configs", configs)
            for grid in range(2, 7):
                editor.request("nvim_input_mouse", ["left", "press", "", grid, 2, 3])
                step(f"click {grid}", "return { vim.fn.getmousepos(), vim.fn.win_id2win(vim.api.nvim_get_current_win()), vim.fn.getcurpos() }")
                editor.request("nvim_input_mouse", ["left", "release", "", grid, 2, 3])
            step("resize", "return vim.api.nvim_win_get_config(_G.wins[1])")
            editor.request("nvim_ui_try_resize_grid", [4, 22, 6])
            step("grid resized", configs)
            step("hide", "vim.api.nvim_win_set_config(_G.wins[1], { hide = true })")
            step("close", "vim.cmd('fclose!') return #vim.api.nvim_list_wins()")
        finally:
            editor.close()
        return lines


binary = str(pathlib.Path(sys.argv[1]).resolve())
total = 0
for name, act in (
    ("errors", lambda editor: run(editor, ERRORS)),
    ("changes", lambda editor: run(editor, CHANGES)),
    ("closes", lambda editor: run(editor, CLOSES)),
    ("float_topline", lambda editor: run(editor, FLOAT_TOPLINE)),
    ("grids", grids),
):
    ours, oracle = act(binary), act(str(ORACLE))
    if "-v" in sys.argv:
        print("\n".join(oracle))
    wrong = [(a, b) for a, b in zip(ours, oracle) if a != b]
    for a, b in wrong[:6]:
        print(f"rvim: {a[:600]}\nnvim: {b[:600]}")
    if wrong or len(ours) != len(oracle):
        sys.exit(f"FAIL: {name}: {len(wrong)} lines differ, {len(ours)} lines against {len(oracle)}")
    if any(line.startswith("error in the test") for line in ours):
        sys.exit(f"FAIL: {name}: {ours[-1]}")
    total += len(ours)
print(f"PASS: {total} lines")

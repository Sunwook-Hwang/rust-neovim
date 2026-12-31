#!/usr/bin/env python3
"""A highlight goes on behind a character that is shown as other text, as in nvim (#601).

An unprintable or zero-width character is shown as `<200b>` or `^A`. The plain text behind it was drawn
with the highlight that was in use before the extmarks of that character were looked at, so an extmark
that began there was lost for the rest of its length. 'concealcursor' only decided whether the cursor
line was drawn that way too.

Lines that begin with, or hold, a zero-width, combining, double-width, control, invalid or TAB character
are drawn with extmarks that begin at, before and behind it, in every 'concealcursor' and
'conceallevel', with and without 'cursorline', 'list' and 'wrap', with the cursor on the line and off
it, in Normal, Visual, Insert and Command-line mode, and with the buffer in two windows, of which one is
not the current one. The text, highlight and cursor place of every
screen cell must be the same in both editors.
"""
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, oracle_path  # noqa: E402

SCRIPT = r"""
local out = {}
vim.o.lines, vim.o.columns, vim.o.laststatus, vim.o.ruler, vim.o.showcmd = 6, 24, 0, false, false
vim.o.showmode, vim.o.more, vim.o.timeout = false, false, false
local api, ns = vim.api, vim.api.nvim_create_namespace('a')
local specials = {
  zwsp = '\u{200b}', zwj = '\u{200d}', bom = '\u{feff}', combining = '\u{301}', wide = '漢',
  emoji = '\u{1f600}', control = '\1', invalid = '\xff', tab = '\t', nbsp = '\u{a0}', plain = 'a',
  shy = '\u{ad}', wide_mark = '漢\u{301}',
}
local names = vim.tbl_keys(specials)
table.sort(names)
local shapes = {
  { 'first', '%sb xyz abc' }, { 'second', 'a%sb xyz abc' }, { 'middle', 'ab cd%sb xyz abc' },
  { 'twice', '%s%sb xyz abc' }, { 'wraps', 'abcdefghijklmnopqrst%sb xyz abc' },
}

local seen = {}
local function group(attr)
  local key = vim.inspect(attr, { newline = '', indent = '' })
  if attr == nil or next(attr) == nil then return '.' end
  if not seen[key] then
    local s = {}
    for _, k in ipairs({ 'foreground', 'background', 'reverse', 'bold', 'underline', 'special' }) do
      if attr[k] ~= nil then s[#s + 1] = k:sub(1, 2) .. tostring(attr[k]) end
    end
    seen[key] = '<' .. table.concat(s, ',') .. '>'
  end
  return seen[key]
end

local function screen()
  vim.cmd('redraw!')
  local rows = {}
  for r = 0, 3 do
    local row, last = {}, nil
    for c = 0, vim.o.columns - 1 do
      local cell = api.nvim__inspect_cell(1, r, c)
      local g = group(cell[2])
      if g ~= last then row[#row + 1] = g end
      last = g
      row[#row + 1] = cell[1]
    end
    rows[#rows + 1] = table.concat(row)
  end
  return table.concat(rows, '|') .. ' at ' .. vim.fn.winline() .. ',' .. vim.fn.wincol()
end

local label
local function add(what) out[#out + 1] = label .. ' ' .. what .. ': ' .. screen() end
_G.add = add
local function keys(k) api.nvim_feedkeys(api.nvim_replace_termcodes(k, true, false, true), 'xn', false) end

vim.cmd('hi A guibg=Red | hi B gui=underline | hi C guifg=Blue | hi CursorLine guibg=Gray')
vim.o.termguicolors = true

local function marks(kind, first, stop, line)
  api.nvim_buf_clear_namespace(0, ns, 0, -1)
  vim.fn.clearmatches()
  local function mark(from, to, opts)
    api.nvim_buf_set_extmark(0, ns, 0, from, vim.tbl_extend('force', { end_row = 0, end_col = to }, opts))
  end
  if kind == 'line' then mark(0, #line, { hl_group = 'A' })
  elseif kind == 'from it' then mark(first, #line - 3, { hl_group = 'A' })
  elseif kind == 'behind it' then mark(stop, #line - 2, { hl_group = 'A' })
  elseif kind == 'up to it' then mark(0, stop, { hl_group = 'A' })
  elseif kind == 'only it' then mark(first, stop, { hl_group = 'A' })
  elseif kind == 'two' then
    mark(0, #line - 1, { hl_group = 'A' })
    mark(first, #line - 4, { hl_group = 'B', priority = 5000 })
  elseif kind == 'conceal it' then
    mark(first, stop, { hl_group = 'B', conceal = 'x' })
    mark(0, #line - 1, { hl_group = 'A' })
  elseif kind == 'hide it' then
    mark(first, stop, { hl_group = 'B', conceal = '' })
    mark(first, #line - 1, { hl_group = 'A' })
  elseif kind == 'inline' then
    mark(first, #line - 1, { hl_group = 'A' })
    api.nvim_buf_set_extmark(0, ns, 0, stop, { virt_text = { { 'VT', 'C' } }, virt_text_pos = 'inline' })
  elseif kind == 'line hl' then
    mark(first, #line - 1, { hl_group = 'B', line_hl_group = 'A' })
  elseif kind == 'match' then
    vim.fn.matchadd('C', 'b xyz')
    mark(first, #line - 1, { hl_group = 'A' })
  end
end
local kinds = { 'line', 'from it', 'behind it', 'up to it', 'only it', 'two', 'conceal it', 'hide it',
  'inline', 'line hl', 'match' }
local looks = {}
for _, cc in ipairs({ '', 'n', 'v', 'i', 'c', 'nvic' }) do
  for _, cole in ipairs({ 0, 1, 2, 3 }) do
    for _, extra in ipairs({ 'nocul nolist wrap', 'cul nolist wrap', 'nocul list nowrap' }) do
      looks[#looks + 1] = { cc, cole, extra }
    end
  end
end

local n = 0
for _, name in ipairs(names) do
  local s = specials[name]
  for _, shape in ipairs(shapes) do
    local at = shape[2]:find('%', 1, true) - 1
    local line = shape[2]:gsub('%%s', function() return s end)
    api.nvim_buf_set_lines(0, 0, -1, false, { line, 'other line' })
    for _, kind in ipairs(kinds) do
      marks(kind, at, at + #s, line)
      -- every look with the shape the finding is about, a rotating few with the others
      local step = shape[1] == 'first' and (kind == 'line' or kind == 'from it') and 1 or 7
      n = n + 1
      for i = 1 + (step == 1 and 0 or n % step), #looks, step do
        local cc, cole, extra = unpack(looks[i])
        vim.cmd('setl ' .. extra .. ' cole=' .. cole)
        vim.wo.concealcursor = cc
        label = table.concat({ name, shape[1], kind, 'cocu=' .. cc, 'cole=' .. cole, extra }, ' ')
        api.nvim_win_set_cursor(0, { 2, 0 })
        add('cursor off')
        api.nvim_win_set_cursor(0, { 1, 0 })
        add('cursor on')
        api.nvim_win_set_cursor(0, { 1, #line - 2 })
        add('cursor at end')
        for row = 1, 2 do
          api.nvim_win_set_cursor(0, { row, 0 })
          vim.cmd('split')
          add('in two windows, cursor line ' .. row)
          vim.cmd('wincmd p')
          add('the other one active, cursor line ' .. row)
          vim.cmd('wincmd p | close')
        end
        api.nvim_win_set_cursor(0, { 1, #line - 2 })
        if step == 1 then
          vim.cmd('normal! 0v')
          add('visual')
          vim.cmd('normal! \27')
          keys('i<Cmd>lua add("insert")<CR><Esc>')
          keys(':<Cmd>lua add("command line")<CR><Esc>')
        end
      end
    end
  end
end
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(run, (rvim, str(oracle_path())))
    assert len(got) == len(want) > 5000, (len(got), len(want))
    failures = 0
    for ours, theirs in zip(got, want):
        if ours != theirs:
            failures += 1
            if failures <= 20:
                print(f"FAIL rvim {ours}\n     nvim {theirs}")
    print(f"decoration behind special characters: {len(want)} screens, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())

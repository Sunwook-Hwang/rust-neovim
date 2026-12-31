#!/usr/bin/env python3
"""Nothing drawn for a window reaches past its width, whatever its columns and virtual text need.

A window one to six cells wide holds less than its sign, fold, number or status column, so the
column alone fills it and overlay virtual text starts to the right of it. The row was then drawn
with more cells than the window has, and mirroring it for 'rightleft' aborted the editor. The
second part shrinks 'columns' step by step below what the columns of the windows need.

nvim has the same error and only does not notice: it writes in front of its line buffer (and dies of
it now and then), and puts the extra cells over the neighbour window until that is drawn again. So
where an overlay starts past the edge of the window nvim draws the case without it, which must look
the same, and that the neighbour keeps its cells is asked of rvim alone.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api = vim.api
local ns = api.nvim_create_namespace('t')
local out, spilled = {}, {}
vim.o.columns, vim.o.lines = 40, 14
vim.o.laststatus, vim.o.ruler, vim.o.showcmd = 0, false, false
vim.o.winminwidth = 0
vim.cmd('hi A guibg=#112233 ctermbg=4 | hi B guifg=#445566 ctermfg=2 | hi S guifg=#778899 ctermfg=3')

local attrs, count = {}, 0
local function attr(hl)
  local key = vim.inspect(hl, { newline = '', indent = '' })
  if not attrs[key] then
    count = count + 1
    attrs[key] = count
  end
  return attrs[key]
end
local function area(grid, top, left, height, width)
  local rows = {}
  for row = top, top + height - 1 do
    local chars, hls = {}, {}
    for col = left, left + width - 1 do
      local cell = api.nvim__inspect_cell(grid, row, col)
      if not cell[1] then break end
      chars[#chars + 1] = cell[1] == '' and '~' or cell[1]
      hls[#hls + 1] = attr(cell[2])
    end
    rows[#rows + 1] = table.concat(chars) .. '\1' .. table.concat(hls, ',')
  end
  return table.concat(rows, '\2')
end
local function add(label, what)
  out[#out + 1] = label .. '\t' .. what
end

local texts = {
  { 'ascii', 'ab 43 x beta' }, { 'wide', '漢字かな a漢' }, { 'zero', 'a\u{200b}b\u{0301}\u{200d}c d' },
  { 'tab', '\tx\ty' }, { 'empty', '' },
}
local columns = {
  { 'none', '' }, { 'sign', 'scl=yes' }, { 'signs', 'scl=yes:3' }, { 'auto', 'scl=auto' },
  { 'autonumber', 'nu nuw=2 scl=auto' }, { 'number', 'nu' },
  { 'numbers', 'nu rnu nuw=8' }, { 'signnumber', 'nu scl=number' }, { 'fold', 'fdc=4' },
  { 'all', 'nu fdc=2 scl=yes:2' }, { 'status', [[stc=%s%l\ ]] }, { 'statuswide', [[stc=漢字%C%s漢]] },
}
local places = { 'overlay', 'inline', 'eol', 'eol_right_align', 'right_align', 'win_col', 'lines', 'none' }
local virts = { { 'in\tq', 'VT' }, { '漢字', '漢' }, { 'a\u{200b}b', 'e\u{0301}' } }

local function decorate(place, virt, line)
  api.nvim_buf_set_extmark(0, ns, 0, 0, { sign_text = '漢', sign_hl_group = 'S', number_hl_group = 'B' })
  if place == 'none' then return end
  local chunks = { { virt[1], 'A' }, { virt[2], 'B' } }
  for _, at in ipairs({ 0, 1, #line - 2, #line }) do
    at = math.max(math.min(at, #line), 0)
    local mark = { virt_text = chunks }
    if place == 'lines' then
      mark = { virt_lines = { chunks }, virt_lines_leftcol = at == 1 }
    elseif place == 'win_col' then
      mark.virt_text_win_col = at
    else
      mark.virt_text_pos = place
    end
    api.nvim_buf_set_extmark(0, ns, 0, at, mark)
  end
end

local is_nvim = vim.env.ORACLE ~= nil
local function cases(kind, grid, width, look, beside)
  local n = 0
  for _, column in ipairs(columns) do
    vim.cmd('setl nonu nornu nuw=4 scl=no fdc=0 stc= ' .. column[2])
    for _, rl in ipairs({ 'norl', 'rl' }) do
      for _, wrap in ipairs({ 'wrap', 'nowrap' }) do
        vim.cmd('setl ' .. rl .. ' ' .. wrap)
        for t, text in ipairs(texts) do
          api.nvim_buf_set_lines(0, 0, -1, false, { text[2], 'z' })
          for p, place in ipairs(places) do
            n = n + 1
            local v = n % #virts + 1
            vim.cmd('setl ' .. (math.floor(n / 8) % 2 == 0 and 'cul' or 'nocul') .. (math.floor(n / 24) % 2 == 0 and ' list' or ' nolist'))
            for _, at in ipairs({ 0, #text[2] }) do
              -- the sign comes when the window has scrolled: an automatic sign column is new then
              api.nvim_buf_clear_namespace(0, ns, 0, -1)
              api.nvim_win_set_cursor(0, { 1, at })
              vim.cmd('redraw')
              local label = table.concat({ kind, 'width ' .. width, column[1], rl, wrap, text[1], place,
                'virt ' .. v, 'cursor ' .. at }, ' ')
              local before = beside()
              local behind = false
              if is_nvim and place == 'overlay' then
                decorate('none')
                vim.cmd('redraw')
                -- 'textoff' counts the whole fold column, of which the window shows what fits
                local fold = tonumber(vim.wo.foldcolumn)
                behind = vim.fn.getwininfo(api.nvim_get_current_win())[1].textoff - fold
                  + math.min(fold, width - 1) >= width
                if not behind then
                  api.nvim_buf_clear_namespace(0, ns, 0, -1)
                  vim.cmd('redraw')
                end
              end
              if not behind then decorate(place, virts[v], text[2]) end
              vim.cmd('redraw')
              if not is_nvim and beside() ~= before then
                spilled[#spilled + 1] = 'SPILL ' .. label
              end
              vim.cmd('redraw!')
              add(label, look())
            end
          end
        end
      end
    end
  end
end

local main = api.nvim_get_current_win()
for width = 1, 6 do for _, height in ipairs({ 1, 4 }) do
  local win = api.nvim_open_win(api.nvim_create_buf(true, true), true,
    { relative = 'editor', row = 2, col = 10, width = width, height = height })
  vim.cmd('redraw')
  local grid
  for g = 2, 60 do
    local ok, cell = pcall(api.nvim__inspect_cell, g, height - 1, width - 1)
    if ok and cell[1] then grid = g end
  end
  cases('float ' .. height, grid, width, function() return area(grid, 0, 0, height, width) end,
    function() end)
  api.nvim_win_close(win, true)
end end
for width = 1, 6 do for _, height in ipairs({ 1, 4 }) do
  vim.cmd('topleft new | resize ' .. height .. ' | topleft vnew | vert resize ' .. width)
  cases('split ' .. height, 1, width, function() return area(1, 0, 0, height + 1, 12) end,
    function() return area(1, 0, width, height, 12) end)
  vim.cmd('bwipe! | only!')
end end

-- 'columns' smaller and smaller, the columns of the windows as wide as they were
for _, rl in ipairs({ 'norl', 'rl' }) do
  for _, column in ipairs(columns) do
    for _, place in ipairs(places) do
      vim.cmd('silent! only! | enew! | set columns=40 | setl ' .. rl .. ' wrap ' .. column[2])
      local line = 'ab漢 43 x beta gamma\u{200b}delta漢'
      api.nvim_buf_set_lines(0, 0, -1, false, { line, 'z' })
      local compared = not (rl == 'rl' and place == 'overlay')
      decorate((compared or not is_nvim) and place or 'none', virts[1], line)
      vim.cmd('vsplit | vsplit | split')
      for _, wide in ipairs({ 40, 33, 27, 20, 14, 12, 13, 25, 40 }) do
        vim.o.columns = wide
        vim.cmd('redraw')
        add(table.concat({ 'columns ' .. wide, rl, column[1], place }, ' '), compared and area(1, 0, 0, 12, wide) or 'drawn')
      end
    end
  end
end
local names = {}
for key, id in pairs(attrs) do names[id] = 'attr ' .. id .. '\t' .. key end
vim.list_extend(out, names)
vim.list_extend(out, spilled)
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""


def run(binary: str, **extra: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out"), **extra), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with ThreadPoolExecutor(2) as pool:
        ours = pool.submit(run, rvim)
        want = pool.submit(run, str(oracle_path()), ORACLE="1").result()
        got = ours.result()
    spilled = [line for line in got if line.startswith("SPILL")]
    got = got[: len(got) - len(spilled)]
    assert len(got) == len(want) > 50000, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours_line, theirs in wrong[:10]:
        print(f"FAIL rvim {ours_line!r}\n     nvim {theirs!r}")
    print(*spilled[:10], sep="\n", end="\n" if spilled else "")
    print(f"narrow windows: {len(want)} screens, {len(wrong)} differ, {len(spilled)} spill")
    return bool(wrong or spilled)


if __name__ == "__main__":
    sys.exit(main())

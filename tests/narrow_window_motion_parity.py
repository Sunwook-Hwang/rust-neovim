#!/usr/bin/env python3
"""Columns, motions, scrolling and clicks in windows 1 to 6 cells wide are those of nvim 0.12.6.

The number and sign columns can leave a wrapped row no text columns. With 'breakindent' or
'showbreak' every character then adds as many indents as the column before it, so a short line
passes the largest column number and the column wraps around. nvim shows these columns in
virtcol(), the cursor and the rows it draws. rvim added them with a checked `+`: a build with
overflow checks aborted in the middle of a redraw.

Where the continuation rows have exactly no text cells, scrolling back with 'smoothscroll' never
ends in nvim. Those cases run in rvim alone, which has to come out of them.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _nvim_oracle import wrong_rows

PARTS = 3
SCRIPT = r"""
local fn, api = vim.fn, vim.api
vim.g.clipboard = { name = 'fake', copy = { ['+'] = function() end, ['*'] = function() end },
  paste = { ['+'] = function() return {} end, ['*'] = function() return {} end }, cache_enabled = 0 }
local texts = {
  { '  ab cd-ef\tgh 넓은 글자 i', 'word 0123456789012345678 tail x', '\ta\tb c', '\t\t  lead 가', '', 'x' },
  { ('ab c '):rep(12), ('넓 은'):rep(9), ('a\t'):rep(9), 'e\u{301}e\u{301} e\u{301} \1\2 \127 z', ('a '):rep(60) },
}
local cases = {}
for text = 1, 2 do for width = 1, 6 do for _, lbr in ipairs({ 'nolbr', 'lbr' }) do
  for _, indent in ipairs({ '', 'bri', 'bri briopt=min:0,shift:2', 'sbr=>>', 'bri sbr=> briopt=sbr,shift:1', 'sbr=>>>>' }) do
    for _, margin in ipairs({ '', 'nu nuw=1', 'nu nuw=3', 'scl=yes', 'scl=yes nu nuw=2 cpo+=n' }) do
      for _, more in ipairs({ 'wrap', 'wrap list cul cuc cc=3', 'wrap sms ve=all so=2', 'nowrap siso=1' }) do
        if more:sub(1, 1) == 'w' or (width % 2 == 0 and indent ~= '') then
          cases[#cases + 1] = { text, width, table.concat({ lbr, indent, margin, more }, ' ') }
        end
      end
    end
  end
end end end
local out = assert(io.open(vim.env.OUT, 'ab'))
local keys = function(k) return api.nvim_replace_termcodes(k, true, true, true) end
local label
local function record(step, ...)
  out:write(label, ' ', step, '\t', vim.inspect({ ... }, { newline = '', indent = '' }), '\n')
end
local add
local function where(step)
  add(step, fn.getcurpos(), fn.winline(), fn.wincol(), fn.virtcol('.'), fn.winsaveview())
end
local function run(case)
  add = record
  vim.cmd('silent! only! | enew! | set all&')
  vim.cmd('set nomore noswapfile winminwidth=1 noequalalways mouse=a scrolloff=0 laststatus=0 sidescroll=1 columns=80 lines=16')
  api.nvim_buf_set_lines(0, 0, -1, true, texts[case[1]])
  vim.cmd('vsplit')
  for option in case[3]:gmatch('%S+') do
    vim.cmd((option:match('^cpo') and 'set ' or 'setlocal ') .. option)
  end
  local win = api.nvim_get_current_win()
  api.nvim_win_set_width(win, case[2])
  if vim.wo.smoothscroll then
    local cells = case[2] - fn.getwininfo(win)[1].textoff
    if vim.o.cpoptions:find('n') then cells = cells + math.max(vim.wo.numberwidth, #tostring(fn.line('$')) + 1) end
    if cells == 0 then
      if vim.env.ORACLE then return end
      add = function() end
    end
  end
  for line = 1, fn.line('$') do
    api.nvim_win_set_cursor(win, { line, 0 })
    vim.cmd('normal! zt')
    local last = fn.col({ line, '$' })
    for col = 1, last, last > 40 and 7 or 1 do
      add('column ' .. line .. ' ' .. col, fn.virtcol({ line, col }, 1), fn.screenpos(win, line, col))
    end
    add('end ' .. line, fn.virtcol({ line, '$' }, 1), fn.screenpos(win, line, last))
    add('height ' .. line, api.nvim_win_text_height(win, { start_row = line - 1, end_row = line - 1 }))
    add('part ' .. line, api.nvim_win_text_height(win, { start_row = line - 1, start_vcol = 3, end_row = line - 1, end_vcol = 9 }))
    for col = 1, 13, 3 do add('virtcol2col ' .. line, fn.virtcol2col(win, line, col)) end
    for _, key in ipairs({ 'gj', '3gj', 'gk', '2gk', '$', 'g$', '2g$', 'g0', 'g^', 'gm', 'gM', '9|', 'w', 'e', '$gj', 'gk', '0', 'l', '4l' }) do
      vim.cmd('normal! ' .. key)
      where(line .. ' ' .. key)
    end
  end
  local function drawn(key)
    vim.cmd('redraw')
    where(key)
    local rows = {}
    for row = 1, 15 do
      rows[row] = ''
      for col = 1, case[2] + 1 do rows[row] = rows[row] .. fn.screenstring(row, col) .. '|' end
    end
    add('rows after ' .. key, rows, api.nvim_eval_statusline('%c %v %V', {}).str)
  end
  for _, key in ipairs({ 'gg0zt', 'G$', 'gg4gjzt', '<C-e>', '2<C-e>', '<C-y>', '<C-d>', '<C-f>', 'zb', 'zz', 'gg$', 'gg0<C-v>gj$', '<Esc>2GVgj', '<Esc>' }) do
    pcall(vim.cmd, 'normal! ' .. keys(key))
    drawn(key)
  end
  vim.cmd('normal! gg0zt')
  vim.cmd('redraw')
  for row = 0, 14, 5 do
    for col = 0, case[2] - 1 do
      api.nvim_input_mouse('left', 'press', '', 0, row, col)
      fn.getchar(0)
      local at = fn.getmousepos()
      add('mouse ' .. row .. ' ' .. col, at.line, at.column, at.coladd, at.wincol, at.winrow)
      vim.cmd('normal! ' .. keys('<LeftMouse>'))
      where('click ' .. row .. ' ' .. col)
      api.nvim_set_current_win(win)
      vim.cmd('normal! gg0zt')
      vim.cmd('redraw')
    end
  end
  -- nvim looks for the end of such a line for ever with 'virtualedit'
  local textless = case[2] <= fn.getwininfo(win)[1].textoff and vim.wo.virtualedit == 'all'
  for _, key in ipairs(textless and {} or { 'gg$a y', 'gg$i\t', 'gg4lD', '2G0i\t', '2G$r가', 'gg0<C-v>j$Ap<Esc>', '3G$yl2P', '1G>>' }) do
    pcall(vim.cmd, 'normal! ' .. keys(key))
    drawn('edit ' .. key)
  end
  add('text', api.nvim_buf_get_lines(0, 0, -1, true))
end
local part, parts, first = tonumber(vim.env.PART), tonumber(vim.env.PARTS), tonumber(vim.env.FIRST)
for index, case in ipairs(cases) do
  if index >= first and index % parts == part then
    label = ('%d: text %d, width %d, %s'):format(index, case[1], case[2], case[3])
    out:write(label, ' starts\n')
    out:flush()
    local ok, err = pcall(run, case)
    if not ok then out:write(label, ' error\t', tostring(err), '\n') end
  end
end
out:write('done\n')
out:close()
vim.cmd('qa!')
"""


def run(binary: str, part: int, **extra: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        first = 0
        while True:
            try:
                done = subprocess.run(
                    [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
                    cwd=home, env=editor_env(binary, home, OUT=str(home / "out"), PART=str(part), PARTS=str(PARTS), FIRST=str(first), **extra),
                    stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=300,
                )  # fmt: skip
                end = f"ended with {done.returncode}: {done.stderr[-600:]}"
            except subprocess.TimeoutExpired:
                end = "still busy after 300 seconds"
            lines = (home / "out").read_text(encoding="utf-8", errors="backslashreplace").split("\n")
            whole, last = lines[:-1], lines[-1]
            if whole[-1] == "done":
                return whole
            # A division by zero, which has a result on ARM, ends nvim on x86. The next editor takes the next case.
            if not (binary == str(oracle_path()) and sys.platform == "linux" and end.startswith("ended with -8:")):
                return [*whole, last, f"{end} in {whole[-1][:120]!r}"]
            started = next(line for line in reversed(whole) if line.endswith(" starts"))
            first = int(started.split(":")[0]) + 1
            (home / "out").write_text("\n".join([*whole, started.replace(" starts", " ended the editor"), ""]), encoding="utf-8")


def by_case(binary: str, part: int, **extra: str) -> list[str]:
    """The lines of each case; ENDED for one that ended nvim."""
    lines = run(binary, part, **extra)
    assert lines[-1] == "done", lines[-1]
    starts = [at for at, line in enumerate(lines) if line.endswith(" starts")]
    cases = [lines[at:end] for at, end in zip(starts, [*starts[1:], len(lines) - 1])]
    return ["ENDED" if case[-1].endswith(" ended the editor") else "\n".join(case) for case in cases]


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    nvim = str(oracle_path())
    with ThreadPoolExecutor(2 * PARTS) as pool:
        ours = list(pool.map(lambda part: pool.submit(by_case, rvim, part), range(PARTS)))
        want = list(pool.map(lambda part: pool.submit(by_case, nvim, part, ORACLE="1"), range(PARTS)))
        got, expected = ([case for part in side for case in part.result()] for side in (ours, want))
    checked, wrong = sum(case.count("\n") for case in expected), 0
    for row in wrong_rows("narrow_window_motion_parity", expected, got, "nvim divides by zero there, which has a result on ARM and ends it on x86"):
        wrong += 1
        pairs = zip_longest(got[row].split("\n"), expected[row].split("\n"), fillvalue="nothing")
        mine, right = next(pair for pair in pairs if pair[0] != pair[1])
        print(f"FAIL rvim {mine[:700]}\n     nvim {right[:700]}")
    print(f"narrow window motions: {checked} results, {wrong} of {len(got)} cases differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())

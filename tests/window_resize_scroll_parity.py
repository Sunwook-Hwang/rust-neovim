#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for what every window shows after commands that split, close or
resize windows: topline, cursor, skipcol, size and cursor row, with 'scrolloff' and 'splitkeep'.
RESIZES also shrinks and grows windows step by step, with folds, virtual lines and diff filler.

usage: window_resize_scroll_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local api, fn = vim.api, vim.fn
local out = {}
vim.o.hidden = true
vim.o.runtimepath = vim.env.HOME .. ',' .. vim.o.runtimepath
fn.mkdir(vim.env.HOME .. '/doc', 'p')
fn.writefile({ '*fix-topic*  a topic', 'text' }, vim.env.HOME .. '/doc/fix.txt')
vim.cmd('helptags ' .. fn.fnameescape(vim.env.HOME .. '/doc'))
local buffers = {}
for _, item in ipairs({ { 'short', 'l%d' }, { 'long', 'line %d ' .. ('wrapped text '):rep(12) } }) do
  local name, line = item[1], item[2]
  local buffer = api.nvim_create_buf(true, false)
  local lines = {}
  for i = 1, 70 do lines[i] = line:format(i) end
  api.nvim_buf_set_lines(buffer, 0, -1, false, lines)
  buffers[name] = buffer
end
fn.setqflist({ { bufnr = buffers.short, lnum = 5, text = 'entry' } })

local commands = {
  'new', 'vnew', 'split', 'vsplit', 'split | enew', 'botright new', 'topleft new', 'botright vnew', 'belowright new',
  '5new', 'botright 15new', '60vnew', '2split', 'help fix-topic', 'copen', 'copen 4', 'botright copen', 'lua vim.lsp.log',
  'new | new', 'new | vnew', 'new | wincmd p', 'new | quit', 'split | wincmd j | quit', 'new | only', 'new | wincmd _',
  'new | wincmd p | wincmd _', 'new | resize 3', 'new | resize +4', 'new | resize -4', 'new | wincmd K', 'new | wincmd J',
  'new | wincmd H', 'new | wincmd x', 'new | wincmd r', 'new | wincmd T', 'resize 8', 'resize 8 | resize 20',
  'set lines=14', 'set lines=14 | set lines=30', 'set cmdheight=6', 'set laststatus=0', 'set winbar=bar', 'tabnew | tabclose',
  'set noequalalways | new', 'set noequalalways | new | new | quit', 'set winheight=15 | new | wincmd p',
  'set winminheight=0 | new | wincmd _ | wincmd p', 'call win_execute(win_getid(), "new")', 'pedit fix', 'new | normal! 5j',
  'call nvim_open_win(0, v:false, {"split": "above", "win": 0})', 'call nvim_open_win(0, v:true, {"split": "below", "win": 0})',
  'call nvim_win_set_height(0, 7)', 'call win_move_statusline(0, -9)', 'new | call win_move_statusline(1, 4)', 'bnext | split',
  'normal! 9j | new', 'exe "normal! \\<C-E>" | new', 'normal! zt | new', 'normal! zb | new', 'normal! zz | new', 'normal! G | new',
  'normal! gg | new', 'setlocal scrolloff=0 | new', 'setlocal scrolloff=20 | new', 'set scrollbind | new', 'set scrolljump=5 | new',
}
-- The text is drawn after every step.
local resizes = {
  { 'resize 5', 'resize 38' }, { 'resize 5', 'resize 3', 'resize 20' }, { 'resize 1', 'resize 12' }, { 'resize 2', 'resize 21' },
  { 'set lines=12', 'set lines=40' }, { 'set lines=40', 'set lines=12', 'set lines=24' }, { 'set lines=5', 'set lines=30' },
  { 'set cmdheight=15', 'set cmdheight=1' }, { 'new', 'wincmd p', 'wincmd _', 'wincmd =' }, { 'new', 'wincmd p', '5wincmd -', '9wincmd +' },
  { 'new', 'wincmd _', 'wincmd =', 'quit' }, { 'split', 'resize 3', 'wincmd j', 'wincmd =' }, { 'split', 'set lines=12', 'set lines=30' },
  { 'new', 'set winminheight=0', 'wincmd _', 'wincmd =' }, { 'new', 'wincmd p', 'set winheight=17', 'wincmd p', 'wincmd p' },
  { 'resize 5', 'normal! 4j', 'resize 20' }, { 'resize 5', 'normal! 9k', 'resize 20' }, { 'set winbar=bar', 'resize 6', 'set winbar=' },
  { 'vnew', 'wincmd p', '9wincmd |', 'wincmd =' }, { 'set columns=30', 'set columns=80' }, { 'split', 'only' }, { 'copen', 'cclose' },
}
local namespace = api.nvim_create_namespace('resize')
local contexts = {
  plain = function() end,
  nowrap = function() vim.cmd('setlocal nowrap') end,
  folds = function() vim.cmd('setlocal foldmethod=manual | 5,9fold | 24,28fold | 33,60fold') end,
  virtual = function()
    for i = 1, 69, 3 do
      api.nvim_buf_set_extmark(0, namespace, i, 0, { virt_lines = { { { 'one' } }, { { 'two' } } }, virt_lines_above = i % 2 == 0 })
    end
  end,
  diff = function()
    vim.cmd('diffthis | set diffopt=internal,filler,foldcolumn:0 | setlocal nofoldenable | vnew')
    local lines = api.nvim_buf_get_lines(api.nvim_win_get_buf(fn.win_getid(2)), 0, -1, false)
    for i = 30, 26, -1 do table.insert(lines, i, 'added') end
    for i = 60, 62 do table.insert(lines, i, 'added') end
    api.nvim_buf_set_lines(0, 0, -1, false, lines)
    vim.cmd('setlocal buftype=nofile bufhidden=wipe | diffthis | setlocal nofoldenable | wincmd p')
  end,
}
local function state()
  local all = {}
  for _, win in ipairs(api.nvim_tabpage_list_wins(0)) do
    local info = fn.getwininfo(win)[1]
    local view = api.nvim_win_call(win, fn.winsaveview)
    all[#all + 1] = { info.winnr, info.topline, info.height, info.width, view.lnum, view.topline, view.skipcol,
      fn.line('w0', win), fn.line('w$', win), api.nvim_win_call(win, fn.winline) }
  end
  return all
end
local defaults = 'set lines=24 columns=80 cmdheight=1 laststatus=2 winbar= equalalways winheight=1 winminheight=1 scrolljump=1'
for _, option in ipairs(vim.split(vim.env.OPTIONS, '|')) do
  for _, buffer in ipairs({ 'short', 'long' }) do
    for _, place in ipairs({ { 9, 31 }, { 40, 50 }, { 52, 70 } }) do
      for _, command in ipairs(commands) do
        vim.cmd('silent! tabonly! | silent! only! | ' .. defaults .. ' | silent! wincmd =')
        vim.cmd('enew | setlocal scrolloff=-1 noscrollbind | set ' .. option)
        vim.cmd('buffer ' .. buffers[buffer] .. ' | setlocal scrolloff=-1 noscrollbind')
        fn.winrestview({ topline = place[1], lnum = place[2], col = 0 })
        vim.cmd('redraw')
        local ok, err = pcall(vim.cmd, command)
        local first = state()
        vim.cmd('redraw')
        out[#out + 1] = { ('%s | %s %d,%d | %s'):format(option, buffer, place[1], place[2], command),
          { ok or err, first, state() } }
      end
    end
  end
end
for _, option in ipairs(vim.split(vim.env.RESIZE_OPTIONS, '|')) do
  for _, context in ipairs({ 'plain', 'nowrap', 'folds', 'virtual', 'diff' }) do
    for _, buffer in ipairs(context == 'diff' and { 'short' } or { 'short', 'long' }) do
      for _, place in ipairs({ { 9, 22 }, { 25, 40 }, { 52, 70 } }) do
        for _, steps in ipairs(resizes) do
          vim.cmd('silent! tabonly! | silent! only! | ' .. defaults)
          vim.cmd('enew | setlocal scrolloff=-1 | set ' .. option .. ' | buffer ' .. buffers[buffer])
          vim.cmd('diffoff! | setlocal scrolloff=-1 wrap foldenable foldmethod=manual | normal! zE')
          api.nvim_buf_clear_namespace(0, namespace, 0, -1)
          contexts[context]()
          fn.winrestview({ topline = place[1], lnum = place[2], col = 0 })
          vim.cmd('redraw')
          local states = {}
          for i, step in ipairs(steps) do
            local ok, err = pcall(vim.cmd, step)
            vim.cmd('redraw')
            states[i] = { ok or err, state() }
          end
          out[#out + 1] = { ('%s | %s %s %d,%d | %s'):format(option, context, buffer, place[1], place[2], table.concat(steps, ', ')), states }
        end
      end
    end
  end
end
fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
"""

OPTIONS = [
    "scrolloff=0 splitkeep=cursor nosmoothscroll", "scrolloff=3 splitkeep=cursor nosmoothscroll",
    "scrolloff=3 splitkeep=cursor smoothscroll", "scrolloff=999 splitkeep=cursor nosmoothscroll",
    "scrolloff=3 splitkeep=screen smoothscroll", "scrolloff=3 splitkeep=topline nosmoothscroll",
]
RESIZE_OPTIONS = [
    *(f"nosmoothscroll splitkeep=cursor scrolloff={scrolloff}" for scrolloff in (0, 1, 3, 5, 99)),
    "smoothscroll splitkeep=cursor scrolloff=3",
    *(f"nosmoothscroll splitkeep={keep} scrolloff={scrolloff}" for keep, scrolloff in (("screen", 0), ("screen", 5), ("topline", 5))),
]


def run(binary: Path, home: Path) -> list:
    home.mkdir()
    (home / "probe.lua").write_text(PROBE, encoding="utf-8")
    out = home / "out.json"
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-c", "luafile probe.lua", "-c", "qa!"],
        env=editor_env(binary, home, OUT=str(out), OPTIONS="|".join(OPTIONS), RESIZE_OPTIONS="|".join(RESIZE_OPTIONS)),
        cwd=home,
        capture_output=True, text=True, timeout=300,
    )
    if not out.is_file():
        raise SystemExit(f"{binary}: no result\n{result.stderr[-2000:]}")
    return json.loads(out.read_text(encoding="utf-8").replace(json.dumps(str(home))[1:-1], "<home>"))


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="resize-scroll-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
        if want != got:
            # The last line of a window without rows is the last one of the buffer for nvim in one run of about twenty.
            again = run(pinned_nvim(), tmp / "again")
            unsteady = sum(first != second for first, second in zip(want, again, strict=True))
            print(f"nvim, asked twice, answers {unsteady} cases differently")
            want = [second if second == rvim else first for first, second, rvim in zip(want, again, got, strict=True)]
    assert [name for name, _ in want] == [name for name, _ in got]
    failed = [(name, nvim, rvim) for (name, nvim), (_, rvim) in zip(want, got) if nvim != rvim]
    for name, nvim, rvim in failed[:12]:
        print(f"{name}\n  nvim {nvim}\n  rvim {rvim}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} cases leave the windows scrolled differently")
    print(f"PASS: {len(want)} cases leave every window at the same place")


if __name__ == "__main__":
    main()

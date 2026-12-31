#!/usr/bin/env python3
"""`gU`, `gu`, `g~`, `g?`, `~`, Visual `r` and `>`/`<` write each line of their text once. The text, the
marks, the notifications with the text in between, and what undo replays to a listener that came
after the change are those of nvim, and the work of a plain line is a fraction of nvim's.

Usage: python3 tests/line_run_operators_parity.py target/release/rvi
"""
import argparse
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _long_line import compare
from _work_meter import available, lua_work

MATRIX = r"""
local texts = {
  words = { 'one Two\tthree', '', '\tFour five  six', 'x' },
  utf8 = { 'aäÖb ßx İı', 'e\204\129E\204\129 한글ab', 'k\226\132\170ſS', 'z한' },
  bytes = { 'ab\128cd\228ef', 'a\0b', '\255', 'A\195' },
}
local commands = {
  'gUG', 'guG', 'g~G', 'g?G', 'wgUj', 'lgUl', 'g~$', 'v3lg?', 'VjU', 'vG$~', '3~', '99~', 'j~', '2jlg~h',
  'VGrx', 'vrx', 'lvjrx', 'v$rX', 'vG$h2hr-', 'VGr한', 'Vr\t', 'Vjr<CR>', 'l<C-v>j2lrx', '<C-v>G$rx',
  '<C-v>jlr<CR>', 'l<C-v>j3lr한',  '<C-v>GU', 'l<C-v>jlg?', '3rx', '>G', '<G', '>>', 'j2>j', 'Vj3>', '<lt>G', 'gUU.', 'VGrx:u<CR>',
}
local settings = {
  '', 'set whichwrap+=~', 'set virtualedit=all', 'set expandtab shiftwidth=3', 'set preserveindent shiftround',
  'set selection=exclusive', 'set casemap=',
}
local ns = vim.api.nvim_create_namespace('')
local function listen(events)
  vim.api.nvim_buf_attach(0, false, {
    on_bytes = function(_, _, _, ...)
      events[#events + 1] = { 'bytes', ... }
      events[#events + 1] = digest(lines())
    end,
    on_lines = function(_, _, _, ...) events[#events + 1] = { 'lines', ... } end,
  })
end
for name, text in pairs(texts) do
  for index, setting in ipairs(settings) do
    for _, mode in ipairs { 'plain', 'marks', 'listener' } do
      for _, command in ipairs(commands) do
        vim.cmd('silent! %bwipeout!')
        vim.cmd('set whichwrap& virtualedit& expandtab& shiftwidth& preserveindent& shiftround& selection& casemap&')
        vim.cmd(setting)
        vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
        vim.bo.undolevels = vim.bo.undolevels
        vim.fn.cursor(1, 1)
        local ids, events, replayed = {}, {}, {}
        if mode == 'marks' then
          for row, line in ipairs(text) do
            for col = 0, #line do
              for _, right in ipairs { false, true } do
                ids[#ids + 1] = vim.api.nvim_buf_set_extmark(0, ns, row - 1, col, { right_gravity = right })
              end
            end
          end
        elseif mode == 'listener' then
          listen(events)
        end
        local function marks()
          return vim.tbl_map(function(id) return vim.api.nvim_buf_get_extmark_by_id(0, ns, id, {}) end, ids)
        end
        local tick = vim.b.changedtick
        keys(command)
        local after = {
          vim.inspect(lines()), vim.fn.getpos('.'), vim.fn.getpos("'["), vim.fn.getpos("']"), digest(marks()),
          vim.b.changedtick - tick, vim.api.nvim__buf_stats(0).dirty_bytes, vim.api.nvim__buf_stats(0).dirty_bytes2,
        }
        if mode ~= 'listener' then listen(replayed) end
        vim.cmd('silent! undo')
        result[('%s | %s | %s | %s'):format(name, setting, mode, command)] = {
          after, vim.inspect(lines()), digest(marks()), #events, digest(events), #replayed, digest(replayed),
          vim.v.errmsg,
        }
      end
    end
  end
end
"""
SETUP = """
local text = {}
for i = 1, 400 do text[i] = 'the quick brown fox jumps over the lazy dog and runs away again ' .. i end
vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
"""
# The share of nvim's instructions the operators may take. One line access per character takes as
# many as nvim.
SHARE = 0.5
OPERATORS = [("gUG", "guG"), ("VGrx", "VGry")]


def work(binary: str, there: str, back: str) -> int:
    step = f"for _ = 1, 20 do vim.cmd('silent normal! gg{there}gg{back}') end"
    return lua_work(binary, editor_env(binary), SETUP, step)[0]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle = parser.parse_args().binary, oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    failures = compare(binary, str(oracle), MATRIX)
    for keys in OPERATORS if available() else ():
        share = work(binary, *keys) / work(str(oracle), *keys)
        print(f"{keys[0]}: {share:.2f} of the instructions of nvim, at most {SHARE}")
        failures += share > SHARE
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())

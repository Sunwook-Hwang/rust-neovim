#!/usr/bin/env python3
"""The marks of a buffer follow every kind of edit, undo, :delmarks and a ShaDa file like in nvim 0.12.6."""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local log = {}
local names = vim.split('abcz"^.[]<>:', '')
local function note(step)
  local buf = vim.api.nvim_get_current_buf()
  local api = {}
  for _, name in ipairs(names) do
    local ok, mark = pcall(vim.api.nvim_buf_get_mark, buf, name)
    table.insert(api, { name, ok and mark or 'error', vim.fn.getpos("'" .. name) })
  end
  local listed = vim.fn.execute('silent! marks abcz"^.[]<>:')
  table.insert(log, { step, api, vim.fn.getmarklist(buf), listed, vim.fn.getchangelist(buf) })
end
local function run(step)
  local ok, message = pcall(vim.cmd, step)
  note(step .. (ok and '' or tostring(message)))
end
local function fresh()
  vim.cmd('silent! enew!')
  local lines = {}
  for i = 1, 20 do lines[i] = '  line ' .. i .. ' words here' end
  vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
  vim.cmd([[3mark a | 7mark b | 12mark c | 20mark z | call setpos("'<", [0,6,3,0]) | call setpos("'>", [0,9,4,0])]])
  vim.cmd('normal! 8Gix\27')
end
for _, edit in ipairs({
  '1,2delete', '3delete', '5,14delete', '%delete', 'normal! 6Gddp', '7move 2', '7,9move $', '7move 0', '6,7copy 1', '6,8join', 'normal! 6G3J',
  '3,12>', '%s/line/two\\rlines/', 'g/1/delete', 'g/^/move 0', '10,19sort', 'normal! 5GO\27', 'normal! 11Gwi\r\27', 'silent 5,9!cat',
  'lockmarks 1,4delete', 'lockmarks 5,6join', 'keepjumps 2,3delete', 'lua vim.api.nvim_buf_set_lines(0, 1, 9, true, { "one", "two" })',
  'lua vim.api.nvim_buf_set_text(0, 2, 3, 6, 2, { "x", "y" })', 'normal! gg"_dG', "'a,'bdelete", "'b,'adelete", "'x,'ydelete", "'z+1delete", "'<,'>delete", '*s/$/!/',
}) do
  fresh()
  run(edit)
  run('silent undo')
  run('silent redo')
  run('silent undo')
end
fresh()
for _, step in ipairs({
  'delmarks a', 'delmarks b-z', 'delmarks "^.', 'delmarks []<>', 'delmarks :', 'delmarks 1-', 'delmarks c-a', 'delmarks! a', 'delmarks', 'delmarks!',
  "normal! `a", "normal! ``", "normal! 'q", "call setpos(\"':\", [0, 2, 1, 0])",
}) do run(step) end
fresh()
for _, step in ipairs({ "normal! gg]'", "normal! 2]`", "normal! ['", "normal! 9[`", "normal! `[", 'normal! `]', 'normal! g`"', 'normal! gg', 'normal! gi', '/\\%\'a/', "/\\%>'b/" }) do
  run(step)
  table.insert(log, vim.api.nvim_win_get_cursor(0))
end
-- A prompt buffer: the start of the input.
vim.cmd('silent! enew! | set buftype=prompt')
note('prompt')
vim.fn.prompt_setprompt(vim.api.nvim_get_current_buf(), 'more> ')
note('another prompt')
vim.api.nvim_feedkeys(vim.keycode('ihello<CR>next<Esc>'), 'xt', false)
note('submitted')
vim.fn.append(0, { 'above', 'it' })
note('lines above')
run('1delete')
vim.cmd('silent! bwipeout!')
-- A ShaDa file with a field that this version does not know keeps it with the mark.
vim.fn.writefile({ '  one', '  two', '  three', '  four' }, 'file')
vim.cmd("set shada='10 | silent edit file | 2mark a | 3mark b | normal! 4Gix\27")
vim.cmd('silent write | wshada! first')
local items = vim.fn.readblob('first')
vim.cmd('delmarks! | silent bwipeout | rshada! first | silent edit file')
note('read back')
vim.cmd('4mark a | 1delete')
vim.cmd('silent write! | wshada! second | delmarks a | rshada second')
note('merged')
local mark = vim.mpack.encode({ f = vim.fn.fnamemodify('file', ':p'), n = 98, l = 2, c = 1, unknown = 'kept' })
local file = io.open('third', 'wb')
file:write(vim.mpack.encode(10), vim.mpack.encode(4000000000), vim.mpack.encode(#mark), mark) file:close()
vim.cmd('rshada third')
note('unknown field')
vim.cmd('wshada! fourth')
table.insert(log, { #items > 0, io.open('fourth', 'rb'):read('a'):find('kept', 1, true) ~= nil })
vim.cmd('silent 1delete | wshada! fifth')
table.insert(log, { io.open('fifth', 'rb'):read('a'):find('kept', 1, true) ~= nil })
local out = io.open(vim.env.OUT, 'w') out:write(vim.json.encode(log)) out:close()
vim.cmd('qa!')
"""


def outcome(binary: str) -> list | str:
    with tempfile.TemporaryDirectory(prefix="buffer-marks-") as directory:
        (Path(directory) / "script.lua").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-c", "luafile script.lua"], cwd=directory,
            env=editor_env(binary, directory, OUT="out.json"), capture_output=True, text=True, timeout=120,
            stdin=subprocess.DEVNULL, check=False)
        out = Path(directory) / "out.json"
        if done.returncode or not out.exists():
            return f"exit {done.returncode}: {done.stderr[-600:]}"
        return json.loads(out.read_text(encoding="utf-8").replace(str(Path(directory).resolve()), "."))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    options = parser.parse_args()
    oracle = oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    want, got = outcome(oracle), outcome(options.binary)
    if isinstance(want, str) or isinstance(got, str):
        print(f"FAIL\n  nvim: {str(want)[:700]}\n  rvim: {str(got)[:700]}")
        return 1
    failures = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in failures[:5]:
        print(f"FAIL {a[0]}")
        for x, y in zip(a[1:], b[1:]):
            if x != y:
                print(f"  nvim: {str(x)[:500]}\n  rvim: {str(y)[:500]}")
    print(f"{len(want) - len(failures)}/{len(want)} states equal nvim")
    return bool(failures) or len(want) != len(got)


if __name__ == "__main__":
    sys.exit(main())

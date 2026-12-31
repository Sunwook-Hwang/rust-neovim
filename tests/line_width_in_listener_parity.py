#!/usr/bin/env python3
"""The width of a long line is asked for in the middle of every kind of edit, as in nvim.

rvim keeps the columns of a long line until some text changes. The number that tells so was moved on by each
way to edit on its own, and the one for changes in place had been forgotten: with `r<Tab>` in a line of 600
characters virtcol('$') in on_bytes was the column from before the command (#894). It moves now where the
text itself is changed. Each command runs on a long line, in a small file and in the store of large files; the
listeners ask for columns of the line at every event, and so does the script before and after.

usage: line_width_in_listener_parity.py [binary]
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
-- No :retab! here: nvim goes on in a line that it freed when the listener asked for another one.
local out, fn, api = {}, vim.fn, vim.api
vim.cmd('set nofsync noswapfile nowrap tabstop=8')
local commands = vim.split([[
normal! v5lr<Tab>|normal! 5rx|normal! r<Tab>|normal! ~|normal! gUU|normal! g~w|normal! v3lU|normal! g??|normal! <C-A>|normal! 3<C-X>|normal! x|normal! 5X
normal! D|normal! dd|normal! ddp|normal! ddkP|normal! yyP|normal! yyp|normal! J|normal! kgJ|normal! i<Tab><Esc>|normal! a<Tab>é<Esc>|normal! R<Tab><Tab><Esc>
normal! ciw<Tab><Esc>|normal! o<Tab><Esc>|normal! O<Tab><Esc>|normal! i<CR><Esc>|normal! >>|normal! <lt><lt>|normal! ylP|normal! v5ly3P|normal! <C-V>jr<Tab>
normal! <C-V>jI<Tab><Esc>|normal! gqq|normal! xu|normal! xu<C-R>|normal! ddu|normal! dd2u|normal! v5lr<Tab>u|s/a/\t/|s/a/\t/g|s/a/\r/|%s/a/\t|g/a/s/b/\t/g|g/x/d
left 3|center 700|sort|%d|undo|m0|m$|t.|t0|j|.!cat|0r text|call setline(".", "\t" . getline("."))|call append(0, "\t")|call deletebufline("", 1)
lua vim.api.nvim_buf_set_text(0, l - 1, 9, l - 1, 11, { '\t\t' })|lua vim.api.nvim_buf_set_text(0, l - 1, 9, l - 1, 10, { '\t', '\t' })
lua vim.api.nvim_buf_set_lines(0, l - 1, l, true, { '\t' .. ('a\t'):rep(300) })|lua vim.api.nvim_buf_set_lines(0, 0, 1, true, {})|lua vim.api.nvim_put({ '\t\t' }, 'c', false, true)
]], '[|\n]', { trimempty = true })
local big = vim.env.KIND == 'big'
local rows = {}
for i = 1, big and 40 or 6 do rows[i] = ('b%d 7 '):format(i) .. (i % 2 == 0 and 'a\té7 a' or 'ab 7 x'):rep(100) end
fn.writefile(rows, 'text')
for _, at in ipairs({ 1, 4, #rows }) do for _, command in ipairs(commands) do
  vim.cmd('silent! %bwipe! | silent e! text')
  local row = {}
  l = at
  local function ask(what)
    -- Of one line only: the columns of the last one that was asked for are kept.
    row[#row + 1] = table.concat({ what, fn.virtcol({ at, '$' }), fn.virtcol({ at, 300 }), fn.virtcol({ at, 520 }) }, ',')
  end
  fn.cursor(at, 10)
  ask('before')
  api.nvim_buf_attach(0, false, { on_bytes = function() ask('bytes') end, on_lines = function() ask('lines') end })
  ask('before')
  pcall(vim.cmd, 'silent! ' .. command:gsub('<[%w-]+>', function(k) return api.nvim_replace_termcodes(k, true, true, true) end))
  ask('after')
  vim.cmd('silent! undo')
  ask('undo')
  vim.cmd('silent! redo')
  ask('redo')
  out[#out + 1] = ('%s %d %s: %s'):format(vim.env.KIND, at, command, table.concat(row, ' '))
end end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""
# So that the file of a few kilobytes is in the store of large files.
KINDS = {"small": {}, "big": {"RVIM_LARGE_FILE_THRESHOLD": "100"}}


def run(binary: str, kind: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"], cwd=home,
            env=editor_env(binary, home, OUT=str(home / "out"), KIND=kind, **KINDS[kind]),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        return out.read_text(errors="replace").splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with ThreadPoolExecutor(2) as pool:
        got = sum(pool.map(lambda kind: run(rvim, kind), KINDS), [])
        want = sum(pool.map(lambda kind: run(str(oracle_path()), kind), KINDS), [])
    assert len(got) == len(want) > 350, (len(got), len(want))
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:20]:
        print(f"FAIL rvim {ours[:900]}\n     nvim {theirs[:900]}")
    print(f"columns of a long line during an edit: {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())

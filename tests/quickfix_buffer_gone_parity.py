#!/usr/bin/env python3
"""A quickfix list changes as in nvim after its buffer was hidden, unloaded, deleted or wiped (#597).

The list remembers the number of the buffer that shows it. After `:cclose` with 'bufhidden' "delete" or
"unload" that buffer still exists and has no lines, and the next `:caddexpr` read freed memory in it.
Every way to lose the buffer is followed here by every kind of change, for the quickfix list and a
location list, and the list, the buffer and what a new window shows are compared with nvim.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
vim.cmd('set nomore hidden noswapfile belloff=all')
vim.fn.writefile({ 'a', 'b', 'z a' }, 'f1')
vim.cmd('edit f1')
local out = io.open('out', 'wb')
local events = {}
vim.api.nvim_create_autocmd({ 'FileType', 'BufReadPost', 'BufWinEnter', 'BufUnload', 'BufDelete', 'BufWipeout' }, {
  callback = function(args)
    if args.match == 'qf' or args.match == 'quickfix' or vim.bo[args.buf].buftype == 'quickfix' then
      events[#events + 1] = args.event
    end
  end,
})
local close = {
  'setlocal bufhidden= | Xclose', 'setlocal bufhidden=hide | Xclose', 'setlocal bufhidden=unload | Xclose',
  'setlocal bufhidden=delete | Xclose', 'setlocal bufhidden=wipe | Xclose', 'bunload', 'bdelete', 'bwipeout',
  'setlocal bufhidden=delete | edit f1', 'enew', 'setlocal bufhidden=unload | wincmd p',
}
local change = {
  'Xaddexpr "f1:1:z"', 'Xaddexpr ["f1:1:y", "f1:2:x", "no match"]', 'Xexpr "f1:2:z"', 'Xexpr []',
  'silent! Xvimgrep /a/ f1', 'silent! Xvimgrepadd /a/ f1', 'Xolder', 'Xolder | Xnewer', 'call Xset([])',
  'call Xset([], "f")', 'call Xset([#{bufnr: 1, lnum: 1, text: "s"}], "r")',
  'call Xset([#{bufnr: 1, lnum: 1, text: "s"}], "a")', 'call Xset([], "a", #{title: "t"})',
  'call Xset([], "r", #{lines: ["f1:3:w"], quickfixtextfunc: {_ -> ["one", "two"]}})', 'Xfirst', 'normal! 2ggdd',
}
local function apply(command, loc)
  local names = loc
      and { Xclose = 'lclose', Xaddexpr = 'laddexpr', Xexpr = 'lexpr', Xvimgrep = 'lvimgrep', Xvimgrepadd = 'lvimgrepadd',
        Xolder = 'lolder', Xnewer = 'lnewer', Xfirst = 'lfirst', Xopen = 'lopen' }
    or { Xclose = 'cclose', Xaddexpr = 'caddexpr', Xexpr = 'cexpr', Xvimgrep = 'vimgrep', Xvimgrepadd = 'vimgrepadd',
      Xolder = 'colder', Xnewer = 'cnewer', Xfirst = 'cfirst', Xopen = 'copen' }
  command = command:gsub('Xset%(', loc and 'setloclist(0, ' or 'setqflist('):gsub('X%a+', names)
  local ok, err = pcall(vim.cmd, command)
  return ok and 'ok' or tostring(err)
end
local function state(loc, buf)
  local list = loc and vim.fn.getloclist(0, { all = 0 }) or vim.fn.getqflist({ all = 0 })
  local texts = {}
  for i, item in ipairs(list.items) do
    texts[i] = item.lnum .. item.text
  end
  local exists = vim.fn.bufexists(buf) == 1
  return vim.inspect({ list.nr, list.idx, list.title, texts, list.qfbufnr == buf, list.winid ~= 0, exists,
    exists and { vim.fn.bufloaded(buf), vim.fn.getbufline(buf, 1, '$'), vim.bo[buf].modified, vim.bo[buf].buftype,
      vim.fn.getbufinfo(buf)[1].linecount } or 0, vim.fn.winnr('$'), events }, { newline = '', indent = '' })
end
for _, loc in ipairs({ false, true }) do
  for _, entries in ipairs({ 0, 1, 3 }) do
    for c, lost in ipairs(close) do
      for d, command in ipairs(change) do
        vim.cmd('silent! only! | edit f1 | call setqflist([], "f") | call setloclist(0, [], "f")')
        for i = 1, entries do
          apply(('Xexpr ["f1:%d:first", "f1:2:second", "f1:3:third"]'):format(i), loc)
        end
        apply('Xopen', loc)
        local buf = vim.api.nvim_get_current_buf()
        events = {}
        local done = { apply(lost, loc) }
        vim.cmd('silent! 1wincmd w')
        done[2] = apply(command, loc)
        done[3] = state(loc, buf)
        done[4] = apply('Xopen', loc)
        done[5] = state(loc, buf)
        done[6] = vim.inspect(vim.api.nvim_buf_get_lines(0, 0, -1, true)) .. vim.bo.buftype .. vim.bo.filetype
        out:write(('%s %d %d %d: %s\n'):format(loc, entries, c, d, table.concat(done, ' ; '):gsub('\n', ' ')))
        out:flush()
        vim.cmd('silent! only! | silent! %bwipeout!')
      end
    end
  end
end
out:close()
vim.cmd('qall!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        script = Path(home, "script.lua")
        script.write_text(SCRIPT)
        command = [str(binary), "--clean", "--headless", "-i", "NONE", "-S", str(script)]
        done = subprocess.run(
            command, cwd=home, env=editor_env(binary, home), capture_output=True, timeout=300, check=False
        )
        lines = Path(home, "out").read_text(errors="surrogateescape").replace(home, "HOME").splitlines()
        assert done.returncode == 0, (binary, done.returncode, f"after {len(lines)} cases", done.stderr[-900:])
        return lines


def main() -> None:
    want = run(oracle_path())
    assert len(want) > 1000, len(want)
    got = run(Path(sys.argv[1]).resolve())
    assert len(got) == len(want), (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for a, b in wrong[:6]:
        print(f"rvim {ascii(a)[:900]}\nnvim {ascii(b)[:900]}")
    assert not wrong, f"{len(wrong)} of {len(want)} changes differ from nvim"
    print(f"quickfix_buffer_gone_parity: ok ({len(want)} changes as nvim)")


if __name__ == "__main__":
    main()

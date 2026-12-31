#!/usr/bin/env python3
"""Where messages go besides the screen, as in nvim 0.12.6.

`:redir` to a file (and why it refuses one), a register and a variable, 'verbosefile', the callback
of stdioopen(), and the event Progress of nvim_echo().

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
local out = {}
local function add(label, value) out[#out + 1] = label .. '\t' .. vim.inspect(value, { newline = '', indent = '' }) end
local function read(name) return vim.fn.filereadable(name) == 1 and vim.fn.readfile(name, 'b') or 'no file' end
vim.o.more = false
vim.fn.mkdir('dir')
vim.fn.writefile({ 'old' }, 'there')
vim.env.NAME = 'from_env'

for _, command in ipairs({
  'redir > new', 'redir > there', 'redir! > there', 'redir >> there', 'redir >> made', 'redir > dir', 'redir! > dir',
  'redir > none/file', 'redir >> none/file', 'redir > $NAME', 'redir >', 'redir', 'redir x', 'redir END',
  'redir @a', 'redir @a>', 'redir @a>>', 'redir @A', 'redir @A>', 'redir @"', 'redir @"', 'redir @_', 'redir @1', 'redir @a>x',
  'redir @', 'redir @%', 'redir => g:text', 'redir =>> g:text', 'redir => g:', 'redir => 1x', 'redir => g:missing.key', 'redir =>',
}) do
  local result = { pcall(vim.cmd, command) }
  vim.cmd("echo 'one' | echon 'two' | echo \"ta\\tb\"")
  vim.cmd('redir END')
  add(command, { result, vim.g.text, vim.fn.getreg('a'), vim.fn.getreg('"'), read('new'), read('there'), read('made'), read('from_env') })
end

-- A new target ends the one before it, also when it is refused.
for _, second in ipairs({ 'redir > second', 'redir > dir', 'redir @b', 'redir @!', 'redir => g:second', 'redir x' }) do
  vim.cmd('redir! > first')
  vim.cmd("echo 'first'")
  local result = { pcall(vim.cmd, second) }
  vim.cmd("echo 'second'")
  vim.cmd('redir END')
  add('after a file: ' .. second, { result, read('first'), read('second'), vim.fn.getreg('b'), vim.g.second })
end

-- A long text, which does not fit into the buffer of a file.
vim.cmd('redir! > long')
for i = 1, 40 do vim.api.nvim_echo({ { (tostring(i) .. ' '):rep(200) .. '\n' } }, false, {}) end
vim.cmd('redir END')
add('long', vim.fn.sha256(table.concat(read('long'), '\n')))

for _, name in ipairs({ 'verbose', 'verbose', 'none/verbose', 'dir' }) do
  add('verbosefile ' .. name, { pcall(function() vim.o.verbosefile = name end) })
  vim.cmd("echo 'shown' | 1verbose echo 'more'")
  add('verbosefile then', { pcall(function() vim.o.verbosefile = '' end), read('verbose') })
end

-- The event comes with the text as given, without the title and the percentage.
local group = vim.api.nvim_create_augroup('progress', {})
vim.api.nvim_create_autocmd('Progress', { group = group, callback = function(ev) add('event ' .. ev.match, ev.data) end })
local seen = {}
for i, options in ipairs({
  { kind = 'progress', source = 's', title = 'T', status = 'running', percent = 10 },
  { kind = 'progress', source = 's', title = 'T', status = 'success', percent = 100, data = { a = { 1, 'x' } } },
  { kind = 'progress', source = 's', status = 'failed' },
  { kind = 'progress', source = 's', status = 'cancel', id = 'name' },
  { kind = 'progress', source = 's' }, { kind = 'progress' }, { kind = 'progress', source = 's', status = 'other' },
  { id = 'name' }, { id = 99999 }, { err = true }, { kind = 'mine' }, { verbose = true },
}) do
  for _, text in ipairs({ { { 'one' }, { ' two', 'Title' } }, { { '' } }, {}, { { 'a\nb' } }, { { 'a\0b' } } }) do
    for _, history in ipairs({ false, true }) do
      local ok, id = pcall(vim.api.nvim_echo, text, history, options)
      seen[#seen + 1] = { ok, ok and type(id) or id }
    end
  end
  add('echo ' .. i, seen)
  seen = {}
end
add('messages', vim.fn.execute('messages'))

-- The callback of stdioopen() gets the messages of a headless editor.
local printed = {}
add('stdioopen', { pcall(vim.fn.stdioopen, { on_print = function(text) printed[#printed + 1] = text end }) })
-- No tab: nvim gives the callback the text before a tab together with all that follows it.
vim.cmd("echo 'one' | echon 'two' | echomsg 'é'")
print('printed')
add('printed', table.concat(printed))

local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with same_directory() as home:
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+cquit"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=60,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    got, want = run(rvim), run(str(oracle_path()))
    assert len(got) == len(want) > 60, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours, theirs in wrong[:10]:
        print(f"FAIL rvim {ours!r}\n     nvim {theirs!r}")
    print(f"message targets: {len(want)} results, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())

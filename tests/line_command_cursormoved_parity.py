#!/usr/bin/env python3
"""CursorMoved and TextChanged after commands that change lines (pinned nvim 0.12.6).

nvim fires CursorMoved, even when the cursor ends where it was, if the changed lines include
the cursor line at the moment the change is reported. `:left`, `:center` and `:right` report it
with the cursor below the range. Each command is typed, from several cursor positions and
buffers, and the events, the text and the cursor are compared.
"""

import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
local buffers = { { '  hello  ' }, { 'b a' }, { '' }, { '   ' }, { ' a 1', '\tb 2', 'c 3', '', '  a 5' } }
local commands = {
  ':left', ':right', ':center', ':left 4', ':right 20', ':center 20', ':%left', ':%right', ':%center',
  ':2left', ':2,3center 30', ':1,2right 30', ':>', ':<', ':%>', ':2,3<', ':%sort', ':%sort!', ':s/a/b/',
  ':%s/a/b/', ':%s/a/b/n', ':retab', ':%retab!', ':m0', ':m$', ':t0', ':t.', ':d', ':2d', ':j', ':%j', ':join!',
  ':1put =1', ':0put =1', ':$put =1', ':normal! x', ':normal! ==', ':%normal! Ax', ':g/a/s/a/b/', ':undo', ':k a',
  ':call setline(1,"q")', ':call setline(".",getline("."))', ':call append(0,"q")', ':call append("$","q")',
  ':1,2!cat', ':%!sort', ':%y', 'x', 'dd', 'yyp', 'yyP', '>>', '<<', '==', 'gg=G', 'J', 'gJ', 'gqq', 'gqG', 'gUU', 'g~~',
  '<C-A>', 'VG<C-A>', 'VGg<C-A>', 'rZ', 'yyVp', 'VGJ', 'VG>', '<C-V>GIx<Esc>', 'ix<Esc>', 'ox<Esc>', 'Ox<Esc>',
  'dG', 'dgg', 'xu', 'ddu', 'ddu<C-R>', '.', 'ggdd', 'Gdd', 'gcc', ']<Space>', '[<Space>',
}
local out, log = {}, {}
vim.o.swapfile = false
for _, event in ipairs({ 'CursorMoved', 'TextChanged' }) do
  vim.api.nvim_create_autocmd(event, { callback = function()
    log[#log + 1] = event .. ':' .. table.concat(vim.api.nvim_win_get_cursor(0), ',')
  end })
end
local function run(lines, command, cursor)
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
  vim.api.nvim_win_set_cursor(0, cursor)
  local co = coroutine.running()
  -- Typed keys run in order, and the events of one command fire before the next key is read.
  local function settle()
    function _G.Resume() coroutine.resume(co) end
    vim.api.nvim_input('<Cmd>lua Resume()<CR>')
    coroutine.yield()
  end
  settle()
  log = {}
  vim.api.nvim_input(command:sub(1, 1) == ':' and ':silent! ' .. command:sub(2):gsub('<', '<lt>') .. '<CR>' or command)
  settle()
  out[#out + 1] = ('%s | %s | %s => %s | %s | %s'):format(vim.inspect(lines), command, table.concat(cursor, ','),
    table.concat(log, ' '), vim.inspect(vim.api.nvim_buf_get_lines(0, 0, -1, true)),
    table.concat(vim.api.nvim_win_get_cursor(0), ','))
end
coroutine.wrap(function()
  for _, lines in ipairs(buffers) do
    for _, command in ipairs(commands) do
      for _, cursor in ipairs(#lines > 1 and { { 1, 0 }, { 2, 1 }, { #lines, 0 } } or { { 1, 0 }, { 1, 2 } }) do
        cursor[2] = math.min(cursor[2], math.max(#lines[cursor[1]] - 1, 0))
        local ok, err = pcall(run, lines, command, cursor)
        if not ok then out[#out + 1] = command .. ' failed: ' .. err end
      end
    end
  end
  vim.fn.writefile(vim.tbl_map(function(l) return (l:gsub('\n', '\\n')) end, out), vim.env.OUT)
  vim.cmd('qa!')
end)()
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    script = home / "case.lua"
    script.write_text(SCRIPT)
    out = home / "out.txt"
    env = dict(os.environ, OUT=str(out), HOME=str(home), NVIM_LOG_FILE=os.devnull, SHELL="/bin/sh")
    env.pop("VIMRUNTIME", None)
    if binary != ORACLE:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(binary), "-u", "NONE", "-i", "NONE", "-n", "--headless", "-S", str(script)],
        cwd=home, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180,
    )
    if not out.is_file():
        return [f"no result: rc={proc.returncode} {proc.stderr[-400:]}"]
    return out.read_text().splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    if not ORACLE.is_file():
        print(f"FAIL: nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="cursormoved-") as tmp:
        root = Path(tmp).resolve()
        got = run(binary, root / "rvim")
        want = run(ORACLE, root / "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if bad or len(got) != len(want):
        print(f"[FAIL] {len(bad)} of {len(want)} differ ({len(got)} rows from rvim)")
        for g, w in bad[:40]:
            print(f"  rvim {g}\n  nvim {w}")
        return 1
    print(f"line_command_cursormoved_parity: {len(want)}/{len(want)} match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

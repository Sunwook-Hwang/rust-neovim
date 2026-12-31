"""on_lines/on_bytes report the size the replaced lines had, as nvim 0.12.6 does.

A line that was just edited lives in the memline cache; its data block still holds the text from
before the edit. rvim counted the block's text when it replaced such a line, so undoing typed text
reported the size of the restored line. Every listed command runs right after an
edit that leaves the line in the cache, on one-line and longer buffers.

Usage: on_lines_deleted_size_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
local api, out = vim.api, {}
local texts = {
  one = { 'ab' }, two = { 'ab', 'zz' }, wide = { '한글 😀 é', 'b', '3 c' }, empty = { '' },
  long = { ('x'):rep(3000), 'b', ('y'):rep(900), 'c' },
}
-- Each entry edits the cursor's line first, so that the next command replaces a cached line.
local cases = {
  { 'undo insert', 'ifoo<Esc>', 'u' }, { 'redo insert', 'ifoo<Esc>u', '<C-r>' },
  { 'undo redo undo', 'ifoo<Esc>u<C-r>', 'u' }, { 'U', 'ifoo<Esc>', 'U' }, { 'U twice', 'ifoo<Esc>U', 'U' },
  { 'undo wide', 'a나😀<Esc>', 'u' }, { 'undo x', 'x', 'u' }, { 'undo r', 'ry', 'u' },
  { 'undo open', 'onew<Esc>', 'u' }, { 'undo dd', 'dd', 'u' }, { 'undo dG', 'ggdG', 'u' },
  { 'undo J', 'J', 'u' }, { 'undo cc', 'ccnew text<Esc>', 'u' }, { 'undo two', 'ia<Esc>jib<Esc>', 'uu' },
  { 'undo all lines', ':%s/^/new /<CR>', 'u' }, { 'redo all lines', ':%s/^/new /<CR>u', '<C-r>' },
  { 'r', 'ifoo<Esc>', 'rZ' }, { 'x', 'ifoo<Esc>', 'x' }, { 'tilde', 'ifoo<Esc>', '~' },
  { 'J', 'ifoo<Esc>', 'J' }, { 'dd', 'ifoo<Esc>', 'dd' }, { 'yyp', 'ifoo<Esc>', 'yyp' },
  { 'indent', 'ifoo<Esc>', '>>' }, { 'g??', 'ifoo<Esc>', 'g??' }, { 'gqq', 'ifoo bar<Esc>', 'gqq' },
  { 'D', 'ifoo<Esc>', 'D' }, { 'C', 'ifoo<Esc>', 'Cq<Esc>' }, { 'S', 'ifoo<Esc>', 'Sq<Esc>' },
  { 'R', 'ifoo<Esc>', '0Rqqqqqqqqqq<Esc>' }, { 'P', 'ifoo<Esc>', '"=\'zz\'<CR>P' }, { '^A', 'i7<Esc>', '<C-a>' },
  { 'I', 'ifoo<Esc>', 'Izz<Esc>' }, { 'A split', 'ifoo<Esc>', 'Azz<CR>yy<Esc>' }, { 'dot', 'ifoo<Esc>', '.' },
  { ':s', 'ifoo<Esc>', ':s/o/0/g<CR>' }, { ':s shorter', 'ifoo<Esc>', ':s/fo*/f/<CR>' },
  { ':s same', 'ifoo<Esc>', ':s/foo/bar/<CR>' }, { ':d', 'ifoo<Esc>', ':d<CR>' },
  { ':m', 'ifoo<Esc>', ':m0<CR>' }, { ':t', 'ifoo<Esc>', ':t0<CR>' }, { ':%d', 'ifoo<Esc>', ':%d<CR>' },
  { ':sort', 'ifoo<Esc>', ':sort<CR>' }, { ':retab', 'i<C-v><Tab>foo<Esc>', ':set et<bar>retab<CR>' },
  { 'setline', 'ifoo<Esc>', ':call setline(1, "q")<CR>' },
  { 'setline same', 'ifoo<Esc>', ':call setline(1, getline(1))<CR>' },
  { 'setline long', 'ifoo<Esc>', ':call setline(1, repeat("q", 5000))<CR>' },
  { 'set_lines', 'ifoo<Esc>', ':lua vim.api.nvim_buf_set_lines(0, 0, 1, true, {"é"})<CR>' },
  { 'set_lines all', 'ifoo<Esc>', ':lua vim.api.nvim_buf_set_lines(0, 0, -1, true, {"é"})<CR>' },
  { 'set_text', 'ifoo<Esc>', ':lua vim.api.nvim_buf_set_text(0, 0, 0, 0, 1, {"é", "x"})<CR>' },
  { 'other line', 'ifoo<Esc>', ':call setline(line("$"), "last")<CR>' },
  { 'undo after flush', 'ifoo<Esc>:call getline(1, "$")<CR>', 'u' },
}
local log
for _, name in ipairs({ 'one', 'two', 'wide', 'empty', 'long' }) do
  for _, case in ipairs(cases) do
    vim.cmd('silent! enew! | set noet sw=8 cpo-=u')
    api.nvim_buf_set_lines(0, 0, -1, false, texts[name])
    vim.cmd('let &ul=&ul')
    log = {}
    api.nvim_buf_attach(0, false, {
      utf_sizes = true,
      on_lines = function(_, _, _, first, last, new, bytes, points, units)
        log[#log + 1] = ('L%d,%d,%d:%d,%d,%d'):format(first, last, new, bytes, points, units)
      end,
      on_bytes = function(_, _, _, ...) log[#log + 1] = 'B' .. table.concat({ ... }, ',') end,
    })
    local function keys(text)
      log[#log + 1] = '|'
      api.nvim_feedkeys(vim.keycode(text), 'xt', false)
    end
    keys(case[2])
    keys(case[3])
    log[#log + 1] = 'lines ' .. #table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '\n')
    out[#out + 1] = name .. ' ' .. case[1] .. ': ' .. table.concat(log, ' ')
  end
end
vim.fn.writefile(out, vim.env.PARITY_OUT)
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.lua"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=120, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want) or len(want) < 200:
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:40]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"on_lines_deleted_size_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())

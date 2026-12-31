"""Fold levels after fold commands and edits, for folds that are computed from the text.

A change computes the levels again only from the changed line to where the old folds end. nvim 0.12.6
reads that end from the fold list even below its last fold, where the list has a free slot that is
zero or holds a fold that was removed; without it the lines below kept a stale level (#246: `zfG`,
`3zF`, `zd`, `zd`). Random buffers and commands, with foldmethod=marker and foldmethod=expr.

Usage: fold_marker_recompute_parity.py [rvi-binary]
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
math.randomseed(246)
local function rnd(n) return math.random(0, n - 1) end
local pieces = { 'plain', '', '{{{', '}}}', '{{{1', '}}}1', '{{{2', 'a {{{', 'x {{{2 y', ' t{{{3', '}}}2', '{{{1}}}', 'z' }
local commands = {
  marker = { 'zd', 'zd', 'zd', 'zD', 'zfG', 'zfj', '3zF', 'zF', 'dd', 'yyp', 'x', 'zE', 'u', 'zfk', '2zfj', 'A {{{\27', 'A }}}\27' },
  expr = { 'dd', '3dd', 'yyp', 'x', 'x', 'u', 'zo', 'zc', 'zO', 'A {{{\27', 'A }}}\27', 'I{{{1\27', ':1move $\13', ':$move 0\13', 'J' },
}
-- "a1", "s1" and "=" depend on the line above.
function _G.Level(line)
  local text = vim.fn.getline(line)
  local digit = text:match('%d')
  if text:find('{{{', 1, true) then return digit and '>' .. digit or 'a1' end
  if text:find('}}}', 1, true) then return digit and '<' .. digit or 's1' end
  return '='
end
local function levels()
  local all = {}
  for line = 1, vim.fn.line('$') do all[line] = vim.fn.foldlevel(line) .. (vim.fn.foldclosed(line) > 0 and 'c' or '') end
  return table.concat(all, ' ')
end
local out = {}
local function buffer(lines)
  vim.cmd('silent! enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
end
local function run(keys)
  pcall(vim.fn.feedkeys, keys, 'xt')
  out[#out + 1] = vim.fn.keytrans(keys) .. ' at ' .. vim.fn.line('.') .. ': ' .. levels()
end
vim.cmd('set shiftwidth=2 foldminlines=1 foldnestmax=20 foldexpr=v:lua.Level(v:lnum) noswapfile')
vim.cmd('set foldmethod=marker foldlevel=1')
buffer({ 'plain', ' t{{{3', 'a {{{', 'z', ' t{{{3', 'plain', '{{{1', '', ' t{{{3', '{{{1', '}}}1', '', 'x {{{2 y', '}}}1', 'x {{{2 y' })
for _, keys in ipairs({ 'zfG', '3zF', 'zd', 'zd' }) do run(keys) end
for _, method in ipairs({ 'marker', 'expr' }) do
  for case = 1, 4000 do
    vim.cmd('set foldmethod=' .. method .. ' foldlevel=' .. rnd(4))
    local lines = {}
    for i = 1, 6 + rnd(12) do lines[i] = pieces[1 + rnd(#pieces)] end
    buffer(lines)
    out[#out + 1] = method .. ' ' .. case .. ': ' .. table.concat(lines, '|')
    for _ = 1, 5 do
      vim.fn.cursor(1 + rnd(vim.fn.line('$')), 1)
      run(commands[method][1 + rnd(#commands[method])])
    end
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
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-l", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=200, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [i for i, (g, w) in enumerate(zip(got, want)) if g != w]
    for i in bad[:5]:
        print("\n".join(want[max(0, i - 5) : i]) + f"\n  rvi:  {got[i]}\n  nvim: {want[i]}")
    print(f"fold_marker_recompute_parity: {len(want) - len(bad)}/{len(want)} answers match")
    return 1 if bad or len(got) != len(want) else 0


if __name__ == "__main__":
    sys.exit(main())

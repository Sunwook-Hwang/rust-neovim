"""CTRL-X inside every CTRL-X completion mode leads where it does in nvim 0.12.6.

After CTRL-X CTRL-V CTRL-X a second CTRL-X left command-line completion in rvim, and the next
completion key was taken for a wrong mode. All pairs and chains of CTRL-X modes
run here; mode, matches, text and cursor are compared after every key.

Usage: ctrl_x_mode_chain_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
local api, out = vim.api, {}
vim.cmd([[
func! Omni(findstart, base)
  return a:findstart ? col('.') - 1 : ['omni1', 'omni2']
endfunc
func! User(findstart, base)
  return a:findstart ? col('.') - 1 : ['user1', 'user2']
endfunc
]])
vim.fn.writefile({ 'let' }, 'words')
vim.fn.writefile({ 'letag\twords\t1' }, 'tags')
vim.o.dictionary, vim.o.thesaurus = 'words', 'words'
vim.o.visualbell, vim.o.belloff = false, 'all'
local modes = {
  '<C-n>', '<C-p>', '<C-l>', '<C-f>', '<C-]>', '<C-i>', '<C-v>', '<C-q>', '<C-u>', '<C-o>', '<C-k>',
  '<C-e>', '<C-y>', '<C-z>', '<C-r>', '<Space>', '<CR>', '<Down>', '<C-x>',
}
-- CTRL-D, 's' and other keys are left out: their error message waits a second each time.
local cases = {}
for _, first in ipairs({ '<C-n>', '<C-l>', '<C-f>', '<C-]>', '<C-v>', '<C-u>', '<C-o>', '<C-e>', '<C-z>', '<C-x>' }) do
  for _, second in ipairs(modes) do
    cases[#cases + 1] = { '<C-x>' .. first, '<C-x>', second, '<C-n>', 'q' }
    if first == '<C-v>' then
      cases[#cases + 1] = { '<C-x>' .. first, '<C-x>', '<C-x>', second, '<C-y>', 'q' }
      cases[#cases + 1] = { '<C-x>' .. first, '<C-n>', '<C-x>', '<C-x>', '<C-x>', second, 'q' }
      cases[#cases + 1] = { '<C-x>' .. first, '<C-x>', '<C-v>', '<C-x>', second, '<C-p>', 'q' }
    end
  end
end
function _G.State()
  local info = vim.fn.complete_info({ 'items', 'selected', 'mode' })
  local items = info.items or {}
  _G.log[#_G.log + 1] = table.concat({ info.mode, info.selected, #items, (items[1] or {}).word or '',
    api.nvim_get_current_line(), vim.fn.col('.'), vim.fn.mode(1) }, ',')
end
for t, text in ipairs({ '', 'let' }) do
  for _, case in ipairs(cases) do
    vim.cmd('silent! enew!')
    vim.bo.omnifunc, vim.bo.completefunc = 'Omni', 'User'
    api.nvim_buf_set_lines(0, 0, -1, false, { 'letter lets', '' })
    _G.log = {}
    local all = 'Go' .. text .. table.concat(case, '<Cmd>lua State()<CR>') .. '<Cmd>lua State()<CR>'
    api.nvim_feedkeys(vim.keycode(all), 'xt', false)
    api.nvim_feedkeys(vim.keycode('<Esc>'), 'xt', false)
    out[#out + 1] = ('text %d, %s: %s => %s'):format(t, table.concat(case, ' '), table.concat(_G.log, ' ; '),
      table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '|'))
  end
end
vim.fn.writefile(vim.split(table.concat(out, '\n'), '\n'), vim.env.PARITY_OUT)
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / f"{tag}.lua"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    home = tmp / tag
    home.mkdir()
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, home, PARITY_OUT=str(out)),
        cwd=home, timeout=240, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        with ThreadPoolExecutor(2) as pool:
            got, want = pool.map(lambda job: run(job[1], tmp, job[0]), (("rvi", rvi), ("nvim", ORACLE)))
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want) or len(want) < 400:
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:40]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"ctrl_x_mode_chain_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())

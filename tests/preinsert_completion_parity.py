"""Insert completion with 'completeopt' preinsert offers and inserts what nvim 0.12.6 does.

rvim left the typed word out of the matches whenever it was found; nvim does so only where the
word ends its line, so CTRL-N CTRL-Y inserted another word. The screen text, the
matches and the cursor are compared after every key.

Usage: preinsert_completion_parity.py [rvi-binary]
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
local texts = {
  { 'fob fobx foby' }, { 'fob  ', 'fobx fob, fob' }, { 'Fob fobX FOB' }, { 'fob one two', 'fob one', 'fob' },
  { '  fob x', 'fob x y', '\tfob 한글 한글말 한' },
}
local options = {
  { 'menuone,preinsert' }, { 'menuone,preinsert', ignorecase = true }, { 'menu,preinsert' },
  { 'menuone,preinsert,noselect' }, { 'menuone,preinsert,fuzzy' }, { 'menuone,longest' },
  { 'menuone,preinsert', autocomplete = true }, { 'menuone,longest', autocomplete = true },
}
local keys = {
  { 'ofob', '<C-n>', '<C-y>' }, { 'ofob', '<C-p>', '<C-y>' }, { 'ofo', '<C-n>', '<C-n>', '<C-y>' },
  { 'ofo', '<C-n>', 'b', '<C-y>' }, { 'ofo', '<C-n>', 'b', 'x', '<BS>', '<C-e>' }, { 'ofob', '<C-n>', '<C-n>', '<C-n>', '<Esc>' },
  { 'ofob', '<C-x><C-n>', '<C-x><C-n>', '<C-y>' }, { 'ofob', '<C-x><C-l>', '<C-y>' }, { 'ofob', '<C-x><C-l>', '<C-x><C-l>', '<C-y>' },
  { 'Ofob', '<C-x><C-p>', '<C-y>' }, { 'o한', '<C-n>', '<C-y>' }, { 'ofob', '<C-n>', ' ', 'z' }, { 'ofob', '<C-n>', '<CR>' },
  { 'ofo', '<C-n>', '<C-w>' }, { 'ofo', '<C-n>', '<C-u>' }, { 'ofo', '<C-n>', '<Del>' }, { 'ofo', '<C-n>', '<Down>', '<C-y>' },
  { 'offob', '<Left><Left>', '<C-n>', '<C-y>' }, { 'o', '<C-n>', '<C-y>' }, { 'ofo', '<C-n>', '<C-r>=1<CR>' },
}
function _G.State()
  local info = vim.fn.complete_info({ 'items', 'selected', 'preinserted_text', 'mode' })
  local words = vim.tbl_map(function(item) return item.word end, info.items or {})
  _G.log[#_G.log + 1] = table.concat({ info.mode, info.selected, table.concat(words, '/'),
    info.preinserted_text or '', api.nvim_get_current_line(), vim.fn.col('.') }, ',')
end
for o, option in ipairs(options) do
  for t, text in ipairs(texts) do
    for _, sequence in ipairs(keys) do
      vim.cmd('silent! enew!')
      vim.o.completeopt, vim.o.infercase = option[1], false
      vim.o.ignorecase, vim.o.autocomplete = option.ignorecase or false, option.autocomplete or false
      api.nvim_buf_set_lines(0, 0, -1, false, text)
      _G.log = {}
      local all = table.concat(sequence, '<Cmd>lua State()<CR>') .. '<Cmd>lua State()<CR>'
      api.nvim_feedkeys(vim.keycode(all), 'xt', false)
      out[#out + 1] = ('option %d %s, text %d, %s: %s => %s'):format(o, option[1], t,
        table.concat(sequence, ' '), table.concat(_G.log, ' ; '),
        table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '|'))
    end
  end
end
vim.fn.writefile(vim.split(table.concat(out, '\n'), '\n'), vim.env.PARITY_OUT)
vim.cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / f"{tag}.lua"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=240, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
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
    if len(got) != len(want) or len(want) < 800:
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:40]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"preinsert_completion_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())

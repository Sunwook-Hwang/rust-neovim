#!/usr/bin/env python3
"""Screen heights and columns of random lines: rvim against the pinned nvim.

Usage: line_height_parity.py [rvi-binary]

Lines of 0 to 200 bytes (plain ASCII, with tabs, control, combining and double-width characters, the
odd character at every distance from the end of a group of eight bytes) are measured in windows of
several widths and heights and with the options that change the text area. Where the cursor and the
top line end up after scrolling and appending depends on the same heights.
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SCRIPT = r"""
local fn, api, out = vim.fn, vim.api, {}
local seed = 11
local function rnd(n) seed = seed * 16807 % 2147483647 return seed % n end
local odd = { '\t', '\1', '\127', 'é', 'e\204\129', '漢', '\255', ' ', '~', '😀' }
local lines = {}
for len = 0, 200 do
  local plain = {}
  for i = 1, len do plain[i] = string.char(32 + rnd(95)) end
  lines[#lines + 1] = table.concat(plain)
  plain[rnd(len + 1) + 1] = odd[rnd(#odd) + 1]
  lines[#lines + 1] = table.concat(plain)
end
api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.cmd('set nostartofline laststatus=0 display=')
local options = {
  '', 'number', 'number cpoptions+=n', 'number relativenumber cpoptions+=n foldcolumn=2', 'foldcolumn=auto:3 signcolumn=yes:2',
  'list', 'list listchars=eol:$,tab:>-,space:.', 'linebreak', 'breakindent showbreak=>>', 'showbreak=+++ number cpoptions+=n',
  'nowrap', 'smoothscroll scrolloff=3', 'statuscolumn=%l: number cpoptions+=n', 'tabstop=3 display=uhex', 'vartabstop=4,7,3',
}
for _, option in ipairs(options) do
  vim.cmd('silent! only | setlocal scrolloff=0')
  if option ~= '' then vim.cmd('set ' .. option) end
  for _, size in ipairs({ { 80, 23 }, { 17, 9 }, { 33, 4 }, { 8, 3 }, { 3, 2 } }) do
    vim.cmd('silent! only | vnew | wincmd p')
    vim.cmd(('vertical resize %d | resize %d'):format(size[1], size[2]))
    local heights = {}
    for l = 1, #lines do heights[l] = api.nvim_win_text_height(0, { start_row = l - 1, end_row = l - 1 }).all end
    out[#out + 1] = ('%s %d heights %s'):format(option, size[1], table.concat(heights, ' '))
    for _ = 1, 25 do
      local l = rnd(#lines) + 1
      fn.cursor(l, rnd(#lines[l] + 1) + 1)
      vim.cmd('normal! ' .. ({ 'zt', 'zb', 'zz', '\5', '\25', '\4', '\21', 'j', 'gj', 'gk' })[rnd(10) + 1])
      local view = fn.winsaveview()
      out[#out + 1] = ('%s %d view %d %d %d %d %d'):format(option, size[1], view.lnum, view.topline, view.skipcol, fn.winline(), fn.wincol())
    end
    fn.cursor(1, 1)
    for i = 1, 12 do fn.append(0, ('x'):rep(i * 5)) end
    out[#out + 1] = ('%s %d append %d %d %d'):format(option, size[1], fn.line('w0'), fn.line('w$'), fn.winline())
    vim.cmd('silent undo')
  end
  vim.cmd('set number& relativenumber& cpoptions& foldcolumn& signcolumn& list& listchars& linebreak& breakindent& showbreak& wrap& smoothscroll& scrolloff& statuscolumn& tabstop& vartabstop& display=')
end
fn.writefile(out, 'out.txt')
vim.cmd('qa!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "s.lua").write_text(SCRIPT)
        cmd = [str(binary), "-n", "--clean", "--headless", "-S", "s.lua", "-c", "cquit"]
        try:
            done = subprocess.run(cmd, env=editor_env(binary, tmp), cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=240)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        out = Path(tmp) / "out.txt"
        return out.read_text().splitlines() if out.exists() else [f"NO OUTPUT {done.stderr[-300:]}"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    got, want = run(rvi), run(ORACLE)
    fails = [f"FAIL\n  rvi ={g[:300]}\n  nvim={w[:300]}" for g, w in zip(got, want) if g != w]
    if len(want) < 1000 or len(got) != len(want):
        fails.append(f"FAIL {len(got)} results, the oracle gave {len(want)}: {want[-1:]}")
    print("\n".join([*fails[:8], f"line_height_parity: {len(want)} results, {len(fails)} failures"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())

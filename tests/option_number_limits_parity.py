#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for numbers at the limits of 32 and 64 bits inside options.

The user can write any number into 'breakindentopt', 'cinoptions', 'vartabstop', 'completeopt'-like
lists and their siblings. nvim keeps the low 32 bits of some of them, takes a default for others and
refuses the rest. The value, the message, the indent and the screen are those of nvim, and no build
of rvim stops: nvim itself aborts for a `shift:`, `min:`, 'cinoptions', 'spellsuggest' or
'colorcolumn' number that does not fit 64 bits, so those have no oracle and only must not end rvim.

usage: option_number_limits_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

NUMBERS = ["2147483646", "2147483647", "2147483648", "4294967295", "4294967296", "4294967297",
           "99999999999", "9223372036854775807"]
NUMBERS += [f"-{n}" for n in NUMBERS]
BEYOND = ["9223372036854775808", "99999999999999999999", "-9223372036854775808",
          "-99999999999999999999"]
OPTIONS = [
    "breakindentopt=shift:N", "breakindentopt=min:N", "breakindentopt=sbr,shift:N", "breakindentopt=list:N",
    "breakindentopt=column:N", "breakindentopt=min:N,shift:N,sbr,list:N", "showbreak=N", "shiftwidth=N",
    "tabstop=N", "softtabstop=N", "vartabstop=N", "vartabstop=4,N", "varsofttabstop=4,N", "cinoptions=>N",
    "cinoptions=(0,uN,#N", "cinoptions=:N,=N,gN,hN", "colorcolumn=N", "colorcolumn=+N", "complete=.^N,w",
    "guicursor=n:verN-blinkonN", "mousescroll=ver:N", "mousescroll=hor:N", "spellsuggest=N", "spellsuggest=timeout:N",
    "diffopt=context:N", "diffopt=foldcolumn:N", "foldcolumn=auto:N", "signcolumn=auto:N", "scrolloff=N",
    "sidescrolloff=N", "textwidth=N", "wrapmargin=N", "undolevels=N", "shada='N,<N,sN", "pumheight=N", "winblend=N",
    "listchars=leadmultispace:N", "fillchars=fold:N", "whichwrap=N", "numberwidth=N", "titlelen=N",
]

PROBE = """
local out = {}
vim.o.columns, vim.o.lines = 60, 16
local function text(row)
  local cells = {}
  for col = 1, 60 do cells[col] = vim.fn.screenstring(row, col) end
  return (table.concat(cells):gsub('%s+$', ''))
end
for _, setting in ipairs(vim.json.decode(SETTINGS)) do
  local name = setting:match('^%a+')
  vim.cmd('silent! only! | set all& | set noswapfile bufhidden=wipe | enew! | set nomore breakindent wrap linebreak showbreak=> laststatus=0')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    '\\tabc def ' .. ('word '):rep(24), 'if (a,', 'b)', 'c = d', '  1. x ' .. ('word '):rep(30),
  })
  local ok, err = pcall(vim.api.nvim_command, 'set ' .. setting)
  local result = { setting, ok, err, vim.o[name], vim.fn.shiftwidth() }
  vim.cmd('redraw!')
  for _, lnum in ipairs({ 3, 4 }) do result[#result + 1] = vim.fn.cindent(lnum) end
  for row = 1, 12 do result[#result + 1] = text(row) end
  out[#out + 1] = result
end
io.stdout:write('PROBE=' .. vim.json.encode(out) .. '\\n')
vim.cmd('qa!')
"""


def run(binary: Path, settings: list[str]) -> list:
    with tempfile.TemporaryDirectory(prefix="option-limits-") as home:
        probe = Path(home) / "probe.lua"
        probe.write_text(PROBE.replace("SETTINGS", f"[==[{json.dumps(settings)}]==]"), encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {probe}", "-c", "cquit"],
            env=editor_env(binary, home), cwd=home, capture_output=True, text=True, timeout=300,
        )
    for line in (result.stdout + result.stderr).splitlines():
        if "PROBE=" in line:
            return json.loads(line.split("PROBE=", 1)[1])
    raise SystemExit(f"FAIL: {binary}: no result, exit {result.returncode}\n{result.stderr[-2000:]}")


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    settings = [option.replace("N", number) for option in OPTIONS for number in NUMBERS]
    failed = 0
    for want, got in zip(run(oracle_path(), settings), run(binary, settings), strict=True):
        if want != got:
            failed += 1
            print(f"{want[0]}\n  nvim {want[1:]}\n  rvim {got[1:]}")
    beyond = [option.replace("N", number) for option in OPTIONS for number in BEYOND]
    assert len(run(binary, beyond)) == len(beyond)
    if failed:
        raise SystemExit(f"FAIL: {failed} of {len(settings)}")
    print(f"PASS: {len(settings)} settings as in nvim, {len(beyond)} beyond 64 bits do not stop rvim")


if __name__ == "__main__":
    main()

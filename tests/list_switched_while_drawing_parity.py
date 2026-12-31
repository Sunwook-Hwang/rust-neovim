#!/usr/bin/env python3
"""Code of the user that switches 'list', or changes 'listchars', while a line is drawn.

nvim finds the blanks around the text of a line when it starts with it, and shows them with the
characters of 'listchars' to its end, also when 'list' is off meanwhile. The characters and the
attributes of all cells are the same here, after that redraw and after the next one.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local fn, api, cmd, out = vim.fn, vim.api, vim.cmd, {}
local ns = api.nvim_create_namespace('p')
local chars = { 'space:.,multispace:123,lead:_,leadmultispace:AB,trail:~,eol:$', 'lead:_,trail:~,tab:>-', 'leadmultispace:ABC,space:.', 'trail:~,nbsp:+', 'multispace:xy,leadtab:<->,tab:>-', 'space:.,lead:_', 'tab:>-,eol:$,extends:>,precedes:<' }
local text = { '   one  two   three   ', '\t  a \t b\194\160 c \t ', '      ', ' x' .. ('  y z'):rep(9) .. '   ', 'plain', '  \195\169  \204\129 k  ' }
local changes = { off = 'set nolist', on = 'set list', other = 'set lcs=space:s,trail:t,lead:l,leadmultispace:mn,tab:uv', none = 'set lcs=' }
for _, lcs in ipairs(chars) do for name, change in vim.spairs(changes) do for _, hook in ipairs { 'statuscolumn', 'on_line', 'on_range' } do for _, at in ipairs { 1, 2, 4 } do for _, second in ipairs { false, true } do for _, more in ipairs { '', 'setl lbr sbr=+', 'setl nowrap', 'setl bri cul cole=1', 'syn match A /o/ | setl spell' } do
  cmd('silent! %bwipe! | set all& noswapfile shm+=I lines=14 columns=30 | syntax clear')
  api.nvim_set_decoration_provider(ns, {})
  api.nvim_buf_set_lines(0, 0, -1, false, text) vim.o.listchars = lcs vim.o.list = name ~= 'on' cmd(more)
  local armed = false
  local function hit(line, first)
    if armed and line == at and first ~= second then armed = false cmd(change) end
    return ''
  end
  function _G.Column() return hit(vim.v.lnum, vim.v.virtnum == 0) .. vim.v.lnum .. ' ' end
  if hook == 'statuscolumn' then vim.wo.statuscolumn = '%!v:lua.Column()'
  elseif not second then api.nvim_set_decoration_provider(ns, { [hook] = function(_, _, _, row) hit(row + 1, true) end }) end
  if hook == 'statuscolumn' or not second then
    cmd('redraw') armed = true cmd('redraw!') armed = false
    for _, look in ipairs { '', 'redraw' } do
      cmd(look) local rows = {}
      for r = 1, 13 do local cells = {} for c = 1, 30 do cells[c] = fn.screenstring(r, c) .. ':' .. fn.screenattr(r, c) end rows[r] = table.concat(cells, ' ') end
      out[#out + 1] = table.concat({ lcs, name, hook, at, tostring(second), more, look }, ' | ') .. ' => ' .. table.concat(rows, ' / ')
    end
  end
end end end end end end
fn.writefile(out, 'result') cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder).resolve()
        (home / "s.lua").write_text(SCRIPT)
        command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.lua"]
        subprocess.run(command, env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
        return (home / "result").read_text().splitlines()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    ours, theirs = run(str(Path(parser.parse_args().binary).absolute())), run(str(oracle_path()))
    failed = [pair for pair in zip(theirs, ours) if pair[0] != pair[1]]
    for want, got in failed[:12]:
        name, _, want = want.partition(" => ")
        rows = zip(want.split(" / "), got.partition(" => ")[2].split(" / "))
        row, (want, got) = next((i, pair) for i, pair in enumerate(rows, 1) if pair[0] != pair[1])
        print(f"FAIL {name}, row {row}\n  nvim {want}\n  rvim {got}")
    print(f"{len(theirs)} screens, {len(failed)} differ")
    return 1 if failed or len(ours) != len(theirs) else 0


if __name__ == "__main__":
    sys.exit(main())

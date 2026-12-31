#!/usr/bin/env python3
"""Parity regression test for Wave 5 Safe Rust UI/display refactors.

Verifies against the pinned Neovim 0.12.6 oracle:
1. Nested `nvim_eval_statusline()` re-entrancy inside `%{...}` and `%!...` with
   `highlights = true` (guards against StatusBuilder aliasing/corruption),
   builder growth (>20 items), and statuscolumn evaluation after oversized format.
2. `:hi clear` followed by custom highlight definitions, hex/cterm formatting,
   color name lookup, and link resolution.
3. Syntax cluster `add=`/`remove=`, region `matchgroup=`/`start=`/`skip=`/`end=`
   (including multiple start/end patterns), keywords, regex `contains=`, and
   `syntax sync` (`ccomment`, `minlines`, `maxlines`, `linebreaks`, `linecont`).
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim  # noqa: E402
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

PROBE_LUA = r"""
local out = {}

-- 1. :hi clear + redefinition + hex/cterm/link/exists parity
vim.cmd('hi clear')
vim.cmd('hi Wave5A guifg=#12ab34 guibg=#abcdef ctermfg=123 ctermbg=45 gui=bold,italic')
vim.cmd('hi Wave5B guifg=YellowGreen guibg=#00ff88 gui=underline')
vim.cmd('hi link Wave5Link Wave5A')
out.hl = {
  a = vim.api.nvim_get_hl(0, { name = 'Wave5A' }),
  b = vim.api.nvim_get_hl(0, { name = 'Wave5B' }),
  link = vim.api.nvim_get_hl(0, { name = 'Wave5Link', link = true }),
  resolved = vim.api.nvim_get_hl(0, { name = 'Wave5Link', link = false }),
  exists = { vim.fn.hlexists('Wave5A'), vim.fn.hlexists('Wave5Missing999') },
  fg_gui = vim.fn.synIDattr(vim.fn.hlID('Wave5A'), 'fg#', 'gui'),
  fg_cterm = vim.fn.synIDattr(vim.fn.hlID('Wave5A'), 'fg', 'cterm'),
}

-- 2. Nested nvim_eval_statusline() inside %{...} and %!... + builder growth + statuscolumn
_G.wave5_inner_stl = function()
  local inner = vim.api.nvim_eval_statusline('%#Wave5B#INNER:%l/%L', { highlights = true })
  return inner.str .. ':' .. tostring(#inner.highlights)
end
_G.wave5_bang_stl = function()
  local nested = vim.api.nvim_eval_statusline(
    '%#Wave5A#[%{v:lua.wave5_inner_stl()}]%#Wave5B#END',
    { highlights = true }
  )
  return '%#Wave5A#BANG(' .. nested.str .. '):' .. tostring(#nested.highlights)
end

vim.cmd('enew!')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  'local x = "hello \\"world\\"" -- comment',
  'if x == 123 then return \'ok\' end',
})

out.stl_nested_expr = vim.api.nvim_eval_statusline(
  '%#Wave5A#OUTER_L:%{v:lua.wave5_inner_stl()}:%#Wave5B#OUTER_R',
  { highlights = true }
)
out.stl_nested_bang = vim.api.nvim_eval_statusline(
  '%!v:lua.wave5_bang_stl()',
  { highlights = true }
)
out.stl_many_items = vim.api.nvim_eval_statusline(
  string.rep('%#Wave5A#x', 45),
  { highlights = true }
)
-- Exercise oversized (>8192) statuscolumn format followed by normal statuscolumn
local big_fmt = string.rep('a', 9000) .. '%l'
out.stc_big_len = #vim.api.nvim_eval_statusline(big_fmt, { use_statuscol_lnum = 1 }).str
out.stc_after_big = vim.api.nvim_eval_statusline('%#Wave5A#%l %r ', {
  use_statuscol_lnum = 1,
  highlights = true,
})

-- 3. Syntax cluster/region/keyword/regex contains/sync parity
vim.cmd('syntax clear')
vim.cmd('syntax case match')
vim.cmd('syntax keyword W5Kw local if then return end')
vim.cmd('syntax match W5Num /\\<\\d\\+\\>/')
vim.cmd('syntax region W5Str matchgroup=W5Quote start=/"/ skip=/\\\\"/ end=/"/ start=/\'/ end=/\'/')
vim.cmd('syntax match W5Comment /--.*$/')
vim.cmd('syntax cluster W5Cluster add=W5Kw,W5Num')
vim.cmd('syntax cluster W5Cluster remove=W5Num')
vim.cmd('syntax match W5Container /foo/ contains=@W5Cluster,W5.*')
vim.cmd('syntax sync minlines=20 maxlines=100 linebreaks=2')
vim.cmd('syntax sync ccomment')
vim.cmd('syntax sync linecont /\\\\$/')

local syn_rows = {}
for lnum = 1, 2 do
  local line = vim.fn.getline(lnum)
  local row = {}
  for col = 1, #line do
    row[col] = vim.fn.synIDattr(vim.fn.synID(lnum, col, 1), 'name')
  end
  syn_rows[lnum] = row
end
out.syn_rows = syn_rows

vim.fn.writefile({ vim.json.encode(out) }, os.getenv('WAVE5_PARITY_OUT'))
"""


def run_probe(binary: str, runtime: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="wave5-parity-") as tmp:
        lua_path = Path(tmp) / "probe.lua"
        out_path = Path(tmp) / "out.json"
        lua_path.write_text(PROBE_LUA, encoding="utf-8")
        env = editor_env(binary)
        env["VIMRUNTIME"] = str(runtime)
        env["WAVE5_PARITY_OUT"] = str(out_path)
        proc = subprocess.run(
            [binary, "--clean", "-i", "NONE", "--headless", "-c", f"luafile {lua_path}", "-c", "qa!"],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        if proc.returncode != 0 or not out_path.exists():
            raise RuntimeError(f"{binary} failed (rc={proc.returncode}): {proc.stderr}")
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    rvim = resolve_binary(sys.argv)
    oracle = pinned_nvim()
    with tempfile.TemporaryDirectory(prefix="wave5-rt-") as rt_tmp:
        runtime = merged_runtime(Path(rt_tmp))
        got = run_probe(rvim, runtime)
        exp = run_probe(oracle, runtime)
    if got != exp:
        for k in sorted(set(got) | set(exp)):
            if got.get(k) != exp.get(k):
                print(f"DIFF [{k}]:\n  oracle={exp.get(k)!r}\n  rvim  ={got.get(k)!r}")
        return 1
    print("PASS: tests/ui_wave5_safe_rust_parity.py (nested statusline + hi clear + syntax cluster/region parity ok)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

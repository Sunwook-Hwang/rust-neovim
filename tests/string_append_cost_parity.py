#!/usr/bin/env python3
"""`.=` appends to a string as nvim 0.12.6 does: the same result, and not more work (#582).

Each append made two copies of the whole string more than nvim's, so a loop of 200000 appends did
seven times its work. The operator now grows the string it owns. `let s.=x` grows the variable itself
in nvim, `let s .= x` a copy that it puts back; both grow the variable here, so the first may cost
what it costs in nvim and the second less. usage: string_append_cost_parity.py [binary]; the work part
needs an optimized binary.
"""

import os
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
LIMIT = 1.2
# Lower limits, for loops where the walk over a long string is nearly all of the work.
LIMITS = {"s.=x, no space, long": 1.02, "s .= x, long": 0.7}

# Statements after which `r` is compared, or the error they raise.
RESULTS = [
    "let r = 'a' | let r .= 'b'",
    "let r = '' | let r .= ''",
    "let r = 'a' | let r ..= 'b' | let r .= r | let r .= r .. r",
    "let r = v:_null_string | let r .= 'b'",
    "let r = 'a' | let r .= v:_null_string",
    "let r = 12 | let r .= 'b' | let r .= 3",
    "let r = 12 | let r .= 3 | let r += 1",
    "let r = 'a' | let r .= -9223372036854775807",
    "let r = 'a' | let r .= 1.5",
    "let r = 1.5 | let r .= 'a'",
    "let r = 'a' | let r .= [1]",
    "let r = 'a' | let r .= {}",
    "let r = 'a' | let r .= v:true",
    "let r = 'a' | let r .= v:null",
    "let r = 'a' | let r .= function('tr')",
    "let r = 'a' | let r .= 0z01",
    "let r = [1] | let r .= 'a'",
    "let r = {} | let r .= 'a'",
    "let r = 0z01 | let r .= 'a'",
    "let r = v:true | let r .= 'a'",
    "let r = function('tr') | let r .= 'a'",
    "let r = 'a' | lockvar r | let r .= 'b'",
    "const r = 'a' | let r .= 'b'",
    "let r = {'k': 'a'} | let r.k .= 'b' | let r['k'] .= r.k | let c = r",
    "let r = ['a', 'b', 'c'] | let r[0] .= 'x' | let r[1:2] .= ['y', 'z']",
    "let r = ['a', 'b'] | let k = r | let r[0] .= r[0] | let r += k",
    "let $RVIM_APPEND = 'a' | let $RVIM_APPEND .= 'b' | let r = $RVIM_APPEND",
    "let @a = 'a' | let @a .= 'b' | let r = getreg('a')",
    "let &l:commentstring = '%s' | let &l:commentstring .= 'x' | let r = &l:commentstring",
    "let r = 'a' | let r .= nosuch",
    "let r .= 'b'",
    "let r = nr2char(233) | let r .= nr2char(0x1f600) | let r .= \"\\xff\"",
]
# Every loop runs 60000 times; the first one also 200000 times, where the string is large enough for
# the allocator to give each copy fresh pages.
LOOPS = {
    "s .= x, long": ("let g:s = ''", "let g:s .= 'x'"),
    "s.=x, no space, long": ("let g:s = ''", "let g:s.='x'"),
    "s .= x": ("let g:s = ''", "let g:s .= 'x'"),
    "s ..= x": ("let g:s = ''", "let g:s ..= 'x'"),
    "s = s . x": ("let g:s = ''", "let g:s = g:s . 'x'"),
    "number on the right": ("let g:s = ''", "let g:s .= 7"),
    "dictionary item": ("let g:d = {'k': ''}", "let g:d.k .= 'x'"),
    "list item": ("let g:l = ['']", "let g:l[0] .= 'x'"),
    "environment variable": ("let $RVIM_APPEND = ''", "let $RVIM_APPEND .= 'x'"),
}
LUA = r"""
local out = {}
for _, line in ipairs(...) do
  vim.cmd('silent! unlockvar r | silent! unlet r')
  local ok, err = pcall(vim.api.nvim_exec2, line, {})
  out[#out + 1] = line .. '\n   => ' .. tostring(not ok and err) .. ' ' .. vim.fn.string(vim.g.r == nil and 'none' or vim.fn.eval('string(g:r)'))
end
return out
"""


def loop(setup: str, body: str, function: bool, count: int) -> str:
    text = f"{setup}\nfor i in range({count})\n{body}\nendfor"
    if function:
        text = text.replace("g:", "l:")
        text = f"func! Loop()\n{text}\nendfunc\ncall Loop()"
    return f"vim.api.nvim_exec2([[{text}]], {{}}) return true"


def work(binary: Path, home: str, step: str) -> int:
    env = editor_env(binary, home)
    return min(_work_meter.lua_work(binary, env, "", step)[0] for _ in range(2))


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    if not _work_meter.available():
        print("SKIP: no per-process instruction count here")
        return 0
    failed = False
    with tempfile.TemporaryDirectory(prefix="string-append-") as home:
        lines = ", ".join(f"[==[{line}]==]" for line in RESULTS)
        step = LUA.replace("...", "{" + lines + "}")
        expected, actual = (_work_meter.lua_work(b, editor_env(b, home), "", step)[1] for b in (ORACLE, binary))
        for want, got in zip(expected, actual, strict=True):
            if want != got:
                failed = True
                print(f"nvim: {want}\nrvim: {got}")
        for name, (setup, body) in LOOPS.items():
            for function in (False, True):
                if function and "g:" not in body:
                    continue
                step = loop(setup, body, function, 200000 if name.endswith("long") else 60000)
                wanted, used = work(ORACLE, home, step), work(binary, home, step)
                where = "function" if function else "script"
                limit = LIMITS.get(name, LIMIT)
                verdict = "" if used <= limit * wanted else f" (limit {limit}x)"
                failed |= bool(verdict)
                print(f"{name}, {where}: {used / wanted:.2f}x nvim's {wanted / 1e6:.0f}M{verdict}")
    print("FAIL" if failed else f"PASS ({len(expected)} results)")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())

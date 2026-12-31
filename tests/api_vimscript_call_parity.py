#!/usr/bin/env python3
"""nvim_parse_expression, nvim_call_function, nvim_call_dict_function, nvim_eval and nvim_exec2 answer
like nvim 0.12.6: every node kind of the expression tree, error texts, argument limits and deep nesting.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402

PROBE = r"""
local api = vim.api
local function print(...) io.write(table.concat(vim.tbl_map(tostring, { ... }), " "), "\n") end
local function show(...) print('=> ' .. vim.inspect({ pcall(...) })) end
local exprs = { '', '1 +)', '(', 'g:var ==# 12', '-1.5e3 . "a\\tb" . \'it\'\'s\'', '&l:tabstop + &ts + $HOME + @a + @', 'a ? b : c', '{a, b -> a + b}(1)[2:3]',
  "{'a': 1, 'b': [1,2]}.x", '#{k: 2}', 'x[1:]', 'a is b', 'a !~? b', 'a isnot# b', 'a =~ b', 'foo{bar}baz', '18446744073709551615', '0x10 0b1 017', 'a -= 1', 'let a = 1', '[a, b] .= 2', 'a += b',
  '"\\u20ac\\x41"', '1\n2', '한글 + 1', '"unterminated', '!a && -b || +c % d * e / f', 'a.b.c(d, e)', '?:', '\0', 'a\0b', '&g:x', '&l:1', '&1', '&g:1', '&', '$', '1..2', 'v:true', "'" .. ('x'):rep(300) .. "'" }
for _, e in ipairs(exprs) do for _, f in ipairs({ '', 'm', 'E', 'l', 'mEl' }) do for _, h in ipairs({ true, false }) do print(e, f, h) show(api.nvim_parse_expression, e, f, h) end end end
show(api.nvim_parse_expression, 'a', 'x', true) show(api.nvim_parse_expression, 'a', 'm\0', true)
local deep = ('('):rep(3000) .. '1' .. (')'):rep(3000)
local d = api.nvim_parse_expression(deep, '', false) local n, t = 0, d.ast while t do n = n + 1 t = t.children and t.children[1] end print(n)
vim.cmd([[
let g:d = {'x': 5, 'n': 1}
func g:d.f(...) dict
  return [self.n, a:000]
endfunc
func Fail() abort
  throw 'boom'
endfunc
let g:d.p = function('len', [1])
let g:d.b = function('Fail')
]])
for _, c in ipairs({ { 'g:d', 'f', { 1, { a = { 2 } } } }, { 'g:d', 'nokey', {} }, { 'g:d', 'x', {} }, { 'g:d', 'p', {} }, { 'g:d', 'b', {} }, { 'g:d', '', {} }, { 'g:nope', 'f', {} }, { '[1', 'f', {} }, { '5', 'f', {} },
  { { n = 3 }, 'Fail', {} }, { { n = 3 }, 'len', { 'abc' } }, { {}, '', {} }, { 5, 'f', {} }, { { a = 1 }, 'nofunc', {} }, { 'g:d', 'a\0b', {} }, { "{'f': 'g'}", 'f', {} } }) do show(api.nvim_call_dict_function, c[1], c[2], c[3]) end
show(api.nvim_call_function, 'printf', { '%s %d', 'a', 3 }) show(api.nvim_call_function, 'nofunc', {}) show(api.nvim_call_function, '', {}) show(api.nvim_call_function, 'len', { 1, 2, 3 })
local many = {} for i = 1, 21 do many[i] = i end show(api.nvim_call_function, 'max', many) many[21] = nil show(api.nvim_call_function, 'max', many)
show(api.nvim_eval, '1 +') show(api.nvim_eval, '1 2') show(api.nvim_eval, 'g:d.n + 1') show(api.nvim_eval, '') show(api.nvim_eval, ('nope'):rep(100)) show(api.nvim_eval, 'a\0b') show(api.nvim_eval, 'Fail()')
show(api.nvim_exec2, 'echo 1 | echo 2', { output = true }) show(api.nvim_exec2, 'let a = 1', { output = true }) show(api.nvim_exec2, 'let a = 1', {}) show(api.nvim_exec2, 'nocmd', { output = true }) show(api.nvim_command, 'echoerr "x"')
"""


def run(binary: Path, base: Path) -> list[str]:
    script = base / "probe.lua"
    script.write_text(PROBE)
    r = subprocess.run(
        [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-l", str(script)],
        env=editor_env(binary), cwd=base, capture_output=True, text=True, errors="replace", timeout=120,
        stdin=subprocess.DEVNULL,
    )
    assert r.returncode == 0, f"{binary}: rc={r.returncode}\n{r.stderr[-2000:]}"
    return r.stdout.splitlines()


def main() -> int:
    binary = resolve_binary(sys.argv)
    with tempfile.TemporaryDirectory(prefix="rvi-api-vimscript-") as tmp:
        base = Path(tmp).resolve()
        got = run(binary, base)
        want = run(oracle_path(), base)
    differ = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in differ[:10]:
        print(f"  rvi:  {g[:300]}\n  nvim: {w[:300]}")
    assert not differ and len(got) == len(want), f"{len(differ)} lines differ"
    assert sum(line.startswith("=> ") for line in want) > 300, "the probe did not run to its end"
    print(f"api_vimscript_call_parity: ok ({len(want)} lines match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

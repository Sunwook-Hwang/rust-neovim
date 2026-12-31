#!/usr/bin/env python3
"""Deep recursion ends with nvim's error at nvim's depth, and never with a stack overflow (#551).

Every way a Vim script function, an Ex command or Lua can nest itself runs just below, at and above
the depth where nvim 0.12.6 reports it, and at depths nvim still computes. Then the same recursions
run without an end, where nvim itself crashes: the editor under test must report an error.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim


def value(body: str) -> tuple[str, str]:
    """A function that needs its own result one level down; `body` is run while a:n > 0."""
    return f"func! F(n)\nif a:n <= 0\nreturn 0\nendif\n{body}\nendfunc", "F({N})"


def action(body: str) -> tuple[str, str]:
    """The same for a function called for what it does; `body` is run while a:n > 0."""
    setup = f"unlet! g:d\nfunc! F(n)\nif a:n > 0\n{body}\nelse\nlet g:d = 'bottom'\nendif\nendfunc"
    return setup, "[execute('call F({N})'), get(g:, 'd')]"


def lua(body: str) -> tuple[str, str]:
    """A Lua function G; `body` is its result while n > 0."""
    return f"lua function G(n) if n <= 0 then return 0 end {body} end", "v:lua.G({N})"


def counted(setup: str, start: str) -> tuple[str, str]:
    """A recursion that counts g:n down to 0."""
    return f"let g:n = {{N}}\n{setup}", f"[execute({start!r}), g:n]"


RETURN = value("return 1 + F(a:n - 1)")
STEP = "let g:n -= 1\nif g:n > 0"
# name: (recursion, depths around the limit)
CALLS = {
    "return": (RETURN, (900, 998, 999, 1000, 3000)),
    "ternary": (("func! F(n)\nreturn a:n <= 0 ? 0 : 1 + F(a:n - 1)\nendfunc", "F({N})"), (998, 999, 3000)),
    "let": (value("let x = F(a:n - 1)\nreturn x + 1"), (998, 999, 3000)),
    "let_option": (value("let &l:tw = F(a:n - 1)\nreturn 0"), (998, 999)),
    "parens": (value("return (F(a:n - 1)) + 1"), (499, 500)),
    "builtin_argument": (value("let x = 1 + (abs((F(a:n - 1))))\nreturn x"), (249, 250)),
    "leader": (value("return -F(a:n - 1)"), (998, 999)),
    "if": (value("if F(a:n - 1) == 5\nreturn 1\nendif\nreturn 0"), (998, 999)),
    "elseif": (value("if a:n == -5\nreturn 1\nelseif F(a:n - 1) > 5\nreturn 3\nendif\nreturn 0"), (998, 999)),
    "while": (value("while F(a:n - 1) == 5\nreturn 1\nendwhile\nreturn 0"), (998, 999)),
    "concat": (value("return 'x' .. F(a:n - 1)"), (998, 999)),
    "regex_operand": (value("return F(a:n - 1) =~ 'x'"), (998, 999)),
    "match_argument": (value("return match(F(a:n - 1), 'x')"), (499, 500)),
    "deep_operand_after": (value("let x = F(a:n - 1)\nreturn x + ((((((((((a:n))))))))))"), (989, 990, 999)),
    "deep_operand_before": (value("let x = (((((((a:n)))))))\nreturn F(a:n - 1)"), (992, 993)),
    "deep_operand_not_run": (value("if 0\nlet x = ((((((((1))))))))\nendif\nreturn F(a:n - 1)"), (998, 999)),
    "call": (action("call F(a:n - 1)"), (300, 1100)),
    "call_deep_argument": (action("call F(F(0) + (((a:n))) - 1)"), (300, 1100)),
    "method": (value("return (a:n - 1)->F() + 1"), (998, 999)),
    "lambda": (("let g:L = {n -> n <= 0 ? 0 : 1 + g:L(n - 1)}", "g:L({N})"), (998, 999)),
    "dict_function": (("let g:D = {}\nfunc! g:D.f(n) dict\nreturn a:n <= 0 ? 0 : 1 + self.f(a:n - 1)\nendfunc",
                       "g:D.f({N})"), (998, 999)),
    "partial": (("func! P(a, n)\nreturn a:n <= 0 ? 0 : 1 + function('P', [1])(a:n - 1)\nendfunc", "P(1, {N})"), (998, 999)),
    "call_function": (value("return 1 + call('F', [a:n - 1])"), (997, 998, 999)),
    "list_item": (value("return 1 + [0, F(a:n - 1)][1]"), (499, 500)),
    "map_lambda": (value("return 1 + map([a:n], {i, v -> F(v - 1)})[0]"), (400, 497, 499, 990)),
    "map_string": (value("return 1 + map([a:n], 'F(v:val - 1)')[0]"), (400, 499, 990)),
    "filter": (action("call filter([a:n], {i, v -> F(v - 1)})"), (300, 700)),
    "sort": (action("call sort([a:n, a:n], {a, b -> F(a - 1) * 0})"), (300, 700)),
    "reduce": (value("return reduce([1], {a, v -> a + F(a:n - 1)}, 1)"), (400, 499, 990)),
    "search_skip": (value("return 1 + (search('x', 'n', 0, 0, {-> F(a:n - 1)}) >= 0)"), (300, 332, 333, 499, 500)),
    "substitute": (value("return 1 + substitute('x', 'x', '\\=F(' .. (a:n - 1) .. ')', '')"), (90, 400)),
    "eval": (value("return 1 + eval('F(' .. (a:n - 1) .. ')')"), (400, 499, 990)),
    "try": (value("try\nreturn 1 + F(a:n - 1)\nfinally\nlet g:z = 1\nendtry"), (900, 998, 999)),
    "execute": (action("exe 'call F(' .. (a:n - 1) .. ')'"), (300, 700)),
    "execute_function": (action("call execute('call F(' .. (a:n - 1) .. ')')"), (300, 600)),
    "global_command": (action("exe 'g/^/call F(' .. (a:n - 1) .. ')'"), (300, 600)),
    "user_command": (("unlet! g:d\ncommand! -nargs=1 U if <args> > 0 | exe 'U' (<args> - 1) | else | let g:d = 'bottom' | endif",
                      "[execute('U {N}'), get(g:, 'd')]"), (300, 1100)),
    "source": (counted(f"call writefile(split(\"{STEP}\\nso {{W}}/s.vim\\nendif\", \"\\n\"), '{{W}}/s.vim')".replace("\n", "\\n"),
                       "so {W}/s.vim"), (300, 900)),
    "mapping": (counted(f"func! F()\n{STEP}\ncall feedkeys('Q', 'x')\nendif\nendfunc\nnnoremap Q <Cmd>call F()<CR>",
                        "call feedkeys('Q', 'x')"), (300, 600)),
    "statusline": (counted(f"func! F()\n{STEP}\nreturn nvim_eval_statusline('%{{F()}}', {{}}).str\nendif\nreturn 'b'\nendfunc",
                           "let g:s = F()"), (400, 499, 500)),
    "autocommand": (counted("au! User X ++nested let g:n -= 1 | if g:n > 0 | doautocmd User X | endif", "doautocmd User X"), (9, 10, 11)),
    "lua_vim_fn": (value("return 1 + luaeval('vim.fn.F(_A - 1)', a:n)"), (400, 900)),
    "lua_eval_lua": (lua("return 1 + vim.api.nvim_eval('v:lua.G(' .. (n - 1) .. ')')"), (400, 998)),
    "lua_command": (lua("vim.cmd('lua G(' .. (n - 1) .. ')') return 1"), (300, 900)),
}
LIST = "let g:l = []\nfor i in range({N})\nlet g:l = [g:l]\nendfor"
DICTS = "let g:l = {}\nlet g:m = {}\nfor i in range({N})\nlet g:l = {'a': g:l}\nlet g:m = {'a': g:m}\nendfor"
VALUES = {
    "source_parens": (("", "eval(repeat('(', {N}) .. '1' .. repeat(')', {N}))"), (998, 999)),
    "source_lists": (("", "strlen(string(eval(repeat('[', {N}) .. repeat(']', {N}))))"), (997, 998)),
    "source_dicts": (("", "strlen(string(eval(repeat('{\"a\":', {N}) .. '1' .. repeat('}', {N}))))"), (996, 997)),
    "source_ternary": (("", "eval(repeat('1?', {N}) .. '2' .. repeat(':3', {N}))"), (999, 3000)),
    "source_interpolation": (("", "strlen(eval(repeat('$\"{', {N}) .. '1' .. repeat('}\"', {N})))"), (997, 998)),
    "string": ((LIST, "strlen(string(g:l))"), (1000, 10000)),
    "echo": ((LIST, "strlen(execute('echo g:l'))"), (1000, 10000)),
    "deepcopy": ((LIST, "len(deepcopy(g:l))"), (99, 100, 1000)),
    "compare": ((DICTS, "g:l == g:m"), (999, 1000, 10000)),
    "compare_self": (("let g:l = [1]\ncall add(g:l, g:l)\nlet g:m = [1]\ncall add(g:m, g:m)", "g:l == g:m"), (0,)),
    "string_self": (("let g:l = [1]\ncall add(g:l, g:l)", "string(g:l)"), (0,)),
    "json_encode": ((LIST, "strlen(json_encode(g:l))"), (1000, 10000)),
    "json_decode": (("", "len(json_decode(repeat('[', {N}) .. repeat(']', {N})))"), (1000, 10000)),
    "msgpack": ((LIST, "len(msgpackparse(msgpackdump([g:l])))"), (31, 32, 1000)),
    "lock": ((LIST + "\nlockvar! g:l", "islocked('g:l[0]')"), (50, 99, 1000)),
    "garbage_collection": ((LIST + "\ncall garbagecollect(1)", "len(g:l)"), (10000,)),
    "to_lua": ((LIST, "luaeval('type(_A)', g:l)"), (1999, 2000)),
    "regex_group_old": (("", "match('x', '\\%#=1' .. repeat('\\%(', {N}) .. 'x' .. repeat('\\)', {N}))"), (1000, 10000, 15000)),
    "regex_group_nfa": (("", "match('x', '\\%#=2' .. repeat('\\%(', {N}) .. 'x' .. repeat('\\)', {N}))"), (1000, 3000)),
    "regex_star": (("", "match(repeat('ab', {N}), '\\%#=1^\\(ab\\)*$')"), (1000, 10000)),
    "nested_if": (("unlet! g:d", "[execute(repeat(\"if 1\\n\", {N}) .. \"let g:d = 1\\n\" .. repeat(\"endif\\n\", {N})), get(g:, 'd')]"), (50, 51)),
}
# Without a limit of its own, nvim overflows its stack on these; an error is the only good result.
ENDLESS = [
    "return", "let", "if", "call", "lambda", "map_lambda", "filter", "sort", "execute", "execute_function", "global_command",
    "user_command", "source", "mapping", "statusline", "try", "lua_vim_fn", "lua_eval_lua",
]


def run(binary: Path, cases: list[tuple[str, tuple[str, str], int]], work: Path, home: Path, *, stack: bool = False) -> dict[str, str]:
    """`name depth` -> result, for the cases the editor got through."""
    out, script = work / "out", work / "t.vim"
    out.unlink(missing_ok=True)
    lines = ["call setline(1, 'x')", "set maxfuncdepth=1000000000", "let g:n = 0"]
    for name, (setup, expression), depth in cases:
        fill = lambda text: text.replace("{N}", str(depth)).replace("{W}", str(work))  # noqa: E731
        lines += [fill(setup), "try", f"let g:r = {fill(expression)}", "catch", "let g:r = v:exception", "endtry"]
        lines += [f"call writefile([{f'{name} {depth}'!r} .. '|' .. strpart(string(g:r), 0, 400)], '{out}', 'a')"]
    script.write_text("\n".join([*lines, "qa!", ""]), encoding="utf-8")
    command = [str(binary), "--clean", "-n", "--headless", "-S", str(script)]
    if stack and sys.platform == "linux":
        # rvim raises the limit of its stack, which an emulator (Rosetta, QEMU) does not follow: there it would
        # give up earlier than nvim, whose frames are smaller. ENDLESS runs with the limit that it finds.
        command = ["/bin/sh", "-c", 'ulimit -S -s 65536; exec "$0" "$@"', *command]
    done = subprocess.run(command, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
    results = dict(line.split("|", 1) for line in out.read_text(encoding="utf-8").splitlines()) if out.exists() else {}
    if done.returncode or len(results) != len(cases):
        missing = next((f"{name} {depth}" for name, _, depth in cases if f"{name} {depth}" not in results), "exit")
        results[missing] = f"editor ended with {done.returncode}: {done.stderr[-300:]!r}"
    return results


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    oracle = pinned_nvim().resolve()
    cases = [(name, how, depth) for name, (how, depths) in {**CALLS, **VALUES}.items() for depth in depths]
    failures = []
    with tempfile.TemporaryDirectory(prefix="recursion-") as name:
        work = Path(name).resolve()
        got = run(binary, cases, work, work, stack=True)
        if oracle.is_file():
            want = run(oracle, cases, work, work, stack=True)
            for key in dict.fromkeys([*want, *got]):
                if want.get(key) != got.get(key):
                    failures.append(f"{key}:\n  nvim {want.get(key)}\n  got  {got.get(key)}")
        if binary != oracle:
            endless = [(name, CALLS[name][0], 1_000_000_000) for name in ENDLESS]
            for key, result in run(binary, endless, work, work).items():
                if not re.search(r"\bE\d+:", result):
                    failures.append(f"endless {key}: no error but {result}")
    if failures:
        raise SystemExit(f"FAIL {len(failures)} of {len(cases)}\n" + "\n".join(failures[:20]))
    print(f"PASS recursion_limit_parity ({len(cases)} cases, {len(ENDLESS)} endless)")


if __name__ == "__main__":
    main()

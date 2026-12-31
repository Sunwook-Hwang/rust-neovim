#!/usr/bin/env python3
"""Every builtin function exists and refuses too few and too many arguments as nvim 0.12.6 does.

The names and the argument counts come from spec/eval.lua and, for the API functions, from
api_info(). Each function is called with one argument fewer than it needs and one more than it takes,
directly, by call(), as a method and from Lua. No such call reaches the function. A function without a
method form is also called as a method with a right count, and a name that is almost right must stay
unknown. A fixed list of harmless functions is also called without their optional arguments, which does
reach them. builtin_wrong_type_args_parity.py and builtin_arg_check_parity.py cover the types of the
arguments.

debugbreak is never called: it signals the process its argument names, and with a broken count check 0,
1 or -1 would reach it and could end the login session. Only its name and its count in the spec are checked.

usage: builtin_arg_count_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

SPEC = Path(__file__).resolve().parent.parent / "spec" / "eval.lua"
PROBE = r"""
local MOST = 20
local NEVER_CALLED = { debugbreak = 1 }
local functions = {}
for name, def in pairs(dofile(vim.env.EVAL_SPEC).funcs) do
  local args = def.args or 0
  local low, high = args, args
  if type(args) == 'table' then low, high = args[1] or 0, args[2] or MOST end
  if not name:match('__%d*$') then functions[name] = { low, high, def.base } end
end
for _, method in ipairs(vim.fn.api_info().functions) do
  if vim.fn.exists('*' .. method.name) == 1 then
    functions[method.name] = { #method.parameters, #method.parameters }
  end
end
local out = { names = vim.fn.getcompletion('', 'function') }
local function report(case, command)
  local ok, message = pcall(vim.api.nvim_exec2, command, {})
  -- The directory of the script and the addresses in a traceback differ from run to run.
  message = tostring(message):gsub('^.-probe%.lua:%d+, ', ''):gsub('\nstack traceback:.*', '')
  out[case] = { ok, message }
end
local function ones(count) return ('1,'):rep(count):sub(1, -2) end
for name, def in pairs(functions) do
  local low, high, base = def[1], def[2], def[3]
  out[name .. ' exists'] = { vim.fn.exists('*' .. name), vim.fn.exists('*' .. name .. '_') }
  if NEVER_CALLED[name] then
    assert(low == NEVER_CALLED[name] and high == low, name .. ': wrong count in spec/eval.lua')
    goto continue
  end
  report(name .. ' unknown', ('call %s_()'):format(name))
  local counts = { high + 1, high + 2 }
  if low > 0 then vim.list_extend(counts, { 0, low - 1 }) end
  for _, count in ipairs(counts) do
    report(name .. ' direct ' .. count, ('call %s(%s)'):format(name, ones(count)))
    report(name .. ' call() ' .. count, ('call call("%s", [%s])'):format(name, ones(count)))
    report(name .. ' funcref ' .. count, ('call function("%s")(%s)'):format(name, ones(count)))
    report(name .. ' lua ' .. count, ('lua vim.fn.%s(%s)'):format(name, ones(count)))
    if count > 0 then
      report(name .. ' method ' .. count, ('eval 1->%s(%s)'):format(name, ones(count - 1)))
    end
  end
  if not base then
    report(name .. ' no method', ('eval 1->%s(%s)'):format(name, ones(math.max(low - 1, 0))))
  end
  ::continue::
end
vim.cmd([[
sign define one text=1
sign define two text=2
sign place 1 name=one line=1 buffer=1
call matchadd('Error', 'x')
]])
for _, call in ipairs({
  'sign_getdefined()', 'sign_getdefined("one")', 'sign_getplaced()', 'sign_place(0, "", "one", 1)',
  'sign_unplace("*")', 'sign_undefine("one")', 'sign_undefine()', 'sign_getdefined()', 'getmatches()',
  'setmatches([])', 'clearmatches()', 'menu_info("")', 'getline(1)', 'getbufinfo()->len()', 'line(".")',
  'tabpagenr()', 'winnr()', 'bufname()', 'bufnr()', 'getcwd()->empty()', 'strpart("abc", 1)', 'split("a b")',
  'join([1, 2])', 'sort([2, 1])', 'max([1])->range()', 'trim(" a ")', 'str2nr("12")', 'has_key({}, "a")',
}) do
  local ok, value = pcall(vim.fn.eval, call)
  out['without ' .. call] = { ok, vim.inspect(value) }
end
local file = assert(io.open('out.json', 'w'))
file:write(vim.json.encode(out))
file:close()
vim.cmd('qall!')
"""


def run(binary: Path) -> dict[str, list]:
    with tempfile.TemporaryDirectory() as name:
        home = Path(name)
        (home / "probe.lua").write_text(PROBE, encoding="utf-8")
        done = subprocess.run([binary, "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", "probe.lua"],
                              cwd=home, env=editor_env(binary, home, EVAL_SPEC=str(SPEC)), capture_output=True, timeout=120)
        out = home / "out.json"
        assert out.exists(), f"{binary}: rc={done.returncode} {done.stderr[-600:]!r}"
        return json.loads(out.read_text(errors="backslashreplace"))


def main() -> int:
    ours = run(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi").resolve())
    theirs = run(pinned_nvim())
    accepted = [case for case, row in theirs.items() if row[0] is True and not case.startswith("without ")]
    assert not accepted, f"nvim ran {accepted[:5]}: the counts of spec/eval.lua are not those of nvim"
    functions = sum(row[0] == 1 for case, row in theirs.items() if case.endswith(" exists"))
    assert functions > 430, f"only {functions} functions"
    wrong = [case for case in sorted(ours.keys() | theirs.keys()) if ours.get(case) != theirs.get(case)]
    for case in wrong[:8]:
        print(f"{case}\nrvim {str(ours.get(case))[:400]}\nwant {str(theirs.get(case))[:400]}")
    print(f"builtin_arg_count_parity: {functions} functions, {len(theirs)} cases, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    raise SystemExit(main())

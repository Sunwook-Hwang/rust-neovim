#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for builtin functions called with arguments of every type.

Every builtin gets all combinations of up to three arguments, right and wrong types alike. The value
it returns after `:silent!` and every message on the way must be nvim's: a wrong type counts as 0
where C calls tv_get_number(), as -1 where it calls tv_get_number_chk(.., NULL), and each argument
reports its error in C's order, once per conversion.

usage: builtin_wrong_type_args_parity.py <binary>
"""

from pathlib import Path
import re
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

# Functions that wait for input, end or signal a process, write files, give a different answer on
# every run, or (diff_filler) convert twice only because C passes them to its MAX() macro.
SKIP = """
input inputdialog inputlist inputrestore inputsave inputsecret getchar getcharstr confirm system systemlist jobstart
jobwait jobstop jobpid jobresize jobclose jobsend termopen writefile delete rename mkdir wait stdioopen libcall
libcallnr sockconnect execute eval feedkeys timer_start exit browse browsedir luaeval garbagecollect chansend
chanclose getpid reltime reltimestr reltimefloat localtime rand srand tempname environ prompt_getprompt
prompt_setcallback prompt_setinterrupt prompt_setprompt test_garbagecollect_now test_write_list_log ctxpop ctxpush
ctxset ctxget ctxsize py3eval pyeval pyxeval perleval rubyeval serverstart serverstop serverlist rpcstart rpcstop
rpcnotify rpcrequest call getfsize getftime hostname filecopy chdir setenv getenv setcmdline spellbadword
spellsuggest strftime undofile swapfilelist swapinfo swapname getmousepos readfile readblob readdir readdirex
exepath executable glob globpath stdpath did_filetype api_info menu_get getscriptinfo getcompletion timer_info
win_getid win_findbuf getwininfo getbufinfo gettabinfo getcwd getstacktrace foreground range id
debugbreak interrupt wordcount getchangelist sign_getdefined sleep assert_fails assert_beeps assert_nobeep
assert_exception complete complete_add complete_check search searchpair searchpairpos searchpos undotree diff_filler
"""

PROBE = r"""
local api = vim.api
local all = { '1', '2', "'ab'", '[3,4,5]', "{'a':1}", '1.5', 'v:null', 'v:true', '0z0102', '[]', '-1', '0' }
local few = { '1', "'a\tb'", '[3,4,5]', "{'a':1}", '1.5', 'v:null' }
local skip = {}
for name in vim.env.SKIP:gmatch('%S+') do skip[name] = true end
local out = assert(io.open(vim.env.OUT, 'w'))
local function run(expr)
  vim.g.r, vim.g.m = 'none', ''
  api.nvim_exec2('redir => g:m\nsilent! let g:r = ' .. expr .. '\nredir END', {})
  local ok, text = pcall(api.nvim_eval, 'string(g:r)')
  out:write(expr, ' => ', (tostring(text):sub(1, 200):gsub('\n', '~')), ' | ', (vim.g.m:gsub('\n', '~')), '\n')
  return vim.g.m:find('E118:', 1, true)
end
local function calls(name, args, count, values)
  if #args == count then return run(name .. '(' .. table.concat(args, ', ') .. ')') end
  for _, value in ipairs(values) do
    args[#args + 1] = value
    local too_many = calls(name, args, count, values)
    args[#args] = nil
    if too_many then return true end
  end
end
for _, name in ipairs(vim.fn.getcompletion('', 'function')) do
  name = name:match('^[%w_]+') or ''
  -- A script's function starts with an upper case letter.
  if name:find('^%l') and not skip[name] and not name:find('^nvim_') then
    vim.cmd('silent! tabonly! | silent! only! | silent! %bwipe! | set lines=24 columns=80')
    api.nvim_buf_set_lines(0, 0, -1, false, { 'one two', 'three ab four', '  five', 'six' })
    vim.cmd('silent! call setreg("a", "reg") | silent! call clearmatches() | silent! mark b')
    for count = 0, 3 do
      if calls(name, {}, count, count < 3 and all or few) then break end
    end
  end
end
for _, expr in ipairs({
  "json_decode([])", "json_decode([''])", "json_decode(['a'])", "json_decode(['[1', '2'])", "json_decode(['{'])",
  "strcharpart('abc', [], 2)", "strcharpart('abc', 1, [])", "strdisplaywidth(\"\\t\", [])", "strpart('abc', [], 2)",
  "screenpos(0, [], 1)", "screenpos(0, 1, [])", "matchdelete([])", "matcharg([])", "synID(1, [], 1)", "synIDattr([], 'name')",
  "settagstack(1, {'curidx': []})", "len(getbufinfo({'buflisted': []}))", "slice([1, 2, 3], [], [])", "tabpagebuflist([])",
}) do run(expr) end
-- Four and five arguments: the value left by an error, and which of two errors is reported.
local right = { "'%'", "'o'", '1', '2', "{'submatches': v:true}" }
local wrong = { '99', "''", '0', '-1', '[]', "{'submatches': 3}", "'\\('", 'v:null' }
for i = 1, 5 do
  for _, first in ipairs(wrong) do
    for j = i, 5 do
      for _, second in ipairs(j == i and { first } or wrong) do
        local args = { unpack(right) }
        args[i], args[j] = first, second
        run('matchbufline(' .. table.concat(args, ', ') .. ')')
      end
    end
  end
end
out:write('END\n')
out:close()
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    (home / "probe.lua").write_text(PROBE, encoding="utf-8")
    out = home / "out.txt"
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-c", "luafile probe.lua", "-c", "qa!"],
        env=editor_env(binary, home, OUT=str(out), SKIP=SKIP), cwd=home, capture_output=True, text=True, timeout=300,
    )
    text = out.read_text(encoding="utf-8", errors="replace") if out.is_file() else ""
    if not text.endswith("END\n"):
        raise SystemExit(f"{binary}: ended early (exit code {result.returncode}) after {text[-300:]}\n{result.stderr[-2000:]}")
    text = text.replace(str(home), "<home>")
    text = re.sub(r"~?Error in command line\.\.script nvim_exec2\(\) called at command line:0:~line +2:", "", text)
    return re.sub(r"\b0x[0-9a-f]+", "0x", text).splitlines()


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="wrong-type-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
    failed = [(nvim, rvim) for nvim, rvim in zip(want, got) if nvim != rvim]
    for nvim, rvim in failed[:25]:
        print(f"nvim {nvim[:300]}\nrvim {rvim[:300]}")
    if failed or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} calls differ (rvim made {len(got)})")
    print(f"PASS: {len(want)} calls return and report the same")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the argument type errors of builtins that check before they act.

builtin_wrong_type_args_parity.py calls every builtin with up to three arguments but skips those that
touch files, the command line or the running script, and never reaches a fourth argument. This one
calls exactly those, with a value of every type in each checked argument, the others being right.
A call whose types are all right is only made where it has no effect.

usage: builtin_arg_check_parity.py <binary>
"""

from pathlib import Path
import re
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local values = {
  '1', '0', '-1', "''", "'ab'", '[1]', 'v:_null_list', "{'a':1}", '{}', 'v:_null_dict', '0z01', 'v:_null_blob',
  '1.5', 'v:null', 'v:true', "function('len')", "function('len',['x'])", 'v:_null_string',
}
-- %s takes every value; the second entry holds the values that are left out: they would act, or nvim crashes on them.
local calls = {
  { 'filecopy(%s, "")', '' }, { 'filecopy("nofile", %s)', "'ab'" },
  { 'executable(%s)' }, { 'exepath(%s)', "'ab'" },
  { 'getscriptinfo(%s)', "{} {'a':1} v:_null_dict" },
  { 'getcompletion(%s, "nothing")' }, { 'getcompletion("", %s)' }, { 'getcompletiontype(%s)', 'v:_null_string' },
  { 'setcmdline(%s)' }, { 'setcmdline("a", %s)' },
  { 'assert_fails(%s)' }, { 'assert_fails("throw 1", %s)' }, { 'assert_fails("throw 1", "x", "", %s)' },
  { 'assert_fails("throw 1", "x", "", 1, %s)' },
  { 'assert_inrange(%s, 3, 2)' }, { 'assert_inrange(1, %s, 2)' }, { 'assert_inrange(1, 3, %s)' },
  { 'assert_inrange(1, 3, 2, %s)' },
  { 'virtcol2col(%s, 1, 1)' }, { 'virtcol2col(0, %s, 1)' }, { 'virtcol2col(0, 1, %s)' },
  { 'digraph_getlist(%s)', '1 v:true' }, { 'digraph_get(%s)' }, { 'digraph_set(%s, "a")' },
  { 'maparg("nomap", "n", 0, %s)' }, { 'mapset(%s)' }, { 'mapset("n", 0, %s)' },
  { 'bufadd(%s)', "'ab'" }, { 'getbufinfo(%s)' }, { 'undotree(%s)', "1 0 -1 '' 'ab' v:_null_string" },
  { 'matchfuzzy(["ab"], "a", %s)' }, { 'matchfuzzypos(["ab"], "a", %s)' },
  { 'sign_define(%s)', "'ab' 1 0 -1 1.5 v:null v:true" }, { 'sign_define("s", %s)', "{} {'a':1}" },
  { 'sign_getplaced("", %s)' }, { 'sign_place(0, "", "s", "", %s)' }, { 'sign_unplace("", %s)' }, { 'sign_unplace(%s)' },
  { 'searchcount(%s)' }, { 'reduce(%s, "f")' }, { 'reduce([1, 2], %s)' }, { 'foreach(%s, "")' },
  { 'blob2list(%s)' }, { 'list2blob(%s)' }, { 'blob2str(%s)' }, { 'str2blob(%s)' },
  { 'reverse(%s)' }, { 'indexof(%s, "0")' }, { 'indexof([1], %s)' }, { 'indexof([1], "0", %s)' },
  { 'getregion(%s, [0, 1, 1, 0])' }, { 'getregion([0, 1, 1, 0], %s)' }, { 'getregion([0, 1, 1, 0], [0, 1, 1, 0], %s)' },
  { 'getregionpos([0, 1, 1, 0], [0, 1, 1, 0], %s)' }, { 'getreginfo(%s)' },
  { 'byteidx("abc", 1, %s)' }, { 'charidx("abc", 1, 0, %s)' }, { 'charidx("abc", 1, %s)' }, { 'utf16idx("abc", 1, 0, %s)' },
  { 'strcharlen(%s)' }, { 'strchars("abc", %s)' }, { 'strutf16len(%s)' }, { 'strutf16len("abc", %s)' },
  { 'slice(%s, 0)' }, { 'readblob(%s)', "'ab'" }, { 'settagstack(1, %s)' }, { 'getcellwidths(%s)' }, { 'setcellwidths(%s)' },
}
local out = assert(io.open(vim.env.OUT, 'w'))
out:setvbuf('line')
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one two', 'three' })
for _, call in ipairs(calls) do
  for _, value in ipairs(values) do
    local skipped = false
    for left_out in (call[2] or ''):gmatch('%S+') do skipped = skipped or left_out == value end
    if not skipped then
      local expr = call[1]:format(value)
      vim.g.r, vim.g.m = 'none', ''
      vim.api.nvim_exec2('redir => g:m\nsilent! let g:r = ' .. expr .. '\nredir END', {})
      local errors = vim.v.errors
      vim.v.errors = {}
      local _, text = pcall(vim.api.nvim_eval, 'string(g:r)')
      out:write((('%s => %s | %s | %s'):format(expr, tostring(text), vim.g.m, vim.inspect(errors)):gsub('\n', '~')), '\n')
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
        env=editor_env(binary, home, OUT=str(out)), cwd=home, capture_output=True, text=True, timeout=120,
    )
    text = out.read_text(encoding="utf-8", errors="replace") if out.is_file() else ""
    # The place of the call is this script's, not the builtin's.
    text = re.sub(r"~?Error in command line\.\.script nvim_exec2\(\) called at command line:0:~line +2:~?", "", text)
    if not text.endswith("END\n"):
        raise SystemExit(f"{binary}: ended early (exit code {result.returncode}) after {text[-300:]}\n{result.stderr[-2000:]}")
    return text.replace(str(home), "<home>").splitlines()


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="arg-check-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
    missing = [code for code in ERRORS if not any(code in line for line in want)]
    if missing:
        raise SystemExit(f"FAIL: no call reaches {missing} in nvim")
    failed = [(nvim, rvim) for nvim, rvim in zip(want, got) if nvim != rvim]
    for nvim, rvim in failed[:25]:
        print(f"nvim {nvim[:300]}\nrvim {rvim[:300]}")
    if failed or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} calls differ (rvim made {len(got)})")
    print(f"PASS: {len(want)} calls return and report the same")


# Every error of tv_check_for_*_arg() that an 0.12.6 builtin can report.
ERRORS = "E1174 E1175 E1206 E1210 E1211 E1212 E1219 E1220 E1222 E1226 E1238 E1252 E1256 E1297".split()

if __name__ == "__main__":
    main()

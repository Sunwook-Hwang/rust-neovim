#!/usr/bin/env python3
"""A capture group that ends before it starts is read like nvim reads it.

`\\(\\w\\@<!\\)\\@=` can leave a group whose end lies before its start. matchlist(),
matchstrlist() and matchbufline() aborted the editor on it, substitute('\\1') read
out of bounds. nvim gives the text from the group's start to the end of the line, and
E43 for \\1 in a replacement. Where nvim itself dies (submatch(1), a funcref
replacement) rvim gives the same text as submatch(1, 1).
Usage: regex_reversed_group_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# The NFA engine tried \\1 a second time after an empty match and lost the group around it.
LOST_CAPTURES = [
    r"\(\)\(.*\1\)*",
    r"\(\)\(\w*\1\)*",
    r"\(\)\%(\(.*\)\1\)*",
    r"\(\)\(.*\1x\=\)*",
    r"\(\(^\)*\)\1o\@<=\(.*\1\)*",
    r"\(\(\_.\|\w*\&o\)\)\(\(\_w\{-}\1\)*\)\@<!",
]

# Compared with nvim. P has the reversed group, Q the same with a backreference to it.
CASES = [
    "matchlist('foo bar', P)",
    "matchlist(['zz', 'foo bar'], P)",
    "matchlist('foo bar', Q)",
    "matchlist('foo bar', '\\%#=1' . P)",
    "matchlist('foo ' . nr2char(0xe9) . 'x', P)",
    "matchstrlist(['foo bar', 'x', ''], P, {'submatches': v:true})",
    "matchbufline('', P, 1, '$', {'submatches': v:true})",
    "matchstrpos('foo bar', P)",
    "matchstrpos(['foo bar'], P)",
    "matchstr('foo bar', P)",
    "[match('foo bar', P), matchend('foo bar', P)]",
    "split('foo bar', P, 1)",
    "searchpos(P, 'cnp')",
    "substitute('foo bar', P, '<\\1>', '')",
    "substitute('foo bar', P, '<\\u\\1>', 'g')",
    "substitute('foo ' . nr2char(0xe9) . 'x', P, '\\1', '')",
    "substitute('foo bar', P, '\\=string(submatch(1, 1))', '')",
    "Line('1s/' . P . '/<\\1>/')",
    "Line('1s/' . P . '/\\=string(submatch(1))/')",
    "Line('1s/' . P . '/\\=string(submatch(1, 1))/')",
    *(f"matchlist('foo bar', '\\%#=2{pat}')" for pat in LOST_CAPTURES),
    *(f"Line('1,2s/\\%#=2{pat}/\\=string([submatch(1, 1), submatch(2, 1)])/')"
      for pat in LOST_CAPTURES),
    "Efm('%\\w%#%m%\\@=%\\&%.%#')",
    "Efm('%f:%l:%\\w%#%\\(%m%\\)%\\@=%\\&%.%#')",
    "Efm('%f:%l:%p^%m')",
    "Efm('%f:%l:%s')",
    "Efm('%o:%l:%m')",
]

# nvim 0.12.6 exits with "E41: Out of memory!" here.
NVIM_DIES = {
    "substitute('foo bar', P, '\\=string(submatch(1))', '')": "' bar'foo bar",
    "substitute('foo bar', P, {m -> string(m[0:2])}, '')": "['', ' bar', '']foo bar",
}

SCRIPT = r"""
let P = '\w*\(\w\@<!\)\@=\&x*'
let Q = '\w*\(\w\@<!\)\@=\1\&x*'
func Line(cmd)
  call setline(1, ['foo bar', 'baz'])
  exe a:cmd
  return getline(1, '$')
endfunc
func Efm(efm)
  call setqflist([], 'r', {'lines': ['foo:3:  ^bar'], 'efm': a:efm})
  return map(getqflist(), '[v:val.text, v:val.lnum, v:val.vcol, v:val.col, v:val.pattern, v:val.module]')
endfunc
call setline(1, ['foo bar', 'baz'])
for e in {cases}
  try
    let r = string(eval(e))
  catch
    let r = v:exception
  endtry
  call writefile([e . ' => ' . r], '{out}', 'a')
endfor
qa!
"""


def vim_list(items: list[str]) -> str:
    return "[" + ", ".join("'" + s.replace("'", "''") + "'" for s in items) + "]"


def run(binary: Path, cases: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{cases}", vim_list(cases)).replace("{out}", str(out)))
        env = dict(os.environ, XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        try:
            subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)], env=env,
                           cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        return out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    got, want = run(rvi, CASES), run(ORACLE, CASES)
    if rvi != ORACLE.resolve():
        got += run(rvi, list(NVIM_DIES))
        want += [case + " => '" + text.replace("'", "''") + "'"
                 for case, text in NVIM_DIES.items()]
    fails = 0
    for i in range(max(len(got), len(want))):
        g = got[i] if i < len(got) else "<missing>"
        w = want[i] if i < len(want) else "<missing>"
        if g != w:
            fails += 1
            print(f"FAIL rvi={g!r} nvim={w!r}")
    print(f"regex_reversed_group_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())

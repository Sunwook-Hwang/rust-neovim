#!/usr/bin/env python3
"""The matchadd(), matchaddpos(), setmatches(), matcharg() and sign_*() functions read their
arguments like nvim 0.12.6: every message, result and the list of matches that is left. A matchaddpos() entry
with a negative column or length is dropped, but the last of them still marks its line.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402

PROBE = r"""
let s:out = []
func s:Run(expr) abort
  let g:r = 'unset'
  let l:said = execute('let g:r = ' .. a:expr, 'silent!')
  call add(s:out, a:expr .. ' => ' .. string(g:r) .. ' ' .. string(l:said))
  call add(s:out, '   ' .. string(getmatches()))
endfunc
call setline(1, range(1, 30))
let s:odd = ["''", "'x'", '0', '-1', '7', '1.5', '[]', '{}', "function('len')", 'v:null', 'v:true', '0z00', 'v:_null_list', 'v:_null_dict', 'v:_null_string']
for s:v in s:odd
  call clearmatches()
  for s:call in ["matchadd(%s, 'a')", "matchadd('Error', %s)", "matchadd('Error', 'a', %s)", "matchadd('Error', 'a', 5, %s)", "matchadd('Error', 'a', 5, 40, %s)",
        \ "matchadd('Error', 'a', 5, -1, {'conceal': %s})", "matchadd('Error', 'a', 5, -1, {'window': %s})", "matchadd('Error', 'a', %s, %s)",
        \ "matchaddpos(%s, [1])", "matchaddpos('Error', %s)", "matchaddpos('Error', [%s])", "matchaddpos('Error', [3, [%s]])", "matchaddpos('Error', [[2, %s]])",
        \ "matchaddpos('Error', [[2, 1, %s], 4])", "matchaddpos('Error', [1], %s)", "matchaddpos('Error', [1], 5, %s)", "matchaddpos('Error', [1], 5, 50, %s)",
        \ "matchaddpos('Error', [[2, 1, 1, %s]])", "matcharg(%s)", "matchdelete(%s)", "matchdelete(40, %s)", "clearmatches(%s)", "setmatches(%s)", "setmatches([%s])", "setmatches([], %s)",
        \ "setmatches([{'group': %s, 'pattern': 'a', 'priority': 10, 'id': 60}])", "setmatches([{'group': 'Error', 'pattern': %s, 'priority': 10, 'id': 61}])",
        \ "setmatches([{'group': 'Error', 'pattern': 'a', 'priority': %s, 'id': 62}])", "setmatches([{'group': 'Error', 'pattern': 'a', 'priority': 10, 'id': %s}])",
        \ "setmatches([{'group': 'Error', 'pattern': 'a', 'priority': 10, 'id': 63, 'conceal': %s}])", "setmatches([{'group': 'Error', 'pos1': %s, 'priority': 10, 'id': 64}])",
        \ "setmatches([{'group': 'Error', 'pos1': [1], 'pos2': %s, 'pos4': [4], 'priority': 10, 'id': 65}])",
        \ "sign_define(%s)", "sign_define('s', %s)", "sign_define([%s])", "sign_define([{'name': %s}])", "sign_getdefined(%s)", "sign_undefine(%s)", "sign_undefine([%s])",
        \ "sign_placelist(%s)", "sign_placelist([%s])", "sign_placelist([{'name': %s, 'buffer': 1, 'lnum': 1}])", "sign_unplacelist(%s)", "sign_unplacelist([%s])",
        \ "sign_unplacelist([{'id': %s}])", "sign_getplaced(1, %s)", "sign_place(0, 'g', 's', 1, %s)", "sign_place(0, 'g', 's', 1, {'lnum': %s})", "sign_unplace('g', %s)", "sign_unplace('g', {'id': %s})"]
    call s:Run(substitute(s:call, '%s', '\=s:v', 'g'))
  endfor
endfor
call clearmatches()
for s:e in ["matchadd('Error', '\\(')", "matchadd('Error', 'a', 10, 3)", "matchadd('Error', 'a', 10, 70)", "matchadd('Error', 'b', -5, 70)", "matchadd('Error', 'b', -5)",
      \ "matchadd('NoSuchGroup', 'c', 10, 90, {'conceal': '»x', 'window': win_getid(), 'extra': 1})", "matchadd('E r', 'c')", "matchadd('Error', 'a', [], 4, {'window': 99})",
      \ "matchaddpos('Error', range(1, 20))", "matchaddpos('Error', [[1, 2, 3], [4, 5], [6], 7, [0], [8, -1], [9, 1, -1], [10, 1, 0]])", "matchaddpos('Error', [1, [], 2])", "matchaddpos('Error', [[2, -1], [3, 1, -1], 0])", "matchaddpos('Error', [[2, -1], 7, [3, -1], 0, [0]])", "matchaddpos('Error', [[2, -1], []])", "matchaddpos('Error', [1, 'x'])",
      \ "matchaddpos('Error', ['5', [2, '3', '4x']])", "matchaddpos('Error', [4294967297, [4294967298, 1]])", "matchaddpos('Error', [1], 5, 2)", "matchaddpos('Error', [1], 5, 3)",
      \ "setmatches(getmatches())", "setmatches([{'group': 'Error', 'pos1': [1], 'pos2': [2, 3], 'pos8': [8], 'priority': 1, 'id': 5}])",
      \ "setmatches([{'group': 'Error', 'pos1': [1], 'pos2': [2, 3], 'pos3': [3, 1, 2], 'pos4': [4], 'pos5': [5], 'pos6': [6], 'pos7': [7], 'pos8': [8], 'pos9': [9], 'priority': 1, 'id': 5}])",
      \ "setmatches([{'group': 'Error', 'pattern': 'a', 'priority': 1}])", "setmatches([{'group': 'Error', 'priority': 1, 'id': 5}])", "setmatches([{'group': 'Error', 'pattern': 'a', 'priority': 1, 'id': 5}, 3])",
      \ "setmatches([{'group': 'Error', 'pattern': 'a', 'priority': 1, 'id': 5}, {'group': 'Error', 'pattern': 'b', 'priority': 1, 'id': 5}, {'group': 'Error', 'pattern': 'c', 'priority': 1, 'id': 6}])",
      \ "matchadd()", "matchaddpos('Error')", "matcharg()"]
  call s:Run(s:e)
endfor
for s:m in ['match Error /a/', '2match Error /b\/c/', '3match none', 'match Error', 'match Error /a/x', 'match Error /a', '4match Error /a/', 'match NoSuch2 /a/ | let g:after = 1', 'match Error /\(/', 'match']
  call s:Run(printf('execute(%s, "silent!") .. string([matcharg(1), matcharg(2), matcharg(3), matcharg(4)])', string(s:m)))
endfor
call writefile(s:out, 'out.txt')
qall!
"""


def run(binary: str | Path, base: Path) -> list[str]:
    base.mkdir()
    script = base / "probe.vim"
    script.write_text(PROBE, encoding="utf-8")
    subprocess.run(
        [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", "probe.vim"],
        env=editor_env(binary, base), cwd=base, capture_output=True, timeout=120,
        stdin=subprocess.DEVNULL, check=True,
    )
    text = (base / "out.txt").read_text(encoding="utf-8")
    return text.replace(str(base), "BASE").splitlines()


def main() -> int:
    binary = resolve_binary(sys.argv)
    with tempfile.TemporaryDirectory(prefix="rvi-match-sign-args-") as tmp:
        base = Path(tmp).resolve()
        got, want = run(binary, base / "rvi"), run(oracle_path(), base / "nvim")
    differ = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in differ[:10]:
        at = max(len(os.path.commonprefix([g, w])) - 60, 0)
        print(f"  rvi:  {g[at:at + 160]}\n  nvim: {w[at:at + 160]}")
    assert not differ and len(got) == len(want), f"{len(differ)} lines differ"
    assert len(want) > 1500, "the probe did not run to its end"
    print(f"match_sign_args_parity: ok ({len(want)} lines match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

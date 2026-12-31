#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity: an execution of a pattern sees nothing of the ones before it.

The NFA engine uses its threads again. A group that is open when the match ends, or whose end a
back-reference asks for, had the end from an earlier text:
- #760: matchlist('', p) after matchlist('a', p) ended the editor, and substitute() changed nothing;
- #761: a back-reference to a group without a match, in a look-ahead, found nothing;
- #762: substitute() changed nothing after a search in the buffer.
Every pattern goes over strings, buffer lines and strings again, longer and shorter, in one editor.
A second editor takes patterns and texts in the opposite order: rvim gives the same then. nvim reads
memory without a value for some patterns, and may end or hang at them. Its answer counts where it is
the same in both orders; where rvim differs, an nvim that sees only that text decides.

usage: regex_capture_of_earlier_text_parity.py <binary> [seed count]
"""

from concurrent.futures import ThreadPoolExecutor
import json
from itertools import product
from pathlib import Path
import random
import subprocess
import sys
import time

from _editor_env import editor_env, oracle_path, same_directory

ORACLE = Path(oracle_path()).resolve()
LOOKS = [r"\@=", r"\@!", r"\@<=", r"\@<!", r"\@3<=", r"\@3<!", r"\@>"]
TEXTS = ["abababaabb", "a", "", "b.cab", "xaab", "K"]

SCRIPT = r"""
let [s:patterns, s:texts] = json_decode(join(readfile('cases'), ''))
func s:try(what)
  try
    return string(eval(a:what))
  catch
    return substitute(v:exception, '^Vim(.\{-}):', '', '')
  endtry
endfunc
func s:ask(p)
  let answers = []
  for t in s:texts
    let seen = []
    for what in ['matchlist(l:t, l:p)', 'matchstrpos(l:t, l:p)', 'substitute(l:t, l:p, "<\\0,\\1,\\2>", "g")',
          \ 'substitute(l:t, l:p, "\\=string(submatch(0)) .. string(submatch(1, 1)) .. submatch(2)", "")']
      let what = substitute(substitute(what, 'l:t', string(t), ''), 'l:p', '\=string(a:p)', '')
      call add(seen, s:try(what))
    endfor
    %d
    call setline(1, [t, 'aab', t])
    call add(seen, s:try('matchbufline("%", ' .. string(a:p) .. ', 1, 3, #{submatches: v:true})'))
    call add(seen, s:try('searchpos(' .. string(a:p) .. ', "nw")'))
    call add(seen, [s:try('execute(' .. string('%s/' .. a:p .. '/<&>/g') .. ')'), getline(1, '$')])
    call add(answers, seen)
  endfor
  return answers
endfunc
" \z( groups: the end of a region gets the text of the start.
func s:region(p)
  syntax clear
  exe 'syntax region T start=/' .. a:p .. '/ end=/\z1$/'
  call setline(1, ['abab', 'xab', '', 'x', 'ab', 'b'])
  let seen = []
  for line in range(1, 6)
    call add(seen, join(map(range(1, max([1, col([line, '$']) - 1])), 'synID(line, v:val, 1) > 0'), ''))
  endfor
  return seen
endfunc
syntax on
for s:n in range($SKIP, len(s:patterns) - 1)
  call writefile([s:n], 'at')
  let s:p = s:patterns[s:n]
  let s:seen = s:p =~ '\\z(' ? s:region(s:p) : s:ask(s:p)
  call writefile([json_encode([s:n, s:seen])], 'out', 'a')
endfor
qall!
"""


def look_arounds() -> list[str]:
    """A group in every look-around: alone, nested, before a back-reference and between other groups."""
    groups = [r"\(^\(a\@>\)b\@<!\)", r"\(\%.v\(\f\@>\)\u\@<!\)", r"\(a\(b\)\@>\)", r"\(\(a\)\|b\)", r"\(\(a*\)\@>b\)",
              r"\(\(\w\)\2\)", r"\(a\(b\)\?\)", r"\(\(a\)\@=\w\)", r"\(\w\(b\)\@!\)", r"\(\zea\)", r"\(a\zs\(b\)\)"]
    patterns = []
    for group, look in product(groups, [*LOOKS, "", "*", r"\{-}"]):
        patterns += [group + look, rf"\({group}{look}\)\@<!", rf"{group}{look}\w\1\?", rf"\(x\)\?{group}{look}\(\w\)\?"]
    return patterns


def back_references() -> list[str]:
    """A back-reference in a look-around, to a group with and without a match, and to an open one."""
    groups = [r"\(x\@>\)\=", r"\(x\)\=", r"\(a\)\=", r"\(a\@>\)", r"\(b\)\@=", r"\(\)\@=", r"\(a\|b\)*"]
    insides = [r"\%(c\@=\1\)", r"\%(\1\w\)", r"\(\1\|c\)", r"\%(\w\1\)", r"\1"]
    patterns = [rf"\.{group}{inside}{look}{after}"
                for group, inside, look, after in product(groups, insides, [*LOOKS[:4], r"\@>"], ["", "c"])]
    patterns += [rf"{group}{inside}\&\w" for group, inside in product(groups, insides)]
    return patterns + [rf"\(\w\%(\1\w\){look}\w\)" for look in LOOKS]


def random_patterns(seed: int, count: int) -> list[str]:
    choose = random.Random(seed)

    def piece(depth: int) -> str:
        if depth and choose.random() < 0.45:
            start = choose.choice([r"\(", r"\(", r"\%("])
            branches = [branch(depth - 1) for _ in range(choose.choice([1, 1, 2]))]
            atom = start + choose.choice([r"\|", r"\&"]).join(branches) + r"\)"
        else:
            atom = choose.choice(["a", "b", "c", "x", r"\w", r"\.", ".", "[ab]", r"\1", r"\2", "^", "$", r"\<", r"\ze",
                                  r"\%>1l", r"\%2c", r"\%#"])
        if atom[-2:] in ("^", "$", r"\<", "zs", "ze") or atom in (r"\zs", r"\ze"):
            return atom
        return atom + choose.choice(["", "", "", "*", r"\=", r"\+", r"\{-}", r"\{,2}", *LOOKS, *LOOKS])

    def branch(depth: int) -> str:
        return "".join(piece(depth) for _ in range(choose.randint(1, 3)))

    return [branch(2) for _ in range(count)]


def run(home: Path, binary: Path, patterns: list[str], step: int, texts: list[str] = TEXTS) -> dict[tuple[str, int], list]:
    """The answers by pattern and number of the text, without the patterns at which nvim ended."""
    cases = json.dumps([patterns[::step], texts[::step]])
    home.mkdir()
    (home / "script.vim").write_text(SCRIPT, encoding="utf-8")
    (home / "cases").write_text(cases, encoding="utf-8")
    skip, at, out = 0, home / "at", home / "out"
    out.touch()
    while True:
        editor = subprocess.Popen(
            [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-S", "script.vim", "-c", "cquit"],
            env=editor_env(binary, home, SKIP=str(skip)), cwd=home,
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=(home / "messages").open("w"),
        )
        while editor.poll() is None:
            time.sleep(0.05)
            if at.exists() and time.time() - at.stat().st_mtime > 4 * (1 if binary == ORACLE else 10):
                editor.kill()
        if editor.returncode == 0:
            answers = {}
            for at, seen in map(json.loads, out.read_text(encoding="utf-8").splitlines()):
                pattern = patterns[::step][at]
                order = 1 if r"\z(" in pattern else step
                answers |= {(pattern, text): answer for text, answer in enumerate(seen[::order])}
            return answers
        skip = int(at.read_text(encoding="utf-8")) + 1
        if binary != ORACLE:
            messages = (home / "messages").read_text(encoding="utf-8", errors="replace")
            raise SystemExit(f"FAIL: exit {editor.returncode} at {patterns[::step][skip - 1]}\n{messages[-3000:]}")
        at.touch()


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    seed, count = map(int, sys.argv[2:4] or (760, 150))
    patterns = [r"\(\)\@=\(y\@>\)\|b", r"\(\)\@=\(\%>1l\@>\)\|\(\%#\)*\%[abc]\@>", r"\.\(x\@>\)\=\%(c\@=\1\)\@=c",
                r"\(\%.v\(\f\@>\)\u\@<!\)\@3<!"]
    if len(sys.argv) < 4:
        patterns += look_arounds() + back_references()
    patterns += random_patterns(seed, count)
    patterns = [engine + p for p in patterns for engine in ("", r"\%#=1")]
    regions = [r"\z(a\(b\)\@>\)\@=a", r"\(\z(\w\)\)\@<=b", r"\z(\(a\@>\)b\@<!\)\@<!x", r"x\z(a\?\)\@<!"]
    patterns += [engine + p for p in regions for engine in ("", r"\%#=1", r"\%#=2")]
    runs = [(ORACLE, 1), (ORACLE, -1), (binary, 1), (binary, -1)]
    with same_directory() as home, ThreadPoolExecutor() as pool:
        started = [pool.submit(run, home / str(n), editor, patterns, step) for n, (editor, step) in enumerate(runs)]
        want, turned, got, got_turned = (answers.result() for answers in started)
        known = [case for case in want if want[case] == turned.get(case)]
        for n, (pattern, text) in enumerate([case for case in known if want[case] != got[case]][:150]):
            if r"\z(" not in pattern:
                alone = run(home / f"alone{n}", ORACLE, [pattern], 1, [TEXTS[text]])
                want[pattern, text] = alone.get((pattern, 0), got[pattern, text])
    for name, cases, one, other in [("rvim, rvim in the other order", got, got, got_turned), ("nvim, rvim", known, want, got)]:
        failed = [case for case in cases if one[case] != other[case]]
        for case in failed[:2]:
            print(f"--- {name}: {case}\n{one[case]}\n{other[case]}")
        if failed:
            raise SystemExit(f"FAIL: {name}: {len(failed)} of {len(cases)} differ: {'; '.join(map(str, failed[:60]))}")
    print(f"PASS: nothing of earlier executions ({len(got)} cases, {len(known)} with one answer in nvim)")


if __name__ == "__main__":
    main()

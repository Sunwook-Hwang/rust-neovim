#!/usr/bin/env python3
"""`:syntax` subcommand messages, listings and toggles match nvim 0.12.6.

Also pins `:syntax list` keyword order (nvim's hashtab order). Covers the typed `:syntax` error kinds (E28/E390/E391/E392/E398/E399/E401/E402/
E404/E405/E406/E407/E408/E409/E410/E475/E789/E395/E844/E393), `:syntax clear`
with groups/clusters, the toggles (conceal/case/spell/foldlevel, query and set,
illegal argument), `:syntax list` of keywords/matches/regions/clusters/links
with sync info, `:syntax iskeyword` listing, `:syntime` arguments and `|`
command chaining after `:syntax sync`/toggles/`:syntax clear`.

Usage: syntax_cmd_messages_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Try(cmd) abort
  try
    let g:out += [a:cmd .. ' => ' .. join(split(execute(a:cmd), "\n"), ' | ')]
  catch
    let g:out += [a:cmd .. ' !! ' .. v:exception]
  endtry
endfunc
" Last error of a command that may give several (try/catch only sees the first).
func TryLast(cmd) abort
  let v:errmsg = ''
  silent! execute a:cmd
  let g:out += [a:cmd .. ' ~~ ' .. v:errmsg]
endfunc
func Setup() abort
  syntax clear
  syntax keyword Kw foo bar contained
  syntax keyword Kw2 baz nextgroup=Kw skipwhite
  syntax match Num +\<\d\+\>+ contains=@Clu
  syntax region Str matchgroup=Delim start=+"+ skip=+\\"+ end=+"+ contains=ALLBUT,Num
  syntax region Cmt start=+/\*+ end=+\*/+ keepend extend
  syntax cluster Clu contains=Kw,Kw2
  syntax cluster Clu2 add=Num remove=Kw2
  highlight link Kw2 Kw
  syntax sync minlines=7 maxlines=30 linebreaks=2
endfunc
enew!
call setline(1, ['foo 12 "q" baz bar', '/* c */ 7'])
call Setup()
for cmd in ['syntax list', 'syntax list Kw', 'syntax list Str', 'syntax list @Clu',
      \ 'syntax list @Clu2', 'syntax list @Nope', 'syntax list NoSuchGroup',
      \ 'syntax sync', 'syntax sync fromstart', 'syntax sync',
      \ 'syntax sync ccomment Cmt', 'syntax sync', 'syntax sync linebreaks=3', 'syntax sync',
      \ 'syntax sync maxlines=9', 'syntax sync',
      \ 'syntax sync minlines=4 | let g:chained = 1', 'echo g:chained',
      \ 'syntax iskeyword', 'syntax iskeyword @,48-57,_', 'syntax iskeyword',
      \ 'syntax iskeyword clear', 'syntax iskeyword',
      \ 'syntax conceal', 'syntax conceal on', 'syntax conceal', 'syntax conceal off',
      \ 'syntax conceal maybe', 'syntax case', 'syntax case ignore', 'syntax case',
      \ 'syntax case match', 'syntax case wrong', 'syntax spell', 'syntax spell toplevel',
      \ 'syntax spell', 'syntax spell notoplevel', 'syntax spell default', 'syntax spell x',
      \ 'syntax foldlevel', 'syntax foldlevel minimum', 'syntax foldlevel', 'syntax foldlevel start',
      \ 'syntax foldlevel huh', 'syntax case ignore | let g:t2 = 2', 'echo g:t2',
      \ 'syntax nosuchcmd', 'syntax 123', 'syntax',
      \ 'syntax clear @Nope', 'syntax clear Nope', 'syntax clear @Clu', 'syntax list @Clu',
      \ 'syntax clear Kw2', 'syntax list Kw2', 'syntax clear Num Cmt', 'syntax list',
      \ 'syntax clear | let g:t3 = 3', 'echo g:t3', 'syntax list',
      \ 'syntax keyword', 'syntax keyword Kw x[yz', 'syntax keyword Kw a contains=Kw',
      \ 'syntax keyword Kw b cchar=xx', 'syntax match', 'syntax match M /abc',
      \ 'syntax match M /abc/x', 'syntax match M /a/ contains=Nope2',
      \ 'syntax match M /a/ contains=Num,ALL', 'syntax match M /a/ containedin=@Nope3',
      \ 'syntax match M /a/ nextgroup=', 'syntax match M /a/ conceal cchar=', 'syntax match M /a/ grouphere',
      \ 'syntax region R', 'syntax region R start=/a/', 'syntax region R end=/a/ start',
      \ 'syntax region R start=/a/ end=/b/ matchgroup', 'syntax region R start=/a/ end=/b/ bogus=1',
      \ 'syntax cluster', 'syntax cluster C x', 'syntax cluster C contains=Nope4',
      \ 'syntax include', 'syntax include @I /no/such/file.vim',
      \ 'syntax sync match S grouphere Nope5 /x/', 'syntax sync region S2 start=/a/ end=/b/ groupthere',
      \ 'syntime', 'syntime bogus', 'syntime on', 'syntime off', 'syntime clear', 'syntime report',
      \ 'syntax match G1 /g/ contains=Kw.*', 'syntax list G1', 'syntax match G2 /g/ contains=.*Clu.*',
      \ 'syntax list G2', 'syntax match G3 /g/ contains=[', 'syntax match G4 /g/ contains=NoMatch.*',
      \ 'syntax match G5 /g/ contains', 'syntax match G6 /g/ contains=', 'syntax match G7 /g/ contains=Kw,',
      \ 'syntax list G7', 'syntax match G8 /g/ contains=TOP,Kw', 'syntax list G8',
      \ 'syntax match G9 /g/ contains=CONTAINED', 'syntax list G9', 'syntax match G10 /g/ nextgroup=ALL',
      \ 'syntax match G11 /g/ contains=Kw , Num', 'syntax list G11', 'syntax match G12 /g/ contains = Kw',
      \ 'syntax list G12', 'syntax match G13 /g/ contains=@Clu,K\w\+', 'syntax list G13',
      \ 'syntax cluster GC contains=Kw.* add=N.* remove=Kw2', 'syntax list @GC',
      \ 'syntax cluster GC add', 'syntax cluster GC remove=', 'syntax cluster GC add=Kw|let g:t4 = 4',
      \ 'echo g:t4', 'syntax list @GC', 'syntax keyword GK x nextgroup=Kw.*,Num skipwhite', 'syntax list GK']
  call Try(cmd)
endfor
call Setup()
for i in range(1, 30)
  call Try('syntax cluster K' .. i .. ' contains=Kw')
endfor
call Try('syntax list @K30')
call Setup()
for cmd in ['syntax cluster LC contains=', 'syntax cluster LC remove=', 'syntax cluster LC add',
      \ 'syntax cluster LC add=Nope6', 'syntax cluster LC add=Kw,', 'syntax cluster LC add=Kw x',
      \ 'syntax cluster LC contains=[', 'syntax cluster LC add=ALL', 'syntax cluster LC',
      \ 'syntax cluster', 'syntax match LM /a/ contains=', 'syntax match LM /a/ contains=Nope7',
      \ 'syntax match LM /a/ contains', 'syntax region LR start=/a/ end=/b/ contains=ALL,Kw,Nope8',
      \ 'syntax keyword OK1 contained one conceal two cchar=* three', 'syntax keyword OK2 a cchar=',
      \ 'syntax keyword OK3 a cchar=\x01', 'syntax keyword OK4 a b\\ c d', 'syntax keyword OK5 x[y',
      \ 'syntax match OM1 /m\n/ display fold transparent', 'syntax match OM2 /m$/ excludenl',
      \ 'syntax match OM3 +m+ms=s+1,me=e-1 conceal cchar=@ skipnl', 'syntax match OM4 /m/ms=',
      \ 'syntax match OM5 /m/ junk', 'syntax match OM6 /m/ contains=Kw | let g:t5 = 5', 'echo g:t5',
      \ 'syntax match OM7 /m', 'syntax match OM8 /a/ grouphere Kw',
      \ 'syntax region OR1 matchgroup=Kw start=/a/ skip=/\\a/ end=/b$/ matchgroup=NONE end=/c/ keepend',
      \ 'syntax region OR2 start=/a/ skip=/x/ skip=/y/ end=/b/', 'syntax region OR3 start /a/ end=/b/',
      \ 'syntax region OR4 start=/a/ end=', 'syntax region OR5 start=/a/ end=/b/ matchgroup=',
      \ 'syntax region OR6 start=/\z(a\)/ end=/\z1/ extend', 'syntax region OR7 end=/b/',
      \ 'syntax region OR8 start=/a/ end=/b/ matchgroup=Nope9 end=/c/', 'syntax region OR9 start=/a/ end=/b/x',
      \ 'syntax sync region OS1 start=/a/ end=/b/', 'syntax sync match OS2 grouphere OS1 /x/',
      \ 'syntax sync match OS3 groupthere NONE /y/', 'syntax sync match OS4 grouphere OM1 /z/',
      \ 'syntax sync match OS5 grouphere', 'syntax match OS6 /x/ conceal cchar=ab']
  call TryLast(cmd)
endfor
for cmd in ['syntax list OK1', 'syntax list OK4', 'syntax list OM1', 'syntax list OM2', 'syntax list OM3',
      \ 'syntax list OR1', 'syntax list OR6', 'syntax list OS1', 'syntax sync']
  call Try(cmd)
endfor
" Keyword listing order follows nvim's hashtab: collisions, growth, removal, case ignore.
syntax clear
syntax keyword KwA a q aa qq foo bar baz qux
for i in range(1, 60)
  execute 'syntax keyword KwB w' .. i .. ' x' .. (i * 7)
endfor
call Try('syntax list KwA')
call Try('syntax list KwB')
syntax clear KwA
call Try('syntax list KwB')
syntax keyword KwA again a zz
call Try('syntax list KwA')
syntax case ignore
syntax keyword KwC Alpha BETA gamma Delta
syntax case match
call Try('syntax list KwC')
" :syntime report layout: names, counts and patterns cut to 'columns' - 70 (times masked;
" rows sorted because the report orders them by measured time).
syntax clear
syntax match STA /fo\+/
syntax match STB /[0-9]\+\(xyzzy\)\=\s*\(abcdefgh\)\=/
syntax region STR start=/"/ end=/"/
syntime clear
syntime on
for l in range(1, line('$'))
  for c in range(1, len(getline(l)))
    call synID(l, c, 1)
  endfor
endfor
syntime off
for cols in [80, 120]
  let &columns = cols
  let g:out += ['syntime report ' .. cols .. ' => '
        \ .. join(sort(split(substitute(execute('syntime report'), '\d\+\.\d\+', 'T', 'g'), "\n")), ' | ')]
endfor
call writefile(g:out, $PROBE_OUT)
qa!
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE, encoding="utf-8")
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=120)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("syntax_cmd_messages_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 120:
        print("syntax_cmd_messages_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("syntax_cmd_messages_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"syntax_cmd_messages_parity: FAIL ({len(want)} vs {len(got)} lines)\n"
              + "\n".join(diff[:10]))
        return 1
    print(f"syntax_cmd_messages_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

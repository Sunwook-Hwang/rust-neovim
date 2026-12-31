#!/usr/bin/env python3
"""The commands of scripts, packages, diffs and profiles as in nvim.

:source, :finish, :scriptencoding, :scriptnames, :runtime, :packadd, :packloadall, :options, the diff
commands, :profile, :endfunction and the :lcd that :vimgrep runs. Each probe is a list of command lines
that runs in both editors: messages, errors, windows, their texts, cursors and options must be equal.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

FILES = {
    "finish.vim": "let g:log += ['a']\nfinish\nlet g:log += ['b']\n",
    "try.vim": "try\nlet g:log += ['t']\nfinish\nfinally\nlet g:log += ['f']\nendtry\nlet g:log += ['no']\n",
    "try_loop.vim": "for i in [1, 2]\ntry\nif i == 2 | finish | endif\nfinally\nlet g:log += [i]\nendtry\nendfor\nlet g:log += ['no']\n",
    "drop.vim": "try\ntry\nfinish\nfinally\nthrow 'mine'\nendtry\ncatch /mine/\nlet g:log += ['c']\nendtry\nlet g:log += ['on']\n",
    "nested.vim": "source finish.vim\nlet g:log += ['back']\nexe 'finish'\nlet g:log += ['no']\n",
    "called.vim": "func! Fin()\n  finish\nendfunc\ncall Fin()\nlet g:log += ['after']\n",
    "enc.vim": 'scriptencoding latin1\nlet g:log += ["x\udce9y"]\nscriptencoding utf-8\nlet g:log += ["é"]\n',
    "enc_bad.vim": "scriptencoding nosuchenc\nlet g:log += ['e']\nscriptencoding\nlet g:log += ['f']\n",
    "keys.txt": "ione\x1botwo\x1b",
    "err.vim": "let x = nosuch\nlet g:log += ['next']\nendfunction\nfunc! s:F()\nendfunction\nendfunction\n",
    "code.lua": "vim.g.log = vim.list_extend(vim.g.log, { 'lua' })\n",
    "one.txt": "a\nb\nc\nd\ne\nf\n",
    "two.txt": "a\nB\nc\nd\nnew\ne\nf\n",
    "three.txt": "a\nb\nc\nx\ne\nf\ng\n",
    "one.patch": "--- one.txt\n+++ one.txt\n@@ -1,3 +1,4 @@\n a\n-b\n+patched\n+more\n c\n",
    "bad.patch": "no patch at all\n",
    "rt/some/thing.vim": "let g:log += ['thing']\n",
    "rt/pack/p/opt/plug/plugin/p.vim": "let g:log += ['plug']\n",
    "rt/pack/p/opt/plug/ftdetect/f.vim": "let g:log += ['detect']\n",
    "rt/pack/p/start/begin/plugin/s.vim": "let g:log += ['begin']\n",
    "sub/deep.txt": "needle\n",
}
DIFF = ["edit one.txt", "diffsplit two.txt"]
PROBES = [
    *([f"source {name}"] for name in FILES if name.endswith((".vim", ".lua")) and "/" not in name),
    ["source"], ["source nosuch.vim"], ["source! nosuch.txt"], ["enew", "source! keys.txt"],
    ["enew", "source! keys.txt | let g:log += ['bar']"], ["for i in [1] | source! keys.txt | endfor"],
    ["1source finish.vim"], ["edit finish.vim", "source"], ["edit finish.vim", "1source"],
    ["edit finish.vim", "3source"], ["noautocmd edit code.lua", "source"], ["noautocmd edit code.lua", "%lua"],
    ["edit finish.vim", "source!"], ["edit finish.vim", "%source"], ["edit try.vim", "source"],
    ["edit one.txt", "source"], ["lua"], ["finish"], ["if 1 | finish | endif"], ["scriptencoding"],
    ["scriptencoding utf-8"], ["scriptnames nosuch"], ["scriptnames one.txt"], ["9999scriptnames"],
    ["0scriptnames"], ["source finish.vim", "exe getscriptinfo(#{name: 'finish.vim'})[0].sid .. 'scriptnames'"],
    ["scriptnames two.txt | let g:log += ['bar']"], ["edit one.txt", "set modified", "scriptnames two.txt"],
    ["edit one.txt", "set modified nohidden", "scriptnames! two.txt"],
    ["runtime some/thing.vim"], ["runtime! some/thing.vim"], ["runtime nosuch"], ["runtime"],
    ["runtime START some/thing.vim"], ["runtime PACK plugin/p.vim"], ["runtime ALL some/*.vim"],
    ["runtime OPT plugin/p.vim"], ["runtime some/thing.vim nosuch.vim"], ["verbose runtime nosuch"],
    ["packadd plug"], ["packadd! plug"], ["packadd nosuch"], ["packadd"], ["packadd plug | let g:log += ['bar']"],
    ["packloadall"], ["packloadall!"], ["packloadall! | packloadall!"],
    ["options"], ["vertical options"], ["edit one.txt", "topleft options"],
    DIFF, [*DIFF, "diffoff"], [*DIFF, "diffoff!"], [*DIFF, "diffupdate"], [*DIFF, "diffupdate!"],
    [*DIFF, "2", "diffget"], [*DIFF, "2", "diffput"], [*DIFF, "%diffget"], [*DIFF, "%diffput"],
    [*DIFF, "5diffget"], [*DIFF, "4,5diffget"], [*DIFF, "6diffput"], [*DIFF, "$", "diffget"],
    [*DIFF, "normal! 2Gdo"], [*DIFF, "normal! 2Gdp"], [*DIFF, "exe 'normal! 2G' .. bufnr('one.txt') .. 'do'"],
    [*DIFF, "normal! 2G99do"], [*DIFF, "diffget nosuch"], [*DIFF, "diffget 9999"], [*DIFF, "diffget one"],
    [*DIFF, "exe '2diffget' bufnr('one.txt')"], [*DIFF, "exe '2diffget' bufnr('two.txt')"],
    [*DIFF, "diffsplit three.txt", "2diffget"], [*DIFF, "diffsplit three.txt", "2diffget one"],
    [*DIFF, "wincmd p", "set nomodifiable", "diffput"], [*DIFF, "set nomodifiable", "2diffget"],
    [*DIFF, "2diffget | let g:log += ['bar']"], ["edit one.txt", "diffthis", "new two.txt", "diffthis", "2diffget"],
    ["edit one.txt", "diffget"], ["edit one.txt", "diffput"], ["edit one.txt", "diffthis", "diffget"],
    ["edit one.txt", "vertical diffsplit two.txt"], ["edit one.txt", "diffsplit"], ["edit one.txt", "diffsplit nosuch.txt"],
    ["edit one.txt", "diffsplit +3 two.txt"], ["edit one.txt", "diffsplit two.txt | 2diffget"],
    ["edit one.txt", "diffpatch one.patch"], ["edit one.txt", "vert diffpatch one.patch"],
    ["edit one.txt", "diffpatch bad.patch"], ["edit one.txt", "diffpatch nosuch.patch"], ["edit one.txt", "diffpatch"],
    ["enew", "call setline(1, ['a', 'b', 'c'])", "diffpatch one.patch"],
    ["profile"], ["profile nosuch"], ["profile func x"], ["profile start"], ["profile stop"],
    ["profile start prof.txt", "profile func Nosuch*", "profile pause", "profile continue", "profile file *x.vim",
     "profdel func *", "profile dump", "profile stop"],
    ["profile start   prof.txt", "profile stop", "let g:log += [filereadable('prof.txt')]"],
    ["endfunction"], ["endfunction x"], ["func! X()", "endfunction"],
    ["edit one.txt", "vimgrep /needle/ sub/*"], ["edit one.txt", "vimgrep /needle/j **/*.txt"],
    ["edit one.txt", "lcd sub", "vimgrep /needle/ deep.txt", "let g:log += [getcwd(), haslocaldir()]"],
    ["set autochdir", "edit one.txt", "vimgrep /needle/ sub/*", "let g:log += [getcwd()]"],
]  # fmt: skip
DRIVER = r"""
let s:probes = json_decode(join(readfile('probes.json'), ''))
let s:out = []
func! s:State()
  let state = []
  for w in range(1, winnr('$'))
    let b = winbufnr(w)
    let state += [[bufname(b), getbufline(b, 1, 40), line('.', win_getid(w)), winwidth(w), winheight(w),
      \ getwinvar(w, '&diff'), getwinvar(w, '&fdm'), getwinvar(w, '&scb'), getbufvar(b, '&mod'), getbufvar(b, '&ft')]]
  endfor
  return [state, winnr()]
endfunc
func! Run()
  for s:lines in s:probes
    let [g:log, v:errmsg, s:step] = [[], '', []]
    for s:line in s:lines
      let v:errmsg = ''
      try
        let s:text = execute(s:line, '')
      catch
        let s:text = v:exception
      endtry
      let s:step += [[s:text, v:errmsg]]
    endfor
    call feedkeys('', 'x')
    let s:out += [[s:lines, g:log, s:step, s:State(), getcwd()]]
    silent! diffoff!
    silent! only!
    set noautochdir hidden modifiable
    exe 'cd' g:home
    silent! %bwipe!
    call setqflist([], 'f')
  endfor
  call writefile([json_encode(s:out)], g:home .. '/out')
endfunc
let g:home = getcwd()
call Run()
qall!
"""


def run(binary: str) -> list:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        for name, text in FILES.items():
            path = home / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", errors="surrogateescape")
        (home / "probes.json").write_text(json.dumps(PROBES))
        (home / "driver.vim").write_text(DRIVER)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "--cmd", f"set rtp^={home}/rt | set packpath={home}/rt",
             "-S", "driver.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        text = out.read_text(errors="surrogateescape").replace(str(home), "<home>")
        text = re.sub(r"/[^ '\"]*/nvim\.[^/'\"]+/\w+/", "<tmp>/", text)
        return json.loads(re.sub(r"/[^ '\"]*/runtime/", "<runtime>/", text))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    bad = 0
    for want, got in zip(run(str(oracle_path())), run(rvim), strict=True):
        if "-v" in sys.argv:
            print(json.dumps(want)[:600])
        if want != got:
            bad += 1
            print(f"FAIL {want[0]!r}")
            for a, b in zip(want[1:], got[1:], strict=True):
                if a != b:
                    print(f"  rvim {str(b)[:400]}\n  nvim {str(a)[:400]}")
    print(f"commands of scripts, packages and diffs: {len(PROBES)} probes, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())

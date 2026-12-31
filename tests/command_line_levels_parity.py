#!/usr/bin/env python3
"""A command line, its text, colours and prompt, and the lines opened from it, as in nvim 0.12.6.

Each case types into a command line and records, while the line is open, what getcmdline() and its
relatives say and what an external command line is sent; most cases open a second and a third line
from the first one (CTRL-R =, CTRL-\\ e, input()), and look at the outer line again after it.

Usage: command_line_levels_parity.py [rvi-binary]
"""
from __future__ import annotations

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
set lines=20 columns=60 noswapfile
lua << EOF
EV, NS = {}, vim.api.nvim_create_namespace('lines')
function Attach()
  vim.ui_attach(NS, {ext_cmdline = true}, function(event, ...)
    if event:match('^cmdline') then EV[#EV + 1] = event .. ' ' .. vim.json.encode({...}) end
  end)
end
EOF
func Look()
  call add(g:seen, [getcmdtype(), getcmdline(), getcmdpos(), getcmdscreenpos(), getcmdprompt(), getcmdcompltype(), getcmdcomplpat()])
  return ''
endfunc
func Halves(text)
  let half = len(a:text) / 2
  return half ? [[0, half, 'Search'], [half, len(a:text), 'Error']] : []
endfunc
func Broken(text)
  return [[3, 2, 'Search']]
endfunc
func Throws(text)
  throw 'broken'
endfunc
func Redraws(text)
  redraw
  return [[0, 1, 'Search']]
endfunc
func Ask(...)
  let g:answer = call('input', a:000)
  return g:answer
endfunc
func Set(...)
  call add(g:seen, call('setcmdline', a:000))
  return ''
endfunc
func Case(name, keys)
  enew!
  call setline(1, ['some words to change', 'more words'])
  let g:seen = [] | let g:answer = 'none' | let v:errmsg = '' | let @a = '' | lua EV = {}
  try
    call feedkeys(a:keys, 'tx')
  catch
    call add(g:seen, v:exception)
  endtry
  while getcmdwintype() != '' | quit | endwhile
  call add(g:out, join([a:name, mode(1), string(g:seen), string(g:answer), v:errmsg, string(getline(1, '$')), histget(':', -1), histget('@', -1), string(luaeval('EV'))], ' | '))
endfunc
cnoremap <expr> <F2> Look()
cnoremap <F3> <C-\>eAsk('inner: ', 'xy')<CR>
let s:look = "\<F2>"
let s:lines = {'ex': ':let g:x = ', 'search': '/wor', 'back': '?wor'}
let s:insides = {
      \ 'register': "\<C-r>=" .. s:look .. "'ab'" .. s:look .. "\<CR>",
      \ 'left': "\<C-r>=1+" .. s:look .. "\<Esc>",
      \ 'two registers': "\<C-r>=\<C-r>=" .. s:look .. "12" .. s:look .. "\<CR>" .. s:look .. "\<CR>",
      \ 'input': "\<C-r>=Ask('q: ', 'preset', 'file')\<CR>" .. s:look .. "more" .. s:look .. "\<CR>",
      \ 'input left': "\<C-r>=Ask({'prompt': 'q: ', 'cancelreturn': 'gone'})\<CR>zz" .. s:look .. "\<Esc>",
      \ 'eval': "\<C-\>eAsk('e: ', getcmdline())\<CR>" .. s:look .. "\<CR>",
      \ 'mapped': "\<F3>" .. s:look .. "\<CR>",
      \ 'secret': "\<C-r>=inputsecret('s: ')\<CR>abc" .. s:look .. "\<CR>",
      \ 'set': "\<C-r>=Set('other', 2)\<CR>",
      \ 'set long': "\<C-r>=Set(repeat('l', 300))\<CR>",
      \ 'color': "\<C-r>=Ask({'prompt': 'c: ', 'highlight': 'Halves'})\<CR>abcdef" .. s:look .. "\<CR>",
      \ 'bad color': "\<C-r>=Ask({'prompt': 'c: ', 'highlight': 'Broken'})\<CR>abcdef\<CR>",
      \ 'throwing color': "\<C-r>=Ask({'prompt': 'c: ', 'highlight': 'Throws'})\<CR>abcdef\<CR>",
      \ 'window': "\<C-f>ix\<Esc>\<CR>",
      \ }
let s:ends = {'run': "\<CR>", 'leave': "\<Esc>", 'type on': "zz\<Left>\<BS>" .. s:look .. "\<End>\<C-w>" .. s:look .. "\<Esc>"}
for s:ui in [0, 1]
  if s:ui | lua Attach()
  endif
  for s:global in ['', 'Halves', 'Broken', 'Throws', 'Redraws', 'Missing']
    unlet! g:Nvim_color_cmdline
    if s:global != '' | let g:Nvim_color_cmdline = s:global | endif
    for [s:n, s:start] in sort(items(s:lines))
      for [s:i, s:inside] in sort(items(s:insides))
        for [s:e, s:end] in sort(items(s:ends))
          call Case(join([s:ui, s:global, s:n, s:i, s:e], ', '), s:start .. s:look .. s:inside .. s:look .. s:end)
        endfor
      endfor
    endfor
  endfor
  unlet! g:Nvim_color_cmdline
  " Every length around the sizes at which the text gets a new buffer, typed and inserted at the start.
  for s:size in range(70, 125) + range(195, 245, 7) + [1000]
    let @b = repeat('é', s:size / 2) .. repeat('x', s:size % 2)
    call Case('paste ' .. s:size, ":\<C-r>b" .. s:look .. "\<Home>\<C-r>b" .. s:look .. "\<C-u>" .. s:look .. "\<Esc>")
    call Case('typed ' .. s:size, ":" .. repeat('y', s:size) .. s:look .. "\<Home>\"" .. s:look .. "\<CR>")
  endfor
  " Special characters that wait at the cursor, overstrike, and a completion in a long line.
  for s:keys in ["\<C-v>065", "\<C-k>a:", "\<Insert>\<Home>ab", "\<C-r>\<Esc>", "set fold\<C-a>", repeat('x', 90) .. "\<Home>set foldmeth\<Tab> ", "e /none/a\<Tab>"]
    call Case('keys ' .. strtrans(s:keys), ':some' .. "\<C-u>" .. s:keys .. s:look .. "\<Esc>")
  endfor
endfor
call writefile(g:out, $PROBE_OUT, 'S')
qall!
"""


def run(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    script, out = home / "probe.vim", home / "out"
    script.write_text(PROBE)
    env = editor_env(binary, home, PROBE_OUT=str(out))
    done = subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)], env=env, cwd=home,
                          stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=600)
    if not out.is_file():
        raise SystemExit(f"FAIL: {binary} wrote no results (rc {done.returncode}): {done.stderr[-800:]}")
    return out.read_text().split("\n")


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory() as tmp:
        want, got = run(ORACLE, Path(tmp) / "nvim"), run(binary, Path(tmp) / "rvim")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:8]:
        at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        print(f"{a[:70]}\n  nvim: ...{a[max(0, at - 60):at + 120]}\n  rvim: ...{b[max(0, at - 60):at + 120]}")
    if bad or len(want) != len(got) or len(want) < 1000:
        print(f"FAIL: {len(bad)} of {len(want)} cases differ ({len(got)} from rvim)")
        return 1
    print(f"PASS: {len(want)} command lines are those of nvim")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

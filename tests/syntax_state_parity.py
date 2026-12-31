#!/usr/bin/env python3
"""Regex syntax highlighting: the same groups as nvim 0.12.6 in every cell, at a bounded cost (#550).

usage: syntax_state_parity.py <editor> [filetype ...]

1. Eleven filetypes: after a jump to the end and back, scrolling, typing in the middle, each kind of
   ":syntax sync", very long lines, ":syntax on" after loading, folds and spell checking, the
   synstack() of every cell of the lines around the cursor equals nvim's.
2. ":syntax" commands given between redraws (new, cleared and re-clustered items, "nextgroup",
   "containedin", "transparent") take effect as in nvim.
3. Patterns that cannot start at a place cost next to nothing there (macOS). #550 was a PHP file that
   ran into 'redrawtime' and lost its colours because every column copied all patterns of the
   syntax. Time depends on the load of the machine and on the build, so this counts retired
   instructions and compares each editor with itself: 1500 more "contained" patterns must not
   make highlighting the same text dearer by a larger factor than in nvim.
"""

import json
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim, runtime_for, without_time  # noqa: E402

# One realistic block per filetype; § stands for the number of the repetition.
BLOCKS = {
    "c": r'''/* Block §: a comment that
 * goes on for a few lines, TODO tidy up. */
#include <stdio.h>
#define LIMIT_§(x) ((x) > 0x1F ? 10L : 'a')
#if 0
static int unused_§;
#else
static const char *name_§ = "text\t%d \"quoted\" %5.2f\n";
#endif

static int run_§(struct item *it, unsigned long count)
{
  for (size_t i = 0; i < count; i++) {  // walk the items
    if (it[i].value == LIMIT_§(3) && it[i].next != NULL) {
      printf(name_§, it[i].value, 1.5e3);
      return (int)sizeof(struct item);
    }
  }
  return -1;
}
''',
    "php": r'''<?php
/** Doc comment §
 * @param array $items
 */
class Item§ extends Base implements Countable {
    private $list = array("x$b", 'one\'two', 1);
    public function run(array $items, $n = 0x1f) {
        foreach ($items as $key => $value) { // foo
            if ($value['id'] === null && strlen("a{$value}b") > 3) {
                echo "Value: {$this->list[0]} \n";
                return $this->total + 1.5;
            }
        }
        # shell comment
        return <<<EOT
heredoc $key text
EOT;
    }
}
?>
<div class="row §"><b><?= $title ?></b></div>
''',
    "html": r'''<!-- block § -->
<div class="row" id="r§" style="color: red">
  <p>Some <b>bold &amp; <i>nested</i></b> text &copy; 2024</p>
  <a href="https://example.org/§?a=1&amp;b=2">link <em>text</em></a>
  <script type="text/javascript">
    // comment
    var x§ = { a: "str", b: 12, f: function (y) { return y + 1; } };
    if (x§.b > 3) { console.log('it\'s'); }
  </script>
  <style>
    .row { margin: 0 auto; color: #ff00aa; }
  </style>
  <input type="text" disabled value='v'>
  <h2>Title §</h2>
</div>
''',
    "sh": r'''#!/bin/bash
# block § comment TODO
run_§() {
  local name="$1" count=${2:-10}
  if [ -z "$name" ] && [[ $count -gt 3 ]]; then
    echo "no name: ${name%%.*} $(date +%s)" >&2
    return 1
  fi
  for f in *.txt; do
    case "$f" in
      a*|b*) printf '%s\n' "$f" ;;
      *) grep -q 'x y' "$f" || continue ;;
    esac
  done
  while read -r line; do total=$((total + ${#line})); done <<EOF
here $name doc
EOF
}
''',
    "vim": r'''" Block § comment TODO
if exists('g:loaded_§') | finish | endif
let g:loaded_§ = 1
function! s:Run§(name, ...) abort
  let l:count = get(a:, 1, 0x1f)
  for item in range(10)
    if item =~# '^\s*\(foo\|bar\)' && a:name !=? "x\<CR>y"
      call add(s:list, printf('%d: %s', item, a:name[1:3]))
      echohl WarningMsg | echo "message" | echohl None
    endif
  endfor
  return l:count + 1.5
endfunction
augroup Group§
  autocmd! BufRead,BufNewFile *.txt setlocal tabstop=8 noexpandtab
augroup END
nnoremap <silent> <leader>a :<C-u>call <SID>Run§('a')<CR>
highlight default link MyGroup§ Comment
syntax match MyMatch§ /foo\zsbar/ contained containedin=ALL
''',
    "java": r'''/**
 * Block § doc comment. {@code x}
 * @param name the name
 */
package org.example.p§;
import java.util.List;
@SuppressWarnings("unchecked")
public final class Item§<T extends Comparable<T>> implements Runnable {
    private static final int LIMIT = 0x1F;
    protected String name = "text \"quoted\" \n" + 'c';
    @Override
    public void run() throws IllegalStateException {
        for (int i = 0; i < LIMIT; i++) { // walk
            if (name != null && i > 3L) {
                System.out.println(String.format("%d", i));
            } else { throw new IllegalStateException("bad"); }
        }
    }
}
''',
    "ruby": r'''# Block § comment TODO
require 'json'
module Mod§
  class Item < Base
    attr_reader :name, :count
    LIMIT = 0x1f
    def run(items, opt: nil)
      items.each_with_index do |item, i|
        next if item.nil? || item =~ /^\s*(foo|bar)#{i}/
        puts "value: #{item[:id]} \n" unless @quiet
        @total += 1.5
      end
      %w[a b c].map { |x| x.to_sym }
    end
  end
end
=begin
block comment
=end
''',
    "python": r'''# Block § comment TODO
import os
from sys import path as p§

@decorator(arg=1)
class Item§(Base):
    """Doc string
    over lines."""
    LIMIT = 0x1F

    def run(self, items, *args, name=None):
        for i, item in enumerate(items):
            if item is not None and i > 3.5e2:
                print(f"value {item!r}", 'it\'s', r"raw\d")
            elif item in (True, False):
                raise ValueError("bad %s" % item)
        return lambda x: x + 1j
''',
    "javascript": r'''/* Block §
 * comment TODO */
import { a, b } from './mod§.js';
const limit§ = 0x1F, re = /^\s*(foo|bar)[/]+/gi;
export default class Item§ extends Base {
  constructor(name = "text", ...rest) {
    super(name);
    this.name = `template ${name + 1} text`;
  }
  async run(items) {
    for (const item of items) { // walk
      if (item !== null && typeof item === 'string') {
        console.log('it\'s', item.length / 2);
      } else { throw new Error("bad"); }
    }
    return function () { return undefined; };
  }
}
''',
    "markdown": r'''# Block § title

Some *emphasis*, **strong** and `code` text with a [link](https://example.org/§ "title").
Second line_with_underscores and <b>html</b> &amp; entity.

- item one
- item two
  1. nested

> quote text

```
fenced code
```

Setext §
--------

    indented code

| a | b |
|---|---|
''',
    "lua": r'''-- Block § comment TODO
--[[ long
comment ]]
local M§ = {}
local limit = 0x1F
function M§.run(items, ...)
  for i, item in ipairs(items) do
    if item ~= nil and i > 3.5e2 then
      print(("value %d"):format(i), 'it\'s', [[long
string]])
    elseif not item then
      error("bad\n")
    end
  end
  return setmetatable({ a = 1, ['b'] = true }, { __index = function(t, k) return k end })
end
''',
}


def sample(filetype: str, lines: int) -> str:
    """At least `lines` lines of `filetype`."""
    block = BLOCKS[filetype]
    count = lines // block.count("\n") + 1
    return "".join(block.replace("§", str(i)) for i in range(count))


COMMON = r"""
-- The lua and markdown filetype plugins would highlight with tree-sitter instead.
vim.treesitter.start = function() end
vim.o.more = false
vim.o.redrawtime = 1000000
vim.o.lines, vim.o.columns = 30, 100
local out = {}
local function names(l, c)
  local s = {}
  for _, id in ipairs(vim.fn.synstack(l, c)) do s[#s + 1] = vim.fn.synIDattr(id, 'name') end
  local top = vim.fn.synID(l, c, 1)
  local shown = vim.fn.synIDattr(vim.fn.synIDtrans(vim.fn.synID(l, c, 0)), 'name')
  return table.concat(s, '>') .. '|' .. vim.fn.synIDattr(top, 'name') .. '|' .. shown
end
-- Runs of equal cells of the lines in the window (or `first` to `last`), after a redraw.
function Dump(tag, first, last, columns)
  vim.cmd('redraw')
  first, last = first or vim.fn.line('w0'), last or vim.fn.line('w$')
  for l = first, last do
    local line, previous = {}, nil
    for _, c in ipairs(columns or vim.fn.range(1, math.min(#vim.fn.getline(l), 200))) do
      local n = names(l, c)
      if n ~= previous then line[#line + 1] = c .. ':' .. n; previous = n end
    end
    out[#out + 1] = ('%s %d fold%d %s'):format(tag, l, vim.fn.foldlevel(l), table.concat(line, ' '))
  end
end
function Keys(k) vim.cmd('normal! ' .. vim.keycode(k)) end
function Finish()
  out[#out + 1] = vim.fn.execute('messages')
  local f = assert(io.open(vim.env.RESULT, 'w'))
  f:write(vim.json.encode(out)); f:close()
  vim.cmd('qa!')
end
"""

FILETYPE = r"""
local file = vim.env.SAMPLE
vim.cmd.edit(file)
Dump('open')
Keys('G') Dump('G')
Keys('gg') Dump('gg')
for _ = 1, 3 do Keys('<C-f>') vim.cmd.redraw() end Dump('page')
for _ = 1, 9 do Keys('<C-e>') vim.cmd.redraw() end Dump('line')
vim.cmd('redraw!') Dump('redraw!')
Keys('150Gzz')
for _, text in ipairs { 'x', '"', '"', "'", "'", '/*', '*/', '<!--', '-->', '{' } do
  Keys('A' .. text) Dump('type ' .. text, 145, 160)
end
Keys('O[[<Esc>') Dump('open line', 145, 160)
Keys('dd') Dump('delete line', 145, 160)
Keys('10dd') Dump('delete lines', 130, 150)
Keys('u') Dump('undo', 145, 160)
for _, sync in ipairs { 'fromstart', 'minlines=3', 'minlines=40 maxlines=60', 'ccomment', 'linebreaks=1' } do
  vim.cmd('syntax sync clear | syntax sync ' .. sync)
  for _, l in ipairs { 60, 210, 120 } do Keys(l .. 'Gzt') Dump(sync, l, l + 6) end
end
vim.cmd('edit!') Keys('100G')
vim.cmd('syntax off | syntax on') Dump('syntax on')
vim.o.foldmethod = 'syntax' Dump('fold', 90, 110) Keys('zR') Dump('unfolded', 90, 110)
vim.o.foldmethod = 'manual' Keys('zE')
vim.o.spell = true Dump('spell', 90, 100)
for l = 90, 100 do
  vim.fn.cursor(l, 1)
  out_spell = vim.fn.spellbadword()
  vim.g.spell = (vim.g.spell or '') .. table.concat(out_spell, ',') .. ';'
end
vim.cmd('echomsg g:spell')
vim.o.spell = false
local long = table.concat(vim.fn.getline(1, 120), ' '):sub(1, 5000)
vim.fn.setline(1, long) Keys('gg')
Dump('long', 1, 3, { 1, 50, 500, 1500, 2900, 2999, 3000, 3001, 4000, #long })
vim.o.synmaxcol = 0
vim.cmd('redraw!') Dump('long, no synmaxcol', 1, 1, vim.fn.range(1, #long, 61))
Dump('after long', 2, 3)
Finish()
"""

COMMANDS = r"""
local text = {}
for i = 1, 60 do
  text[i] = ({ 'foo (bar baz) "str foo" end', 'begin foo', '  inner foo bar 12', 'end bar', '' })[i % 5 + 1]
end
vim.api.nvim_buf_set_lines(0, 0, -1, true, text)
vim.cmd('syntax on')
local steps = {
  'syntax match Foo /foo/',
  'syntax region Paren start=/(/ end=/)/ contains=Bar',
  'syntax match Bar /bar/ contained',
  'syntax region Block matchgroup=Edge start=/begin/ end=/end/ contains=@Inside fold',
  'syntax cluster Inside contains=Foo',
  'syntax cluster Inside add=Bar,Number',
  'syntax match Number /\\d\\+/',
  'syntax match Everywhere /ba./ contained containedin=Paren,Block',
  'syntax keyword Key inner nextgroup=Next skipwhite',
  'syntax match Next /\\k\\+/ contained contains=FooPart',
  'syntax match FooPart /oo/ contained',
  'syntax cluster Inside remove=Foo',
  'syntax region String start=/"/ skip=/\\\\"/ end=/"/ contains=ALLBUT,Next,String',
  'syntax region Clear start=/(/ end=/)/ transparent contains=Foo',
  'syntax clear Foo',
  'syntax match Foo /foo\\zs / contains=NONE',
  'syntax clear @Inside',
  'syntax match Tail /end\\ze bar/ contains=TOP',
  'syntax clear Everywhere Paren',
  'syntax case ignore', 'syntax match Upper /FOO/',
  'syntax spell notoplevel', 'syntax conceal on',
  'syntax match Hidden /str/ containedin=ALL',
  'syntax clear', 'syntax match Foo /foo/',
}
Dump('none', 1, 12)
for _, step in ipairs(steps) do
  vim.cmd(step)
  Dump(step, 1, 12)
  Keys('G') Dump(step, 50, 60) Keys('gg')
end
Finish()
"""

COST = r"""
let g:text = repeat(['if (value == "text") { return call(12, alpha); }', 'x = y + 1'], 150)
call setline(1, g:text)
syntax on
syntax region Str start=/"/ end=/"/
syntax region Block start=/{/ end=/}/ contains=Str,Num
syntax match Num /\d\+/
for i in range($EXTRA)
  exe 'syntax match Never' . (i % 50) . ' /never seen ' . i . '/ contained'
endfor
syntax sync fromstart
set redrawtime=1000000
for i in range($ROUNDS)
  syntax sync fromstart
  normal! G
  redraw!
  for l in range(1, 300)
    call synID(l, 1, 1)
  endfor
endfor
qa!
"""


def environment(editor: Path, home: Path, **extra: str) -> dict[str, str]:
    """nvim's syntax files for both editors: the repository's runtime lacks the generated ones."""
    return editor_env(editor, home, VIMRUNTIME=str(runtime_for(pinned_nvim())), **extra)


def states(editor: Path, script: str, tmp: Path, **extra: str) -> list[str]:
    home = Path(tempfile.mkdtemp(dir=tmp))
    (home / "t.lua").write_text(COMMON + script)
    result = home / "result"
    run = subprocess.run(
        [editor, "--clean", "-n", "-i", "NONE", "--headless", "-S", home / "t.lua"],
        env=environment(editor, home, RESULT=str(result), **extra), stdin=subprocess.DEVNULL,
        capture_output=True, text=True, timeout=600)
    if not result.exists():
        raise SystemExit(f"FAIL {editor}: no result\n{run.stdout[-1500:]}{run.stderr[-1500:]}")
    return [without_time(row) for row in json.loads(result.read_text())]


def differences(name: str, got: list[str], want: list[str]) -> int:
    wrong = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        wrong.append((f"{len(got)} rows", f"{len(want)} rows"))
    for g, w in wrong[:3]:
        print(f"FAIL {name}\n  rvim: {g[:300]}\n  nvim: {w[:300]}")
    print(f"{'FAIL' if wrong else 'ok'}   {name}: {len(want)} rows, {len(wrong)} differ")
    return len(wrong)


def instructions(editor: Path, tmp: Path, extra: int, rounds: int) -> int:
    script = tmp / "cost.vim"
    script.write_text(COST)
    run = subprocess.run(
        ["/usr/bin/time", "-l", editor, "--clean", "-n", "-i", "NONE", "--headless", "-S", script],
        env=environment(editor, tmp, EXTRA=str(extra), ROUNDS=str(rounds)), stdin=subprocess.DEVNULL,
        capture_output=True, text=True, timeout=600)
    return int(re.search(r"(\d+)\s+instructions retired", run.stderr)[1])


def growth(editor: Path, tmp: Path) -> float:
    """How many times more highlighting costs with 1500 patterns that cannot start anywhere."""
    few, many = (instructions(editor, tmp, extra, 4) - instructions(editor, tmp, extra, 1)
                 for extra in (0, 1500))
    return many / few


def main() -> int:
    editor, oracle = Path(sys.argv[1]).resolve(), Path(pinned_nvim())
    wrong = 0
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        jobs = []
        for filetype in sys.argv[2:] or BLOCKS:
            path = tmp / f"sample.{dict(ruby='rb', python='py', javascript='js', markdown='md').get(filetype, filetype)}"
            path.write_text(sample(filetype, 300))
            jobs.append((filetype, FILETYPE, {"SAMPLE": str(path)}))
        jobs.append((":syntax commands between redraws", COMMANDS, {}))
        with ThreadPoolExecutor(3) as pool:
            rows = [[pool.submit(states, e, script, tmp, **extra) for e in (editor, oracle)]
                    for _, script, extra in jobs]
            for (name, _, _), (got, want) in zip(jobs, rows):
                wrong += differences(name, got.result(), want.result())
        if sys.platform == "darwin":
            got, want = growth(editor, tmp), growth(oracle, tmp)
            wrong += got > want * 1.05
            print(f"{'FAIL' if got > want * 1.05 else 'ok'}   1500 patterns that cannot start: "
                  f"{got:.2f}x the instructions, nvim {want:.2f}x")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())

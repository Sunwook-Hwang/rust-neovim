#!/usr/bin/env python3
"""The digraph functions and the getchar() family give the values and messages of nvim, also for
special keys, bytes above 0x7f, NUL and arguments that are too few characters, too many or a list.

Usage: python3 tests/digraph_getchar_parity.py target/release/rvi
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
local fn = vim.fn
vim.cmd([==[
  function! Try(name, args)
    let v:errmsg = ''
    try
      return string([call(a:name, a:args), v:errmsg])
    catch
      return substitute(v:exception, '^Vim\%((\a\+)\)\=:', '', '')
    endtry
  endfunction
  let g:texts = ['', 'a', 'a:', ':a', 'ab', 'abc', '한글', '한', 'e한', "\x80\xfd", "\xff\xfe", "a\x80", 'xq', '12', 12, 123, 1.5, '  ', "\e\e", "a\n"]
  function! Digraphs()
    let rows = {}
    for text in g:texts
      let rows['get ' .. string(text)] = Try('digraph_get', [text])
    endfor
    for chars in g:texts
      for digraph in ['', 'z', '한', 'zz', "\x80", "\n", 5, 55, [], {}, v:null]
        let rows['set ' .. string([chars, digraph])] = [Try('digraph_set', [chars, digraph]), Try('digraph_get', [chars])]
      endfor
    endfor
    for list in [[], [[]], [['aa']], [['q1', 'x'], ['q2', 'y']], [['q3', 'x'], ['q', 'y'], ['q4', 'z']], [['q5', 'x', 'y']], [5], 5, 'q6', {}, v:null, [['q7', []]]]
      let rows['setlist ' .. string(list)] = [Try('digraph_setlist', [list]), Try('digraph_getlist', [])]
    endfor
    for all in [0, 1, 2, v:true, v:false, '1', [], {}, v:null]
      let rows['getlist ' .. string(all)] = Try('digraph_getlist', [all])
    endfor
    return rows
  endfunction
  function! Getchars(keys)
    let rows = []
    for name in ['getchar', 'getcharstr']
      for args in [[], [-1], [0], [1], ['0'], [v:true], [-1, {'number': v:true}], [-1, {'number': v:false}], [-1, {'cursor': 'keep'}],
            \ [0, {'cursor': 'hide'}], [-1, {'cursor': 'msg', 'simplify': v:false}], [0, {'simplify': 0}], [0, {'cursor': 'x'}],
            \ [0, {'cursor': ''}], [0, {'cursor': 5}], [0, []], [[]], [{}]]
        " The q ends a wait for a key.
        call feedkeys(a:keys .. 'q', 'L')
        let row = [Try(name, args), getcharmod()]
        while getchar(0) isnot 0
        endwhile
        call add(rows, row)
      endfor
    endfor
    return rows
  endfunction
  let g:result = Digraphs()
]==])
for key, value in pairs(vim.g.result) do result[key] = value end
for _, keys in ipairs({ 'x', 'xy', '한', '\128', '\255', '\27', '<Up>', '<C-a>', '<C-@>', '<M-x>', '<S-F3>', '<C-S-Left>', '<C-i>', '<Tab>', '<BS>', '<Nul>', '<D-a>', '<lt>', '<LeftMouse>', '' }) do
  result['getchar ' .. keys] = fn.Getchars(vim.keycode(keys))
end
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    return 1 if compare(str(binary), oracle_path(), MATRIX) else 0


if __name__ == "__main__":
    sys.exit(main())

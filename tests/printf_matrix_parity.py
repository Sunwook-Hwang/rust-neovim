#!/usr/bin/env python3
"""printf(): every flag, width, precision, modifier and conversion against every type of value.

The results must equal nvim 0.12.6, and so must the errors: too few and too many arguments, `%N$`
positions that are mixed, unused, reused or out of bounds, and widths that are too large.
"""
from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
PROBE = r"""
let s:out = []
function! s:add(fmt, args) abort
  let v:errmsg = ''
  let l:got = v:null
  redir => l:said
  silent! let l:got = call('printf', [a:fmt] + a:args)
  redir END
  let l:plain = string(l:got) .. '|' .. v:errmsg .. (count(l:said, "\n") > 1 ? '|' .. count(l:said, "\n") .. ' messages' : '')
  try
    let l:got = call('printf', [a:fmt] + a:args)
    let l:caught = l:got is# '' ? 'empty' : ''
  catch
    let l:caught = v:exception
  endtry
  call add(s:out, a:fmt .. "\t" .. string(a:args) .. "\t" .. l:plain .. '|' .. l:caught)
endfunction

let s:ints = [0, 1, -1, 42, -70000, 0x7fffffffffffffff, -0x7fffffffffffffff - 1, '17x', v:true]
let s:floats = [0.0, -0.0, 1.0, -2.5, 0.1, 100.0, 1234.5678, 1.0e7, 9999999.9, 0.001, 0.00099, -1.5e-9, 2.0e100, 1.0e307, 1.7e308,
      \ 1.0/0.0, -1.0/0.0, 0.0/0.0, 3, v:false, 'x']
let s:texts = ['', 'a', 'hello world', "\u3042\u3044\u3046x", "e\u0301x\u0301y", "\x01b", "\xffz", "\U1f468\u200d\U1f469z", "\u2764\ufe0fz", 12, 1.5, [1, 'a'], {'k': 1},
      \ v:null, v:true, 0z0011, function('len'), v:_null_string, v:_null_list]
function! s:cross(specs, values, modifiers) abort
  for l:flag in ['', '-', '0', '+', ' ', '#', "'", '-0', '+0', ' 0', '#0', '+ ', '#-', '0+#']
    for [l:width, l:warg] in [['', []], ['1', []], ['9', []], ['*', [9]], ['*', [-9]]]
      for [l:prec, l:parg] in [['', []], ['.', []], ['.0', []], ['.3', []], ['.12', []], ['.*', [5]], ['.*', [-5]]]
        for l:mod in a:modifiers
          for l:spec in a:specs
            for l:at in range(len(a:values))
              call s:add('<%' .. l:flag .. l:width .. l:prec .. l:mod .. l:spec .. '>', l:warg + l:parg + [a:values[l:at]])
            endfor
          endfor
        endfor
      endfor
    endfor
  endfor
endfunction
call s:cross(['d', 'x', 'X', 'o', 'b', 'B', 'u'], s:ints, [''])
call s:cross(['f', 'e', 'E', 'g', 'G', 'F'], s:floats, [''])
call s:cross(['s', 'S'], s:texts, [''])
call s:cross(['c', 'i', 'D', 'U', 'O', '%', 'y'], [65, 0, 0x3042, -1], [''])
for s:mod in ['h', 'l', 'll', 'z', 'hh', 'L', 'q']
  for s:spec in ['d', 'i', 'u', 'o', 'x', 'X', 'b', 's', 'c', 'f', 'D']
    for s:value in s:ints
      call s:add('<%' .. s:mod .. s:spec .. '>', [s:value])
    endfor
  endfor
endfor
let s:all = s:ints + s:floats + s:texts
for s:at in range(len(s:all))
  for s:spec in ['d', 'x', 'c', 's', 'S', 'f', 'g']
    call s:add('%' .. s:spec, [s:all[s:at]])
    call s:add('%*' .. s:spec, [s:all[s:at], 1])
  endfor
endfor
for [s:fmt, s:args] in [['%s', []], ['%d %d', [1]], ['%f', []], ['%c', []], ['%*d', [3]], ['%.*f', [3]], ['x', [1]], ['%s', [1, 2]],
      \ ['%1$s', ['a']], ['%2$s %1$s', ['a', 'b']], ['%2$s', ['a', 'b']], ['%1$s %s', ['a', 'b']], ['%s %1$s', ['a', 'b']], ['%1$s %1$s', ['a']],
      \ ['%1$s %1$d', [1]], ['%1$d %1$i', [1]], ['%1$ld %1$d', [1]], ['%1$*2$d|', [5, 9]], ['%1$*2$.*3$f|', [5.5, 9, 2]], ['%1$.*2$s|', ['abcdef', 3]],
      \ ['%1$*1$d', [5]], ['%1$*1$s', [5]], ['%1$*2$d %2$s', [5, 6]], ['%0$s', ['a']], ['%3$s', ['a']], ['%1$s', ['a', 'b']], ['%1$', ['a']],
      \ ['%1$y', ['a']], ['%*1$d', [5]], ['%1$*d', [5, 6]], ['%1$5$d', [5]], ['%1$*2d', [5, 6]], ['%.*1$.*1$d', [5]], ['%1$.5$d', [5]],
      \ ['%9999999d', [1]], ['%.9999999d', [1]], ['%*d', [9999999, 1]], ['%.*d', [9999999, 1]], ['%*d', [-9999999, 1]], ['%1048577d', [1]],
      \ ['%9999999$d', [1]], ['%1$*9999999$d', [1]], ['%99999999999999999999d', [1]], ['%', []], ['%%', []], ['%5%', []], ['%-', []], ['100%', []],
      \ ['%5', []], ['%.', []], ['%l', []], ['%ll', []], ["%'d", [1000]], ['%s %s %s', [1, [2], {}]], ["a\nb%s", ["c\nd"]], ['%c%s', [0, 'x']],
      \ ['%1$s %2$s %3$s %4$s %5$s %6$s %7$s %8$s %9$s %10$s', range(10)], ['%1$s %3$s', [1, 2, 3]], ["%\u3042", []], ["%5\u3042|", []],
      \ ['abc%1Sdefgh%s', ["\xff\xff", 'ij']], ['abc%-1Sdefgh%s', ["\xff\xff", 'ij']], ['abcdefg%-1Sdefgh%s', ["\xff\xff", 'ij']],
      \ ['abcdefg%1Sh%-1Sdefghijklm', ["\u9b", "\xff"]]]
  call s:add(s:fmt, s:args)
endfor
call s:add(repeat('%d,', 20), range(20))
for s:set in ['set ambiwidth=double', 'set noemoji', 'call setcellwidths([[0x3b1, 0x3b1, 2], [0x2764, 0x2764, 2]])', 'set arabicshape', 'set isprint=']
  execute s:set
  for s:text in ["\u3b1\u3b2z", "\u2764\ufe0fz", "\u2764z", "\u0644\u0627z", "\ue9z", "\x9bz"]
    for s:fmt in ['<%S>', '<%6S>', '<%-6S>', '<%.1S>', '<%.2S>', '<%6.3S>', '<%6s>']
      call s:add(s:fmt, [s:text])
    endfor
  endfor
endfor
call writefile(s:out, $OUT, 'b')
"""


def run(binary: str) -> list[bytes]:
    with tempfile.TemporaryDirectory(prefix="printf_matrix_") as tmp:
        home = Path(tmp).resolve()
        (home / "probe.vim").write_text(PROBE)
        out = home / "out.txt"
        proc = subprocess.run(
            [str(Path(binary).absolute()), "--clean", "--headless", "-n", "-S", str(home / "probe.vim"), "+qa!"],
            cwd=home, env=editor_env(binary, home, OUT=str(out)), capture_output=True, text=True,
            errors="replace", timeout=240,
        )
        if not out.exists() or "Error in" in proc.stderr:
            raise SystemExit(f"FAIL: {binary}: the probe did not run to its end\n{proc.stderr[-2000:]}")
        return out.read_bytes().split(b"\n")


# With glibc nvim returns what was in new memory when a format with `%N$` is refused, on macOS always nothing.
REFUSED = re.compile(rb"\t'[^\t]*'\|(E15\d\d)")


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    want, got = run(str(oracle_path())), run(binary)
    if sys.platform == "linux":
        want = [REFUSED.sub(rb"\t''|\1", line) for line in want]
    differ = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in differ[:15]:
        print(f"  nvim {a[:300]!r}\n  rvim {b[:300]!r}", file=sys.stderr)
    if differ or len(want) != len(got) or len(want) < 120000:
        print(f"FAIL: printf_matrix_parity ({len(differ)} of {len(want)} cases differ, rvim has {len(got)})", file=sys.stderr)
        return 1
    print(f"PASS: printf_matrix_parity ({len(want)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

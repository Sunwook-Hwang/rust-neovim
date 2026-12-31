#!/usr/bin/env python3
"""Calls that copy or search text, and calls in another window, cost no more than in nvim 0.12.6.

nvim looks for a byte or a string with functions that take many bytes at once. rvim went over the
text byte by byte, so a buffer line of 1 MB took eight times nvim's work to read (#586), and it was
1.6 to 4.7 times for writing lines (#587) and for the string functions (#588). nvim_win_call(),
win_execute() and opening a float did 1.5 to 2.4 times its work for each call (#589).

Setting a highlight group and reading an option are a few hundred instructions in the editor, called thousands of times by a
colorscheme or a statusline: their rows have a CEILING close to what they cost, so that no step is added to each call.

Rows in OPEN are not down to nvim's work yet.

First the answers for short texts with every kind of byte must be nvim's, then the work is compared.
usage: text_call_cost_parity.py [binary]; the work part needs an optimized binary.
"""

from __future__ import annotations

import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env, oracle_path
from _nvim_oracle import wrong_rows

ROOT = Path(__file__).resolve().parents[1]
LIMIT = 1.15
# Still above nvim: a ceiling over the measured ratio, so that they do not get worse. Lower it with a fix.
OPEN = {
    "nvim_buf_set_text, 1 MB line": 1.4,
    "nvim_buf_set_lines, code": 1.35,
    "toupper, umlauts": 1.4,
    "nvim_win_call": 1.6,
    "nvim_win_call, this window": 1.6,
    "float opened and closed": 1.7,
    "setreg() of a list, 1 MB line": 1.25,
    "repeat(), 1 MB text": 1.25,
    "a Vimscript function gets a 1 MB text": 1.4,  # its copy is searched for a NUL, 14 instructions for 64 bytes
}
# To stay where they are (nvim_set_hl alone is still above nvim). Each is 0.4 to 0.7 % above the highest middle count of
# 9 to 25 runs of four builds, and below what the rows cost with 60 instructions more per call.
CEILING = {
    "nvim_set_hl": 1.335,
    "nvim_set_hl, link": 0.872,
    "nvim_get_option_value, buffer text": 0.855,
    "nvim_get_option_value, global text": 0.832,
    "nvim_get_option_value, number": 0.835,
    "vim.o": 0.862,
}
ANSWERS = r"""
local a, f, out = vim.api, vim.fn, {}
local function say(name, call, ...)
  out[#out + 1] = name .. ' ' .. vim.inspect({ ... }, { newline = '', indent = '' }) .. ' = '
    .. vim.inspect({ pcall(call, ...) }, { newline = '', indent = '' })
end
local filler = ('Az'):rep(40)
local texts = {
  '', 'a', 'abcABC', 'aaaaaaaaab', ('ab'):rep(50) .. 'c', 'é', 'É\204\129x', 'ÿĀ€Šž¤', '日本語 text', 'i\204\135İı', 'a\237', '\240\159\146',
  '\195', '\195\169\149', '\149\149', '\255\254', '\237\160\128', 'line\nnext', 'line\n', '\n', '\n\n', 'cr\r', filler, filler .. '\n' .. filler,
  filler .. 'é' .. filler .. '\240\159', filler .. '\t\1\127' .. filler,
}
local parts = { '', 'a', 'b', 'ab', 'aab', 'z', 'zA', 'AzAzA', 'é', '\169', '\204', '\n', 'c', filler }
vim.cmd('language C')
for _, casemap in ipairs { 'internal,keepascii', 'internal', '', 'keepascii' } do
  vim.o.casemap = casemap
  for _, text in ipairs(texts) do
    say('tolower', f.tolower, text)
    say('toupper', f.toupper, text)
  end
end
for _, text in ipairs(texts) do
  for _, part in ipairs(parts) do
    for _, at in ipairs { false, -1, 0, 1, 3, 79, 80, 81, 1000 } do
      say('stridx', f.stridx, text, part, at or nil)
      say('strridx', f.strridx, text, part, at or nil)
    end
    say('count', f.count, text, part)
    say('count', f.count, text, part, 1)
  end
  for _, names in ipairs { { 'utf-8', 'latin1' }, { 'latin1', 'utf-8' }, { 'utf-8', 'latin9' }, { 'latin9', 'utf-8' }, { 'utf-8', 'utf-16' }, { 'cp1250', 'utf-8' } } do
    say('iconv', f.iconv, text, unpack(names))
  end
  for _, kind in ipairs { '', 'v', 'V', 'b', 'b3', 'av', 'aV', 'ab' } do
    f.setreg('a', 'one\ntwo', 'v')
    say('setreg', f.setreg, 'a', text, kind)
    say('getreg', f.getreg, 'a')
    say('getreg', f.getreg, 'a', 1, 1)
    say('getregtype', f.getregtype, 'a')
  end
  for _, new in ipairs { { text }, { text, 'x' }, { 'x\0', text, '\0' .. text .. '\0' .. text } } do
    a.nvim_buf_set_lines(0, 0, -1, true, { 'first', 'second', 'third' })
    say('set_lines', a.nvim_buf_set_lines, 0, 1, 2, true, new)
    say('get_lines', a.nvim_buf_get_lines, 0, 0, -1, true)
    say('getline', f.getline, 1, '$')
    say('set_text', a.nvim_buf_set_text, 0, 0, 2, 1, 0, new)
    say('get_text', a.nvim_buf_get_text, 0, 0, 1, -1, -1, {})
    say('getline', f.getline, 1, '$')
  end
end
return out
"""
LONG = "S = ('abcdefghi '):rep(100000)"
CODE = "L = {} for i = 1, 2000 do L[i] = ('local x%d = foo(bar, \"baz\") -- comment %d'):format(i, i) end"
SHORT = "S = 'a short text'"
A, F = "vim.api.", "vim.fn."
# name: (setup, call, how often)
CALLS = {
    "nvim_buf_get_lines, 1 MB line": (LONG + f" {A}nvim_buf_set_lines(0, 0, -1, true, {{ S }})", f"{A}nvim_buf_get_lines(0, 0, -1, true)", 30),
    "nvim_buf_get_text, 1 MB line": (LONG + f" {A}nvim_buf_set_lines(0, 0, -1, true, {{ S }})", f"{A}nvim_buf_get_text(0, 0, 0, 0, -1, {{}})", 30),
    "nvim_buf_get_lines, code": (CODE + f" {A}nvim_buf_set_lines(0, 0, -1, true, L)", f"{A}nvim_buf_get_lines(0, 0, -1, true)", 60),
    "nvim_buf_get_text, code": (CODE + f" {A}nvim_buf_set_lines(0, 0, -1, true, L)", f"{A}nvim_buf_get_text(0, 0, 0, -1, -1, {{}})", 60),
    "getline(), code": (CODE + f" {A}nvim_buf_set_lines(0, 0, -1, true, L)", f"{F}getline(1, '$')", 60),
    "nvim_buf_set_lines, 1 MB line": (LONG, f"{A}nvim_buf_set_lines(0, 0, -1, true, {{ S }})", 30),
    "nvim_buf_set_text, 1 MB line": (LONG, f"{A}nvim_buf_set_text(0, 0, 0, 0, -1, {{ S }})", 30),
    "nvim_buf_set_lines, code": (CODE, f"{A}nvim_buf_set_lines(0, 0, -1, true, L)", 20),
    "nvim_buf_set_lines, 1000 bytes": ("L = {} for i = 1, 2000 do L[i] = ('abcdefghi '):rep(100) .. i end", f"{A}nvim_buf_set_lines(0, 0, -1, true, L)", 10),
    "stridx": (LONG, f"{F}stridx(S, 'zz')", 20),
    "stridx, one byte": (LONG, f"{F}stridx(S, 'z')", 20),
    "strridx": (LONG, f"{F}strridx(S, 'zz')", 20),
    "strridx, frequent byte": (LONG, f"{F}strridx(S, 'az')", 20),
    "strridx, one byte": (LONG, f"{F}strridx(S, 'z')", 20),
    "count": (LONG, f"{F}count(S, 'gh')", 20),
    "count, one byte": (LONG, f"{F}count(S, 'g')", 20),
    "tolower": (LONG, f"{F}tolower(S)", 20),
    "toupper": (LONG, f"{F}toupper(S)", 20),
    "toupper, umlauts": ("S = ('abcdéf '):rep(20000)", f"{F}toupper(S)", 20),
    "iconv to latin1": (LONG, f"{F}iconv(S, 'utf-8', 'latin1')", 20),
    "iconv from latin1": (LONG, f"{F}iconv(S, 'latin1', 'utf-8')", 20),
    "setreg": (LONG, f"{F}setreg('a', S)", 20),
    "setreg, lines": ("S = ('abcdefghi\\n'):rep(100000)", f"{F}setreg('a', S)", 10),
    "getreg": (LONG + f" {F}setreg('a', S)", f"{F}getreg('a')", 40),
    "stridx, short": (SHORT, f"{F}stridx(S, 'text')", 20000),
    "strridx, short": (SHORT, f"{F}strridx(S, 'text')", 20000),
    "count, short": (SHORT, f"{F}count(S, 't')", 20000),
    "toupper, short": (SHORT, f"{F}toupper(S)", 20000),
    "setreg, short": (SHORT, f"{F}setreg('a', S)", 20000),
    "nvim_win_call": (f"W = {A}nvim_get_current_win() vim.cmd('split') E = function() end", f"{A}nvim_win_call(W, E)", 20000),
    "nvim_win_call, this window": (f"W = {A}nvim_get_current_win() E = function() end", f"{A}nvim_win_call(W, E)", 20000),
    "nvim_buf_call": (f"B = {A}nvim_get_current_buf() E = function() end", f"{A}nvim_buf_call(B, E)", 20000),
    "win_execute": (f"W = {A}nvim_get_current_win() vim.cmd('split')", f"{F}win_execute(W, '')", 20000),
    "nvim_set_hl": ("N = 0", f"N = N + 1 {A}nvim_set_hl(0, 'CostX', {{ fg = N % 9999, bold = N % 2 == 0 }})", 20000),
    "nvim_set_hl, link": ("N = 0", f"N = N + 1 {A}nvim_set_hl(0, 'CostX', {{ link = N % 2 == 0 and 'Error' or 'Comment' }})", 20000),
    # The values are empty: no allocation, whose cost depends on what was freed before.
    "nvim_get_option_value, buffer text": ("O = { buf = 0 }", f"{A}nvim_get_option_value('keymap', O)", 30000),
    "nvim_get_option_value, global text": ("O = {}", f"{A}nvim_get_option_value('makeef', O)", 30000),
    "nvim_get_option_value, number": ("O = { buf = 0 }", f"{A}nvim_get_option_value('shiftwidth', O)", 30000),
    "nvim_get_hl, all groups": ("", f"{A}nvim_get_hl(0, {{}})", 40),
    "nvim_get_autocmds, 400": (
        f"for i = 1, 400 do {A}nvim_create_autocmd('User', {{ pattern = 'P' .. i, command = 'echo 1' }}) end",
        f"{A}nvim_get_autocmds({{}})",
        25,
    ),
    "vim.o": ("", "local _ = vim.o.shiftwidth, vim.o.filetype", 20000),
    "float opened and closed": (
        "",
        f"local w = {A}nvim_open_win(0, false, {{ relative = 'editor', row = 1, col = 1, width = 9, height = 3 }}) {A}nvim_win_close(w, true)",
        1000,
    ),
    "getline(), 1 MB line": (LONG + f" {A}nvim_buf_set_lines(0, 0, -1, true, {{ S }})", f"{F}getline(1)", 30),
    "getreg(), 100000 lines": (f"L = {{}} for i = 1, 100000 do L[i] = 'some text' end {F}setreg('a', L)", f"{F}getreg('a')", 10),
    "setreg() of a list, 1 MB line": (LONG, f"{F}setreg('a', {{ S }})", 30),
    "join(), 1 MB texts": (LONG, f"{F}join({{ S, S }}, ',')", 30),
    "repeat(), 1 MB text": (LONG, "vim.fn['repeat'](S, 2)", 30),
    "a Vimscript function gets a 1 MB text": (LONG + " vim.cmd('func! Take(s)\\nreturn 1\\nendfunc')", f"{F}Take(S)", 30),
}


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    failed = False
    with tempfile.TemporaryDirectory(prefix="text-call-") as home:

        def run(which: Path, setup: str, step: str) -> tuple[int, object]:
            return _work_meter.lua_work(which, editor_env(which, home), setup, step)

        oracle = oracle_path()
        want, got = run(oracle, "", ANSWERS)[1], run(binary, "", ANSWERS)[1]
        why = "nvim copies from behind the end of a line that is cut inside a character"
        # In LuaJIT's own memory, so that nvim gives the same byte in every run: 1 on Linux, 0 on macOS.
        behind = {row for row, (right, seen) in enumerate(zip(want, got)) if right != seen and right.replace(r"\n\1", r"\n\n") == seen}
        wrong = wrong_rows("text_call_cost_parity", want, got, why, chance=behind)
        different = [(want[row], got[row]) for row in wrong]
        for pair in different[:8]:
            print("nvim: {}\nrvim: {}".format(*pair))
        failed |= bool(different)
        if not _work_meter.available():
            print("SKIP the work part: no per-process instruction count here")
            return failed
        for name, (setup, call, count) in CALLS.items():
            # Once before the count starts, so that what is only done once is not in it.
            step = f"for i = 1, {count} do {call} end return true"
            if name in CEILING:
                theirs, ours = (_work_meter.usual_work(lambda b=b: run(b, f"{setup} do {call} end", step)[0], 9) for b in (oracle, binary))
            else:
                theirs, ours = (min(run(b, f"{setup} do {call} end", step)[0] for _ in range(2)) for b in (oracle, binary))
            bad = ours > theirs * (OPEN | CEILING).get(name, LIMIT)
            failed |= bad
            print(f"{'FAIL' if bad else 'ok'} {name}: {ours / count / 1e3:.1f}k instructions, nvim {theirs / count / 1e3:.1f}k = {ours / theirs:.2f}x")
    print(f"text_call_cost_parity: {len(want)} answers compared, {len(different)} differ")
    return failed


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Text with ASCII characters in an overlong form (C0 A8, E0 80 A8 and F0 80 80 A8 are a "(" too).

Where nvim decodes a character such a form is that character, and where it looks at bytes it is not.
Motions, text objects, indenting, comments, formatting, completion, `:s`, patterns, spelling and
folds do the same: a quick way that looks for the byte of a character must not pass over it.

'cindent' counts the bytes of a line but searches the match by characters. With a bracket in such a
form nvim can go from a "}" to the same "{" for ever, so these run in rvim alone and have to end.

A run takes the bracket motions of every case and a sample of the others; `--part 0/1` takes all. A NUL
in such a form is not here: nvim then reads behind the end of a line in some motions.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local fn, api, cmd = vim.fn, vim.api, vim.cmd
local part, parts = tonumber(vim.env.PART), tonumber(vim.env.PARTS)
local out = assert(io.open('result', 'w')) out:setvbuf('line')
local texts = {
  { 'c', { '#if A', 'int f(int a, char *b) {', "\tif (a == 'x') { /* one */ g(\"s(t)r\"); }", '\telse', '\t\treturn a[1]; // two', '  case 1: x = {2};', '}', '#endif' } },
  { 'prose', { 'The word. Next one! "Quote (in) it" is <a b="c">t</a> `x`.', '', '  second-para foo.bar 12 0x1f -7 http://x.y/z?q foo', 'foo bar, baz; [k] {m}', '.SH', ' * item one', ' * two' } },
  { 'lisp', { '(defun f (a b)', '  (let ((x "s)")) ; c (', "    (g 'a #\\( x)))", '(h)', 'foo\tfoo|foo=1' } },
}
local setups = { '', 'setl cindent', 'setl lisp ai', 'setl fo+=ronaw tw=20 comments=sO:*\\ -,mO:*\\ \\ ,exO:*/,s1:/*,mb:*,ex:*/,://', 'set cpo+=%M re=1', 'set showmatch mat=0 smartindent', 'setl mps+=<:>,=:;' }
local brackets = { '%', '[(', '[{', '])', ']}', 'yi(', 'ya{', 'yi[', 'ya<', 'd%' }
local others = { '[*', ']*', ']#', '[[', '][', ']m', 'w', 'W', 'b', 'B', 'e', 'E', 'gE', '^', '_', '(', ')', '{', '}', 'f(', 'T.', 'fa;', 'gd', '*N', 'g#', '[i',
  'yaw', 'yiW', 'yas', 'yip', 'yit', 'yat', 'yi"', "ya'", 'yi`', 'vi(a(y', 'vi"i"y', 'vBasy', '==', 'gg=G', '>>', 'gqq', 'gggqG', 'J', '3J', '~', 'gUU', 'g??', '<C-a>', '3<C-x>', 'VGg<C-a>', 'x', 'dw', 'db', 'cwZ', 'daw', 'dis', 'da"', 'dit', '3rx',
  'ox', 'Ox', 'i<CR>', 'A<CR>x', 'A<C-w>', 'A<C-u>', 'A<BS><BS>', 'A<C-t>', 'A}', 'A)', 'A{', 'A;', 'A:', 'Ae', 'A word word word', 'I/', 'A/<CR>', 'a<C-n>', 'Afo<C-p>', 'Afoo<C-x><C-l>', 'a<C-x><C-p><C-x><C-p>', 'a<C-e>', 'i<C-Left>', 'ga', 'g<C-g>' }
local exs = { 's/\\w\\+/X/g', 's/ /_/g', 's/[(]/&&/g', 's/\\s\\+$//', 's/\\v<\\w/\\u&/g', '%s/foo/bar/gI', 's:a:b:g', '%g/(/s//X/', 'center 30', 'sort n', 'sort /[a-z]*/', '%retab!', '2,3join', '/(/', '/\\<f/', '/\\k\\+(/', 'ij /foo/', '%list' }
local evals = { 'searchpairpos("{","","}","bnW")', 'search("(","bnW")', 'cindent(".")', 'lispindent(".")', 'indent(".")', 'spellbadword(getline("."))', 'expand("<cword>")', 'expand("<cfile>")', 'expand("<cexpr>")', 'split(getline("."))', 'trim(getline("."),"#}")', 'tr(getline("."),"a (","b_[")', 'charclass(getline("."))', 'match(getline("."),"(")', 'matchfuzzypos(getline(1,"$"),"(a")', 'strdisplaywidth(getline("."))' }
local todo = {}
for i, key in ipairs(vim.list_extend(vim.deepcopy(brackets), others)) do
  local typed = 'norm! ' .. api.nvim_replace_termcodes(key, true, true, true)
  todo[i] = { 'n ' .. key, function() cmd(typed) end, i <= #brackets }
end
for _, line in ipairs(exs) do todo[#todo + 1] = { ':' .. line, function() return fn.execute(line) end } end
for _, text in ipairs(evals) do todo[#todo + 1] = { '=' .. text, function() return fn.eval(text) end } end
for _, method in ipairs { 'marker', 'indent' } do todo[#todo + 1] = { 'fold ' .. method, function()
  vim.wo.foldmarker = '(,)' vim.wo.foldmethod = method
  return vim.tbl_map(function(line) return fn.foldlevel(line) end, fn.range(1, fn.line('$')))
end } end
local function show(value)
  return (vim.inspect(value, { newline = ' ', indent = '' }):gsub('[\128-\255]', function(c) return ('<%02x>'):format(c:byte()) end))
end
local n = 0
for _, text in ipairs(texts) do local whole = table.concat(text[2], '\n') for b = 9, 126 do
  local char = vim.pesc(string.char(b))
  local count = select(2, whole:gsub(char, ''))
  local high, low, bracket = 0x80 + math.floor(b / 64), string.char(0x80 + b % 64), ('(){}[]<>"\''):find(string.char(b), 1, true)
  for bytes, form in pairs(b ~= 10 and count > 0 and { [2] = string.char(high + 0x40) .. low, [3] = '\xe0' .. string.char(high) .. low, [4] = '\xf0\x80' .. string.char(high) .. low } or {}) do
  for _, which in ipairs { 0, 1, count } do
    local i = 0
    local lines = vim.split(whole:gsub(char, function() i = i + 1 return (which == 0 or i == which) and form or nil end), '\n')
    for s, setup in ipairs(setups) do for _, at in ipairs { { 1, 1 }, { 2, 8 }, { 3, 6 }, { 4, 9 }, { 5, 5 } } do for _, t in ipairs(todo) do
      n = n + 1
      local endless = (setup .. t[1]):find('cindent') and ('(){}'):find(string.char(b), 1, true) and not t[3] or false
      if (endless ~= false) == (vim.env.ENDLESS == '1') and (n % parts == part or t[3] and bracket and n % 29 == part % 29) then
        cmd('silent! %bwipe! | set all& noswapfile shm+=I lines=16 columns=40 cpt=. path=. re=0')
        vim.v.errmsg = '' fn.setreg('"', '') fn.setreg('/', 'foo') fn.setreg('-', '')
        api.nvim_buf_set_lines(0, 0, -1, false, lines) cmd(setup) fn.cursor(at)
        local got = { pcall(t[2]) }
        if not got[1] then got[2] = tostring(got[2]):match('E%d+: .*') or got[2] end
        out:write(('%s %q %d %d | %s | %s | %d,%d => '):format(text[1], string.char(b), bytes, which, setup, t[1], at[1], at[2]), show({ got, fn.getpos('.'), fn.mode(), api.nvim_buf_get_lines(0, 0, -1, false), fn.getreg('"'), vim.v.errmsg }), '\n')
      end
    end end end
  end end
end end
out:write('END\n') out:close() cmd('qa!')
"""


def run(binary: str, part: str, endless: bool = False) -> list[str]:
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder).resolve()
        (home / "s.lua").write_text(SCRIPT)
        number, _, count = part.partition("/")
        end = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.lua"],
            env={**editor_env(binary, home), "PART": number, "PARTS": count, "ENDLESS": str(int(endless))}, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=1800,
        )
        rows = (home / "result").read_text().splitlines()
    if not rows or rows[-1] != "END":
        raise SystemExit(f"FAIL: {binary} ends with {end.returncode} behind {rows[-1:]}")
    return rows[:-1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--part", default="1/997")
    options = parser.parse_args()
    with ThreadPoolExecutor(2) as pool:
        ours, theirs = pool.map(run, (str(Path(options.binary).absolute()), str(oracle_path())), (options.part,) * 2)
    failed = [pair for pair in zip(theirs, ours) if pair[0] != pair[1]]
    for want, got in failed[:8]:
        name, _, want = want.partition(" => ")
        got = got.partition(" => ")[2]
        at = max(next((i for i, (a, b) in enumerate(zip(want, got)) if a != b), 0) - 60, 0)
        print(f"FAIL {name}\n  nvim {want[at : at + 160]}\n  rvim {got[at : at + 160]}")
    ended = run(str(Path(options.binary).absolute()), options.part.replace("/997", "/97"), endless=True)
    print(f"{len(theirs)} cases, {len(failed)} differ; {len(ended)} that end")
    return 1 if failed or len(ours) != len(theirs) else 0


if __name__ == "__main__":
    sys.exit(main())

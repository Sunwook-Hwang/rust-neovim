#!/usr/bin/env python3
"""#642: patterns over text that is not valid UTF-8, overlong NUL bytes above all.

The engines of nvim stop at a character whose value is NUL: for them the bytes C0 80 (Java "modified
UTF-8") end the line, so "$", "\\n" and "\\%$" match in front of them. The shortcuts of rvim for simple
patterns took the end of the bytes. Lines x patterns x both engines through matchstrpos(), substitute(),
search(), :s and :global.
Usage: regex_invalid_utf8_parity.py RVIM [NVIM_ORACLE]
"""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

LINES = [
    b'ab\xc0\x80cd', b'\xc0\x80\tend', b'ab\xc0\x80', b'\xc0\x80', b'ab cd\xc0\x80 ab\xc0\x80', b'  \xc0\x80  ',
    b'ab\xe0\x80\x80cd', b'ab\xf0\x80\x80\x80cd', b'ab\xf8\x80\x80\x80\x80cd', b'ab\xc1\xa1cd', b'ab\xc0\x8acd',
    b'ab\xc0\xe1cd', b'ab\xc3', b'ab\xc3cd', b'ab\xe9cd', b'ab\xe2\x82', b'ab\xff\xfecd', b'\x80ab', b'ab\x80\x80cd',
    b'ab\xed\xa0\x80cd', b'ab\xf4\x90\x80\x80cd', b'ab\xc3\xa9cd', b'ab\xc3\xa9\xc0\x80cd', b'a\xcc\x81b\xc0\x80a\xcc\x81',
    b'ab\xc0\x80\xcc\x81cd', b'ab\xe4\xb8\xadcd\xc0\x80', b'a.b\xc0\x80,c', b'ab\xc0', b'aab\xc0\x80aab', b'', b'abcd',
    b'a\xc1\xa2 \xc1\xa1b\xc1\xa3d', b'A\xc1\xa2c\xc1\x81B', b'\xe0\x83\xa9 a\xe0\x83\xa9b', b'ab\xe0\x81\xa3d\xc0\xa0\xc0\x89',
]  # fmt: skip
PATTERNS = r"""
$ \n \w*$ \%$ ab$ b$ d$ cd$ ab\n b\n \w\+$ \w\+\n .*$ .\+$ .$ . .* .\+ ^.*$ ^$ ^ ^\w*$ ^ab$ \s*$ \s\+$ ^\s*$ ^\s\+$
\v(ab|cd)$ \(ab\)$ \(ab\|cd\)\n \(b\|$\) \(x\|$\) x*$ a\{-}$ .\{-}$ .\{-}\n \zs$ b\zs$ a.\{-}\ze$ [^x]*$ [^x]\+ [^x]
[^a] [^a-z] [a-z]*$ [a-z]\+ [[:alpha:]]*$ [[:print:]]\+ [[:cntrl:]] \w \W \k\+ \K \i* \p\+ \P \S \S\+$ \S* \d*$ \D \a*$ \A \l*$
\u*$ \> \w\> \<\w \<ab\> \<cd\> ab cd c d \Vab\$ \Vcd \cAB$ \cCD \CAB$ ab\_. b\_.*d \_.* \_s \_s*$ \_[a-z]* \_$ b\_$c \_^
\(a\)b$ \(ab\).*\1 \(ab\)$\|cd ab\(cd\)\@! ab\@= \(ab\)\@<=. ab\(\n\)\@= \(^\|x\)ab \(ab\)\@>$ \%#=1$ \%^ \%^ab \%3c \%3c. \%>2c. \%<4c.$
\%3v. \%u0 \%d0 \%x00 [\x00] [\d0] \%o0 [\u0000] .\Z ab\Z$ \Zab a\+b\+$ \(a\+\)\(b\+\)$ [ab]\{2}$ .\{2}$ .\{3} \%[abcd]$ \%[abcd]
ab.cd ab..cd b.c b\W b\Wc \~$ é é$ .é [é] [^é]$ é\n ab\|$ $\|ab \(\w\+\)\s*$ ,$ ,\s*$ \s\+$\| \+\ze\t a\n\_.*b *$ e*$ end$ abcd bcd \cabcd \cbcd aéb \cAÉB \cÉ \[ab] a\{2}b \(abc\)d abc\|abd
"""
RUN = r"""
local a, fn, json = vim.api, vim.fn, vim.json
local function show(value) return (tostring(value):gsub('[%c\128-\255\\]', function(c) return ('\\%02x'):format(c:byte()) end)) end
local input = json.decode(table.concat(fn.readfile('input.json')))
local out = {}
local lines = {}
for _, line in ipairs(input.lines) do lines[#lines + 1] = (line:gsub('%x%x', function(x) return string.char(tonumber(x, 16)) end)) end
local function call(f, ...)
  local ok, value = pcall(f, ...)
  return ok and value or value:gsub('^.-:(E%d+)', '%1')
end
for _, pattern in ipairs(input.patterns) do
  for engine = 1, 2 do
    local re = ('\\%%#=%d'):format(engine) .. pattern
    for index, line in ipairs(lines) do
      local row = {}
      for _, start in ipairs({ 0, 1, 2, 3, 5 }) do
        local m = call(fn.matchstrpos, line, re, start)
        row[#row + 1] = type(m) == 'table' and ('%s@%d,%d'):format(show(m[1]), m[2], m[3]) or m
      end
      row[#row + 1] = 'sub ' .. show(call(fn.substitute, line, re, '<&>', 'g'))
      a.nvim_buf_set_lines(0, 0, -1, true, { 'x', line, 'ab' })
      for _, flags in ipairs({ 'W', 'cW', 'eW', 'bW', 'bcW' }) do
        fn.cursor(flags:find('b') and { 3, 2 } or { 1, 1 })
        row[#row + 1] = flags .. json.encode(call(fn.searchpos, re, flags))
      end
      fn.cursor(2, 1)
      call(vim.cmd, 'silent! 2s/' .. fn.escape(re, '/') .. '/<&>/ge')
      row[#row + 1] = ':s ' .. show(table.concat(a.nvim_buf_get_lines(0, 0, -1, true), '|'))
      a.nvim_buf_set_lines(0, 0, -1, true, { 'x', line, 'ab' })
      call(vim.cmd, 'silent! g/' .. fn.escape(re, '/') .. '/s/^/!/')
      row[#row + 1] = ':g ' .. show(table.concat(a.nvim_buf_get_lines(0, 0, -1, true), '|'))
      out[#out + 1] = { re, index, table.concat(row, ' ; ') }
    end
  end
end
-- So many lines that search() looks at them in blocks, several at once.
local many = {}
for i = 1, 20000 do many[i] = 'xx some text of a line that is long enough for the blocks to have a megabyte ' .. i end
for index, line in ipairs(lines) do
  many[15000] = line
  a.nvim_buf_set_lines(0, 0, -1, true, many)
  local row = {}
  for _, pattern in ipairs({ 'abcd', 'bcd', 'ab$', '^ab', 'cd', '\\cABCD', 'a\\?b$', '\\cab$' }) do
    fn.cursor(1, 1)
    row[#row + 1] = json.encode(call(fn.searchpos, pattern, 'W'))
  end
  out[#out + 1] = { 'many lines', index, table.concat(row, ' ; ') }
end
fn.writefile({ json.encode(out) }, vim.env.RESULT)
vim.cmd('qa!')
"""


def main():
    subject = str(Path(sys.argv[1]).resolve())
    oracle = sys.argv[2] if len(sys.argv) > 2 else oracle_path()
    if oracle is None:
        sys.exit('no nvim to compare with')
    with tempfile.TemporaryDirectory(prefix='regex-invalid-') as directory:
        root = Path(directory)
        patterns = list(dict.fromkeys(PATTERNS.split()))
        (root / 'input.json').write_text(json.dumps({'lines': [line.hex() for line in LINES], 'patterns': patterns}))
        (root / 'run.lua').write_text(RUN)

        def run(editor, result):
            process = subprocess.run([editor, '--clean', '--headless', '-n', '-i', 'NONE', '-c', 'luafile run.lua'],
                                     cwd=root, env=editor_env(editor) | {'RESULT': result}, timeout=250,
                                     stdin=subprocess.DEVNULL, capture_output=True)  # fmt: skip
            assert (root / result).exists(), process.stderr[-2000:]
            return json.loads((root / result).read_text())

        ours, theirs = run(subject, 'ours'), run(oracle, 'theirs')
    different = [(a, b) for a, b in zip(ours, theirs) if a != b]
    for a, b in different[:int(sys.argv[3]) if len(sys.argv) > 3 else 40]:
        wrong = [f'{x}  (nvim {y})' for x, y in zip(a[2].split(' ; '), b[2].split(' ; ')) if x != y]
        print(f'DIFF {a[0]} on {LINES[a[1] - 1]!r}: ' + ' ; '.join(wrong))
    print(f'patterns over invalid UTF-8: {len(theirs)} cases, {len(different)} differ from nvim')
    assert len(theirs) == len(LINES) * (len(patterns) * 2 + 1)
    sys.exit(bool(different) or len(ours) != len(theirs))


if __name__ == '__main__':
    main()

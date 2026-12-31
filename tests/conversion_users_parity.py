#!/usr/bin/env python3
"""What converts text between encodings, compared with nvim 0.12.6: reading and writing files with
++enc, :scriptencoding, the encoding line of a tags file, 'makeencoding', :mkspell of files with
their own encoding, vim.iconv() with odd names, and strftime().

    conversion_users_parity.py <editor binary>
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

TEXT = "abc\ncafé €\n日本語 テスト\nend"
FILES = {
    "euc": TEXT.replace("é", "e").replace("€", "E").encode("euc-jp") + b"\n",
    "sjis": "日本語\n".encode("cp932") * 3000,
    "latin1": "café\n".encode("latin1"),
    "latin9": "caf\u00e9 \u20ac\n".encode("iso-8859-15"),
    "utf16": TEXT.encode("utf-16"),
    "bad": b"ok\n\xa4\xa2\xff\xa4\nend\n",
    "script.vim": b"scriptencoding latin1\nlet g:got = ['caf\xe9']\nscriptencoding nosuch\nlet g:got += ['x\xc3\xa9']\n"
    b"scriptencoding euc_jp\nlet g:got += ['\xa4\xa2']\nscriptencoding\nlet g:got += ['\xc3\xa9']\n",
    "bom.vim": b"\xef\xbb\xbflet g:bom = 'caf\xc3\xa9'\n",
    "tags": b"!_TAG_FILE_ENCODING\tlatin1\t//\ncaf\xe9\tlatin1\t/^caf\xe9$/\n",
    "errors": b"latin1:1: caf\xe9\nlatin1:2: plain\n",
    "words": b"/encoding=latin1\ncaf\xe9\n/encoding=utf-8\nplain\n/encoding=latin1\n",
    "odd": b"/encoding=nosuch\nword\n",
    "xx.aff": b"SET ISO8859-1\nTRY e\xe9\nSFX S Y 1\nSFX S 0 s \xe9\n",
    "xx.dic": b"2\ncaf\xe9/S\nword\n",
    "yy.aff": b"SET nosuch\n",
    "yy.dic": b"1\nword\n",
}
SCRIPT = r"""
let g:out = []
function! Try(what, command) abort
  let v:errmsg = ''
  try
    let text = execute(a:command)
  catch
    let text = v:exception
  endtry
  call add(g:out, a:what .. ': ' .. json_encode(text) .. ' ' .. json_encode(v:errmsg))
endfunction
for [name, encodings] in items({'euc': ['euc-jp', 'latin1'], 'sjis': ['cp932'], 'latin1': ['latin1', 'utf-8'],
      \ 'latin9': ['iso-8859-15'], 'utf16': ['utf-16', 'ucs-bom'], 'bad': ['euc-jp', 'nosuch']})
  for enc in encodings
    for bad in ['', ' ++bad=X', ' ++bad=keep', ' ++bad=drop']
      call Try(name .. enc .. bad, 'edit! ++enc=' .. enc .. bad .. ' ' .. name)
      call add(g:out, json_encode([&fenc, &readonly, line('$'), map(getline(1, 6), {_, l -> strtrans(l)}), getline('$')]))
    endfor
  endfor
endfor
enew!
for lines in [['plain', 'café', '日本語', '€'], ['plain'] + repeat(['日本語 テスト'], 2000)]
call setline(1, lines)
for enc in ['euc-jp', 'latin1', 'iso-8859-15', 'utf-16', 'utf-16le', 'ucs-4', 'cp932', 'iso-2022-jp', 'nosuch', '8bit-cp1252', 'default']
  for bang in ['', '!']
    call Try('write ' .. enc .. bang, 'write' .. bang .. ' ++enc=' .. enc .. ' out')
    call add(g:out, filereadable('out') ? getfsize('out') .. ' ' .. sha256(string(readblob('out'))) : 'none')
    call delete('out')
  endfor
endfor
endfor
bwipeout!
source script.vim
source bom.vim
call add(g:out, json_encode([g:got, g:bom]))
set tags=./tags,tags
call add(g:out, json_encode(map(taglist('caf'), {_, t -> [t.name, t.cmd]})))
for enc in ['', 'latin1', 'utf-8', 'nosuch']
  let &makeencoding = enc
  call Try('cfile ' .. enc, 'silent cfile errors')
  call add(g:out, json_encode(map(getqflist(), {_, q -> [q.lnum, strtrans(q.text)]})))
endfor
for command in ['words.spl words', 'odd.spl odd', '-ascii words.spl words', 'xx.spl xx', 'yy.spl yy']
  call Try('mkspell ' .. command, 'mkspell! ' .. command)
endfor
for name in ['words.spl', 'odd.spl', 'xx.spl', 'yy.spl']
  call add(g:out, name .. ' ' .. (filereadable(name) ? sha256(string(readblob(name)[8:])) : 'none'))
endfor
lua << END
for _, names in ipairs({ { 'latin1\0x', 'utf-8' }, { 'latin1', 'UTF_8' }, { '8bit-latin1', 'utf-8' }, { 'nosuch', 'utf-8' },
  { 'utf-8', 'utf-8' }, { '', 'utf-8' }, { 'default', 'latin1' }, { 'utf-16le', 'utf-8' } }) do
  for _, text in ipairs({ '', 'caf\233', 'a\0b\0' }) do
    local done, got = pcall(vim.iconv, text, names[1], names[2])
    local out = vim.g.out
    out[#out + 1] = tostring(done) .. ' ' .. (got == nil and 'nil' or vim.fn.strtrans(vim.fn.escape(vim.inspect(got), '\0')))
    vim.g.out = out
  end
end
END
call add(g:out, strftime('é %Y 日本', 86400 * 40) .. ' ' .. strptime('é %Y-%m-%d', 'é 2020-02-03'))
call writefile(g:out, 'result')
qall!
"""


def result(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        for name, data in FILES.items():
            (home / name).write_bytes(data)
        (home / "script").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "-n", "--headless", "-i", "NONE", "-S", "script"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120, check=False,
        )  # fmt: skip
        if done.returncode != 0 or not (home / "result").exists():
            print(f"FAIL exit status {done.returncode}: {done.stdout.decode('utf-8', 'replace')[-800:]}")
            raise SystemExit(1)
        text = (home / "result").read_text(encoding="utf-8", errors="backslashreplace")
        return text.replace(str(home), "HOME").splitlines()


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    want, got = result(Path(oracle_path())), result(Path(sys.argv[1]).resolve())
    wrong = [(a, b) for a, b in zip(want, got, strict=False) if a != b]
    for a, b in wrong[:10]:
        print(f"nvim: {a[:300]}\nrvim: {b[:300]}")
    if wrong or len(want) != len(got):
        print(f"FAIL conversion_users_parity: {len(wrong)} of {len(want)} differ, {len(got)} rows")
        return 1
    print(f"PASS conversion_users_parity ({len(want)} rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

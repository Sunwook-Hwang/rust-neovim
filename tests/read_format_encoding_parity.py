#!/usr/bin/env python3
"""#643 #644: the format, encoding and message of a read do not depend on how the file is read.

Files of 4 KiB and more are loaded in one piece, larger ones are mapped, all others block by block.
nvim decides 'fileformat' from its first block: 8 KiB while it looks for a BOM ("ucs-bom"), 64 KiB
otherwise. The loads in one piece looked at 64 KiB always, and lost the [NOT converted] of a forced
"ucs-bom" without BOM. Contents x sizes around every boundary x 'fileformats', 'fileencodings' and
the ++opt arguments: options, text and message of each read.
Usage: read_format_encoding_parity.py RVIM [NVIM_ORACLE]
"""
import itertools
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SIZES = [0, 1, 100, 4095, 4096, 8191, 8192, 8193, 8195, 8196, 9100, 65537, 73731]


def put(size, *marks, fill=b'x'):
    """`size` bytes of `fill` with each (offset, bytes) of `marks` over them."""
    text = bytearray((fill * (size // len(fill) + 1))[:size])
    for at, mark in marks:
        if 0 <= at and at + len(mark) <= size:
            text[at:at + len(mark)] = mark
    return bytes(text)


CONTENTS = {
    'unix': lambda n: put(n, fill=b'line\n'),
    'dos': lambda n: put(n, fill=b'line\r\n'),
    'mac': lambda n: put(n, fill=b'line\r'),
    'no end of line': put,
    'mac, one LF': lambda n: put(n, (0, b'a\rb\rc\n'), (n - 6, b'\nlast\n')),
    'mac, many LF after 8 KiB': lambda n: put(n, (0, b'a\rb\rc\n'), (9000, b'\n' * 9)),
    'mac, many LF after 64 KiB': lambda n: put(n, (0, b'a\rb\rc\n'), (66000, b'\n' * 9)),
    'unix, many CR after 8 KiB': lambda n: put(n, (0, b'a\rb\nc\nd\n'), (9000, b'\r' * 9)),
    'unix, many CR after 64 KiB': lambda n: put(n, (0, b'a\rb\nc\nd\n'), (66000, b'\r' * 9)),
    'first LF after 8 KiB': lambda n: put(n, (8200, b'\nx\r\n')),
    'first LF after 64 KiB': lambda n: put(n, (65600, b'\nx\r\n')),
    'first CR LF after 8 KiB': lambda n: put(n, (8200, b'\r\nx\r\ny\r')),
    'only CR, after 8 KiB': lambda n: put(n, (8200, b'\rx\r')),
    'CR LF over 4096': lambda n: put(n, (4095, b'\r\n')),
    'CR LF over 8192': lambda n: put(n, (8191, b'\r\n')),
    'CR LF over 8195': lambda n: put(n, (8194, b'\r\n')),
    'CR LF over 65536': lambda n: put(n, (65535, b'\r\n')),
    'LF at 8191': lambda n: put(n, (100, b'\r\r'), (8191, b'\n')),
    'LF at 8192': lambda n: put(n, (100, b'\r\r'), (8192, b'\n')),
    'dos, then one LF': lambda n: put(n, (n - 3, b'x\n'), fill=b'line\r\n'),
    'unix, then CR LF': lambda n: put(n, (n - 3, b'\r\n'), fill=b'line\n'),
    'dos, CTRL-Z': lambda n: put(n, (n - 1, b'\x1a'), fill=b'line\r\n'),
    'NUL': lambda n: put(n, (n // 2, b'\0'), fill=b'line\n'),
    'BOM': lambda n: put(n, (0, b'\xef\xbb\xbf'), fill=b'line\n'),
    'BOM, mac, one LF': lambda n: put(n, (0, b'\xef\xbb\xbfa\rb\rc\n'), (9000, b'\n' * 9)),
    'BOM, LF at 8191': lambda n: put(n, (0, b'\xef\xbb\xbfa\r\r'), (8191, b'\n')),
    'BOM, dos, then one LF': lambda n: put(n, (0, b'\xef\xbb\xbf'), (n - 3, b'x\n'), fill=b'line\r\n'),
    'UTF-16 BOM': lambda n: ('\ufeff' + 'l\u00e9ne\r\n' * (n // 12 + 1)).encode('utf-16-le')[:n],
    'two-byte characters': lambda n: put(n, fill='\u00e9'.encode()),
    'latin1 early': lambda n: put(n, (50, b'\xe9'), fill=b'line\n'),
    'latin1 late, mac, one LF': lambda n: put(n, (0, b'a\rb\rc\n'), (9000, b'\n' * 9), (n - 9, b'\xe9')),
}
FORMATS = ['unix,dos,mac', 'unix,dos', 'mac,unix', 'mac,dos,unix', 'dos,mac', 'dos', 'unix', 'mac', '']
ENCODINGS = ['ucs-bom,utf-8,default,latin1', 'utf-8', '', 'ucs-bom', 'latin1', 'ucs-bom,latin1',
             'utf-8,ucs-bom,latin1', 'ucs-bom,utf-16le,latin1', 'nosuch,ucs-bom,utf-8']
ARGUMENTS = ['', '++ff=unix', '++ff=dos', '++ff=mac', '++enc=ucs-bom', '++enc=utf-8', '++enc=latin1',
             '++enc=utf-16le', '++enc=nosuch', '++bin', '++enc=ucs-bom ++ff=mac',
             '++enc=ucs-bom ++bad=drop', '++enc=utf-8 ++bad=keep']
SETTINGS = list(dict.fromkeys([
    *((f, ENCODINGS[0], '') for f in FORMATS),
    *((f, ENCODINGS[0], '++enc=utf-8') for f in FORMATS[:4]),
    *((FORMATS[0], e, '') for e in ENCODINGS),
    *((FORMATS[0], ENCODINGS[0], a) for a in ARGUMENTS),
]))

# Text that is converted block by block: lines and characters over the ends of the blocks.
CONVERTED = {
    'EUC-JP': lambda n: put(n, fill='\u3042x\u3044\u4e9c\n'.encode('euc-jp')),
    'EUC-JP, one line': lambda n: put(n, fill='\u3042x\u3044'.encode('euc-jp')),
    'EUC-JP, bad bytes': lambda n: put(n, (40, b'\xff'), (n - 30, b'\xff\xff'), fill='\u3042x\n'.encode('euc-jp')),
    'UTF-16': lambda n: put(n, fill='l\u00e9\U0001f600n\n'.encode('utf-16-le')),
    'UTF-16, one line': lambda n: put(n, fill='l\u00e9\U0001f600'.encode('utf-16-le')),
    'UTF-32': lambda n: put(n, (n // 8 * 4, b'\xff' * 4), fill='l\u00e9\U0001f600n\n'.encode('utf-32-be')),
    'latin1, one line': lambda n: put(n, fill=b'\xe9x'),
}
CONVERTED_SIZES = [61, 8191, 73731, 200003]
CONVERTED_SETTINGS = [
    (FORMATS[0], ENCODINGS[0], f'++enc={encoding}{bad}')
    for encoding in ('euc-jp', 'utf-16le', 'ucs-4', 'latin1') for bad in ('', ' ++bad=keep', ' ++bad=drop', ' ++bad=X')
] + [(FORMATS[0], 'euc-jp,latin1', ''), (FORMATS[0], 'utf-16le,ucs-4,latin1', '')]

RUN = r"""
local a = vim.api
local out = {}
vim.o.undofile, vim.o.swapfile = false, false
vim.opt.shortmess:remove('F')
for _, row in ipairs(vim.json.decode(table.concat(vim.fn.readfile('rows.json')))) do
  local file, formats, encodings, argument = unpack(row)
  vim.v.errmsg = ''
  vim.o.fileformats, vim.o.fileencodings = formats, encodings
  local ok, message = pcall(vim.fn.execute, ('edit! %s %s'):format(argument, file))
  local count = a.nvim_buf_line_count(0)
  local text = table.concat(a.nvim_buf_get_lines(0, 0, -1, false), '\n')
  out[#out + 1] = { ok, message, vim.v.errmsg, vim.bo.fileformat, vim.bo.fileencoding, vim.bo.bomb,
    vim.bo.endofline, vim.bo.endoffile, vim.bo.readonly, vim.bo.binary, count,
    a.nvim_buf_get_offset(0, count), vim.fn.sha256(text) }
  vim.cmd('bwipeout!')
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.RESULT)
vim.cmd('qa!')
"""


def main():
    subject = str(Path(sys.argv[1]).resolve())
    oracle = sys.argv[2] if len(sys.argv) > 2 else oracle_path()
    if oracle is None:
        sys.exit('no nvim to compare with')
    with tempfile.TemporaryDirectory(prefix='read-format-') as directory:
        root = Path(directory)
        rows = []
        for index, (name, make) in enumerate(CONTENTS.items()):
            texts = set()
            for size in SIZES:
                text = make(size)
                # A mark that does not fit leaves the text of 'no end of line': once is enough.
                if text in texts or (make is not put and text == put(size)):
                    continue
                texts.add(text)
                (root / f'{index}-{size}').write_bytes(text)
                rows += [[f'{index}-{size}', *setting] for setting in SETTINGS]
        for index, make in enumerate(CONVERTED.values(), len(CONTENTS)):
            for size in CONVERTED_SIZES:
                (root / f'{index}-{size}').write_bytes(make(size))
                rows += [[f'{index}-{size}', *setting] for setting in CONVERTED_SETTINGS]
        (root / 'rows.json').write_text(json.dumps(rows))
        (root / 'run.lua').write_text(RUN)

        def run(editor, result, **more):
            process = subprocess.run(
                [editor, '--clean', '--headless', '-n', '-i', 'NONE', '-c', 'luafile run.lua'], cwd=root,
                env=editor_env(editor) | {'RESULT': result} | more, stdin=subprocess.DEVNULL, capture_output=True,
                timeout=250)
            assert (root / result).exists(), process.stderr[-2000:]
            return json.loads((root / result).read_text())

        theirs = run(oracle, 'theirs')
        ours = run(subject, 'ours')
        # The way files of 16 MiB and more are read, for all from 4 KiB on.
        mapped = run(subject, 'mapped', RVIM_LARGE_FILE_THRESHOLD='4096')
    names = [*CONTENTS, *CONVERTED]
    different = [(row, a, b) for row, a, b in zip(rows * 2, ours + mapped, theirs * 2) if a != b]
    for (file, *setting), a, b in different[:20]:
        index, size = file.split('-')
        print(f'DIFF {names[int(index)]}, {size} bytes, {setting}\n  rvim {a}\n  nvim {b}')
    print(f'read format and encoding: {len(rows)} reads in two ways, {len(different)} differ from nvim')
    assert len({tuple(row[3:6]) for row in theirs}) > 8, 'the reads do not reach the formats and encodings'
    sys.exit(bool(different) or not len(ours) == len(mapped) == len(theirs) == len(rows))


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""What a script does with a Blob, against nvim 0.12.6: values, errors, sharing and locks.

See dict_typed_reads_parity.py for how a case runs.
usage: blob_value_parity.py [binary]
"""

from dict_typed_reads_parity import compare

BLOBS = ["0z", "0z00", "0z0011223344", "repeat(0z01FF, 60)", "v:_null_blob"]
READS = [
    *(f"b[{at}]" for at in (0, 4, 5, -1, -5, -6, "'1'")),
    *(f"b[{part}]" for part in (":", "1:3", "1:1", "3:1", "-2:", ":-2", "-9:9", "5:", ":'2'")),
    *(f"slice(b, {part})" for part in ("0", "1, 3", "1, -1", "-2", "4, 2", "0, 99")),
    "b + 0zAA", "0zAA + b", "b + b", "b + [1]", "b == 0z0011223344", "b == b", "b != 0z", "b is b",
    "b is copy(b)", "b is 0z", "b == [0]", "b > 0z", "b == v:_null_blob", "[b] == [copy(b)]", "len(b)", "empty(b)",
    "string(b)", "b + 0", "type(b)", "copy(b)", "deepcopy([b, b])", "reverse(copy(b))", "blob2list(b)",
    "list2blob(blob2list(b)) == b", "repeat(b, 0)", "repeat(b, 3)", "repeat(b, -1)", "index(b, 0x22)",
    "index(b, 0x22, -2)", "indexof(b, 'v:val == 0xFF')", "reduce(b, {a, v -> a + v}, 0)", "items(b)", "max(b)",
    "json_encode(b)", "json_encode({'k': b})", "msgpackdump([b], 'B')", "msgpackparse(msgpackdump([b, 'x'], 'B'))",
    "msgpackparse(b)", "msgpackdump([b])", "luaeval('_A', b)", "luaeval('#_A', b)", "luaeval('{_A, _A}', b)",
    "nvim_eval('g:b')", "writefile(b, 'blob')", "sha256(b)", "filter(copy(b), 'v:val')", "map(copy(b), 'v:val + 1')",
    "map(copy(b), '300')", "map(copy(b), '\"x\"')", "mapnew(b, 'v:key')", "filter(copy(b), 'v:key % 2')", "join(b)",
    "str2nr(b)", "printf('%s', b)", "extend(b, 0z)", "sort(b)", "matchstr(b, 'x')", "foreach(copy(b), 'let g:n += v:val')",
]
WRITES = [
    *(f"let b[{at}] = {to}" for at in (0, 4, 5, 6, -1, "'0'", "[]") for to in ("0x7F", "256", "-1", "'9'", "0z01", "[]")),
    *(f"let b[{part}] = {to}" for part in ("1:2", "0:4", "0:", ":1", "3:1", "4:5", "-2:-1") for to in ("0z0A0B", "b", "0z", "[1, 2]", "7")),
    "let b[0] += 1", "let b[0:1] .= 0z01", "let b += 0zEE", "let b += b", "let b += 1", "let b .= 0z01", "let b -= 0z01",
    *(f"let g:r = add(b, {n})" for n in ("9", "255", "256", "-1", "'5'", "[]", "0z01")),
    *(f"let g:r = insert(b, {n})" for n in ("9", "256", "9, 2", "9, 5", "9, 6", "9, -1", "9, -6", "'a'", "9, []")),
    *(f"let g:r = remove(b, {n})" for n in ("0", "-1", "4", "5", "-6", "1, 2", "1, -1", "2, 1", "0, 4", "0, 5", "[]", "1, []", "9, []")),
    "let g:r = reverse(b)", "let g:r = map(b, 'v:val / 2')", "let g:r = filter(b, 'v:val > 0x11')", "unlet b[0]",
    "let g:r = filter(b, 'add(b, 1) isnot 0')", "let g:r = map(b, 'remove(b, 0)')", "let [g:r, g:s; g:t] = b",
    "let g:r = []\nfor x in b\ncall add(g:r, x)\nif len(b) < 200\nlet b += 0z05\nendif\nendfor", "for [x, y] in b\nendfor",
]
OTHERS = [
    "0z00.11", "0zAbCd", "list2blob([1, 255])", "list2blob([1, 256])",
    "list2blob([-1])", "list2blob(['1', '0x10'])", "list2blob([1, []])", "list2blob([])", "list2blob(1)", "list2blob(v:_null_list)",
    "blob2list(1)", "blob2list([])", "list2blob([v:true, 1.5])", "luaeval('\"a\\0b\"')", "json_decode('\"a\\u0000b\"')",
    "msgpackparse(0zC403616263)", "msgpackparse(0zA3610062)", "msgpackparse([\"\\xc4\\x02a\\n\"])", "readblob('none')",
]
# In these nvim leaves the script instead of going to :catch, so they run with :silent!.
SILENT = ["let g:r = 0z1", "let g:r = 0z0G", "let g:r = 0z.00", "let g:r = 0z0011..22", "let g:r = b .. 'x'", "let g:r = b ? 1 : 2",
          "let g:r = b[[]]", "let g:r = b[[]:]", "unlet b[0:1]"]


def tried(line: str) -> str:
    return f"try\n{line}\ncatch\nlet g:e = v:exception\nendtry\n"


START = "unlet! b g:c\nlet g:e = ''\nlet g:r = 'none'\nlet g:n = 0\n"
SEEN = "[g:e, g:r, g:n]"
AFTER = "[g:e, g:r, b, g:c, b is g:c]"
CASES = [(SEEN, "{}", START + f"let g:b = {blob}\nlet b = g:b\n" + tried(f"let g:r = {read}")) for blob in BLOBS for read in READS]
CASES += [(AFTER, "{}", START + f"let g:c = {blob}\nlet b = g:c\n{lock}" + tried(write))
          for blob in BLOBS for write in WRITES for lock in ("", "lockvar b\n")]
CASES += [(AFTER, "{}", START + f"let g:c = 0z0011\nlet b = g:c\nsilent! {line}") for line in SILENT]
CASES += [(SEEN, "{}", START + tried(f"let g:r = {other}")) for other in OTHERS]
CASES += [(SEEN, "{}", START + f"let g:b = {blob}\n" + tried("call writefile(g:b, 'blob.bin')\nlet g:r = [readfile('blob.bin', 'B'), "
          "readblob('blob.bin'), readblob('blob.bin', 1, 2), readblob('blob.bin', -2)]")) for blob in BLOBS]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))

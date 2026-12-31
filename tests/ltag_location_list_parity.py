#!/usr/bin/env python3
"""The location list of `:ltag` for tags with every kind of address (#271).

Each pair of addresses stands behind one more tag with a pattern. The entries (line, pattern, text)
and the places `:lnext` jumps to must be those of Neovim 0.12.6: an address 0 has no line, and its
entry then keeps the pattern of the tag before it. Neovim reads memory it never wrote when no tag
came before; that pattern is left out here.

    ltag_location_list_parity.py <editor binary>
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path

ADDRESSES = [
    "0", "00", '0;"\tf', "3", "99999999999", "-1", "+1", "$", "2foo", "/^two foo$/", "/^one$/", "/one/", "//", "/$/",
    '/^/;"\tf', "/a\\/b/", "?two foo?", '?two foo?;"\tf', "call search('x')", "/two/|3", "/x*[y]/",
]
SCRIPT = r"""
let g:results = []
for [first, second] in json_decode(readfile('cases.json')[0])
  call writefile(["foo\tXa\t" .. first, "foo\tXb\t" .. second, "foo\tXc\t/^three$/", "foo\tXd\t0"], 'tags')
  enew!
  let v:errmsg = ''
  silent! ltag foo
  let result = [first, second, v:errmsg]
  call add(result, map(getloclist(0), {_, item -> [bufname(item.bufnr), item.lnum, strtrans(item.pattern), item.valid, strtrans(item.text), item.type]}))
  for step in range(4)
    let v:errmsg = ''
    silent! lnext
    call add(result, [bufname(), getcurpos()[1:2], v:errmsg])
  endfor
  call add(g:results, result)
endfor
call writefile([json_encode(g:results)], 'out.json')
qall!
"""


def run(binary, root):
    root.mkdir()
    for name in ("Xa", "Xb", "Xc", "Xd"):
        (root / name).write_text("one\ntwo foo\nthree\na/b\nx\nxy\n")
    (root / "cases.json").write_text(json.dumps([[first, second] for first in ADDRESSES for second in ADDRESSES]))
    (root / "case.vim").write_text(SCRIPT)
    subprocess.run([binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "case.vim"], cwd=root,
                   env=editor_env(root, Path(binary)), stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
    results = json.loads((root / "out.json").read_text())
    for result in results:
        for entry, address in zip(result[3], result[:2]):
            if not address[0].isdigit():  # It has a pattern, and the entries behind it keep that one.
                break
            if address[0] == "0":
                entry[2] = "(not written)"
    return results


def main():
    with TemporaryDirectory() as directory:
        expected = run(oracle_path(), Path(directory) / "nvim")
        actual = run(str(Path(sys.argv[1]).resolve()), Path(directory) / "rvim")
    wrong = [(want, got) for want, got in zip(expected, actual, strict=True) if want != got]
    for want, got in wrong[:8]:
        print("nvim:", json.dumps(want), "\nrvim:", json.dumps(got))
    print(f"ltag_location_list_parity: {len(expected) - len(wrong)} of {len(expected)} lists equal")
    return bool(wrong) or not expected


if __name__ == "__main__":
    sys.exit(main())

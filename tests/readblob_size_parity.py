#!/usr/bin/env python3
"""readblob() with every kind of offset and size gives the bytes and errors of Neovim 0.12.6.

The length of a blob is an `int`: of a larger size Neovim uses the low 32 bits. A size of 4 GB for a
character device is then a negative length and E485; rvim tried to read 4 GB. The files are sparse.
Left out are
sizes that ask for a real blob of gigabytes, and negative lengths for a regular file: Neovim then writes
to address 0.

    readblob_size_parity.py <editor binary>
"""
import json
import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path

GB4 = 1 << 32
FILES = {"empty": 0, "small": 26, "wrapped": GB4 + 10, "negative": 3 << 30}
NUMBERS = [0, 1, 5, 25, 26, 27, 100, 1 << 31, 3 << 30, 4_000_000_000, GB4 - 1, GB4, GB4 + 3, GB4 + 9, GB4 + 10, (1 << 62) + 7, (1 << 63) - 1]
NUMBERS += [-number for number in NUMBERS[1:]] + [-(1 << 63)]
PATHS = [*FILES, "/dev/zero", "/dev/null", "missing", ".", ""]
SCRIPT = r"""
let g:results = []
for [path, offset, size] in json_decode(readfile('cases.json')[0])
  let v:errmsg = ''
  try
    let blob = readblob(path, offset, size)
    call add(g:results, [len(blob), string(blob), v:errmsg])
  catch
    call add(g:results, ['error', v:exception, v:errmsg])
  endtry
  silent! let blob = readblob(path, offset, size)
  call add(g:results, [blob is v:_null_blob, len(blob)])
endfor
call add(g:results, [readblob('small'), readblob('small', 20), readfile('small', 'B')]->map({_, blob -> string(blob)}))
call writefile([json_encode(g:results)], 'out.json')
qall!
"""


def cases():
    """The cases whose blob is no larger than a few bytes."""
    chosen = []
    for path in PATHS:
        length = FILES.get(path, 0)
        device = path.startswith("/dev/")
        for offset in NUMBERS:
            for size in NUMBERS:
                read = size
                if offset >= 0:
                    if size == -1 or (size > length - offset and not device):
                        read = length - offset
                else:
                    start = min(-offset, length) if not device else -offset
                    if size == -1 or size > start:
                        read = start
                if read <= 0 or read % GB4 <= 1000 or device and read % GB4 >= GB4 // 2:
                    chosen.append([path, offset, size])
    return chosen


def run(binary, root):
    root.mkdir()
    for name, length in FILES.items():
        (root / name).write_bytes(b"abcdefghijklmnopqrstuvwxyz"[:length])
        os.truncate(root / name, length)
    (root / "cases.json").write_text(json.dumps(cases()))
    (root / "case.vim").write_text(SCRIPT)
    done = subprocess.run([binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "case.vim"], cwd=root,
                          env=editor_env(root, Path(binary)), stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
    if not (root / "out.json").exists():
        sys.exit(f"{binary} gave no results, status {done.returncode}: {done.stderr[-300:]}")
    return json.loads((root / "out.json").read_text())


def main():
    with TemporaryDirectory() as directory:
        expected = run(oracle_path(), Path(directory) / "nvim")
        actual = run(str(Path(sys.argv[1]).resolve()), Path(directory) / "rvim")
    names = [case for case in cases() for _ in range(2)] + ["whole"]
    wrong = [item for item in zip(names, expected, actual, strict=True) if item[1] != item[2]]
    for name, want, got in wrong[:10]:
        print(name, "\nnvim:", want, "\nrvim:", got)
    print(f"readblob_size_parity: {len(names) - len(wrong)} of {len(names)} results equal")
    return bool(wrong) or not expected


if __name__ == "__main__":
    sys.exit(main())

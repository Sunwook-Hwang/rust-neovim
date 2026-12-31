#!/usr/bin/env python3
"""Search patterns from a ShaDa file survive functions, autocommands and a second session.

A pattern's entry may hold keys that this version does not know. They stay with the pattern: a
function or an autocommand that searches gives the pattern back with them, and `:wshada` writes
them. They were freed twice instead, which ended the editor. nvim 0.12.6 has the same fault, so it
reads the file without those keys, and rvim, which reads both files, must agree with it.
Usage: shada_saved_patterns_parity.py [rvi-binary]
"""
from __future__ import annotations

import struct
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
let g:o = []
func Note(name)
  call add(g:o, printf('%s: @/=%s fwd=%d hls=%d pos=%s line=%s count=%s', a:name, string(@/), v:searchforward,
        \ v:hlsearch, string(getpos('.')[1:2]), string(getline('.')), string(searchcount({'recompute': 1}))))
endfunc
func Look(p)
  exe 'silent! normal! /' . a:p . "\r"
  s/two/TWO/e
  call search('beta')
endfunc
func Outer()
  call Look('gamma')
  call Look('beta')
  silent! normal! ?alpha?e+1
endfunc
func Assign()
  let @/ = 'zeta'
endfunc
set hls
call setline(1, ['alpha one', 'beta two', 'gamma alpha', 'beta', 'x beta alpha'])
rshada! $SHADA
call Note('read')
au User Probe exe "silent! normal! /two\r" | s/one/ONE/e
let g:keep = ['call Outer()', 'call Outer()', 'normal! n', 'normal! N', 'doautocmd User Probe',
      \ 'doautocmd User Probe | doautocmd User Probe', 'call Outer() | keeppatterns s/a/a/e']
let g:own = ['%s//Q/gne', 's/~/&/e', "normal! gg/beta/e\r", 'normal! n', 'call Outer()',
      \ "normal! gg/beta/;/alpha\r", 'normal! n', 'call Assign()', 'normal! n', 'g/alpha/call Look("two")', 'call Outer()',
      \ 'g/gamma/s/a/A/']
let g:again = ['rshada! $SHADA', 'call Outer()', 'doautocmd User Probe']
for g:part in ['keep', 'own', 'again']
  for g:cmd in g:[g:part]
    let v:errmsg = ''
    exe 'silent!' g:cmd
    call Note(strtrans(g:cmd) . ' [' . v:errmsg . ']')
  endfor
  exe 'wshada! ' . $OUT . '.' . g:part
endfor
call writefile(g:o, $OUT)
qall!
"""
KEYS = {b"xk1": b"\xc4\x28" + b"A" * 40, b"xk2": b"\x4d"}
TRUE, FALSE = b"\xc3", b"\xc2"


def pattern(text: bytes, stamp: int, extra: dict[bytes, bytes], **flags: bytes) -> bytes:
    keys = {b"sp": b"\xc4" + bytes([len(text)]) + text}
    keys |= {name.encode(): value for name, value in flags.items()} | extra
    body = bytes([0x80 + len(keys)])
    body += b"".join(bytes([0xA0 + len(name)]) + name + value for name, value in keys.items())
    return bytes([2, stamp, 0xCC, len(body)]) + body


def shada(extra: dict[bytes, bytes]) -> bytes:
    return pattern(b"alpha", 100, extra, su=TRUE, sh=TRUE, sc=FALSE, sb=TRUE) + pattern(
        b"beta", 101, extra, ss=TRUE, sm=FALSE, su=FALSE
    )


def number(data: bytes, at: int) -> tuple[int, int]:
    size = {0xCC: ">B", 0xCD: ">H", 0xCE: ">I", 0xCF: ">Q"}.get(data[at])
    if size is None:
        return data[at], at + 1
    return struct.unpack_from(size, data, at + 1)[0], at + 1 + struct.calcsize(size)


def pattern_entries(data: bytes) -> list[bytes]:
    """The bodies of the pattern entries."""
    at, found = 0, []
    while at < len(data):
        kind, at = number(data, at)
        _, at = number(data, at)
        size, at = number(data, at)
        if kind == 2:
            found.append(data[at : at + size])
        at += size
    return found


def without(entry: bytes, extra: dict[bytes, bytes]) -> bytes:
    """The entry with the unknown keys taken out."""
    for name, value in extra.items():
        item = bytes([0xA0 + len(name)]) + name + value
        if item in entry:
            entry = bytes([entry[0] - 1]) + entry[1:].replace(item, b"", 1)
    return entry


def session(binary: Path, home: Path, extra: dict[bytes, bytes]) -> tuple[list[str], dict[str, list[bytes]]]:
    home.mkdir()
    (home / "in.shada").write_bytes(shada(extra))
    (home / "script.vim").write_text(SCRIPT, encoding="utf-8")
    out = home / "out"
    env = editor_env(binary, home, SHADA=str(home / "in.shada"), OUT=str(out))
    command = [str(binary), "--clean", "--headless", "-n", "-i", str(home / "own.shada")]
    run = subprocess.run([*command, "-S", str(home / "script.vim")], env=env, timeout=60, capture_output=True)
    if run.returncode or not out.exists():
        sys.exit(f"FAIL {binary} {sorted(extra)}: exit {run.returncode}\n{run.stderr.decode(errors='replace')[-500:]}")
    names = ("keep", "own", "again")
    written = {name: pattern_entries(Path(f"{out}.{name}").read_bytes()) for name in names}
    return out.read_text(encoding="utf-8").splitlines(), written


def main() -> int:
    rvim = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    failures = 0

    def check(name: str, want: object, have: object) -> None:
        nonlocal failures
        if want != have:
            failures += 1
            print(f"FAIL {name}\n  want {want}\n  have {have}")

    with tempfile.TemporaryDirectory(prefix="shada-patterns-") as tmp:
        want, want_files = session(oracle_path(), Path(tmp, "nvim"), {})
        plain, plain_files = session(rvim, Path(tmp, "plain"), {})
        extra, extra_files = session(rvim, Path(tmp, "extra"), KEYS)
        for name, have in (("known keys", plain), ("unknown keys", extra)):
            check(f"{name}: steps", len(want), len(have))
            for left, right in zip(want, have):
                check(name, left, right)
        for name in want_files:
            check(f"{name}: file", want_files[name], plain_files[name])
            check(f"{name}: with unknown keys", want_files[name], [without(e, KEYS) for e in extra_files[name]])
            kept = [all(key in entry for key in KEYS) for entry in extra_files[name]]
            check(f"{name}: unknown keys kept", [name != "own"] * 2, kept)

        # A second session reads that file at its start, merges into it at its end.
        home = Path(tmp, "second")
        home.mkdir()
        file = home / "main.shada"
        file.write_bytes(shada(KEYS))
        env = editor_env(rvim, home)
        for turn in range(2):
            command = [str(rvim), "--clean", "--headless", "-n", "-i", str(file), "+doautocmd User None", "+qall!"]
            run = subprocess.run(command, env=env, timeout=60, capture_output=True)
            check(f"session {turn}: exit", 0, run.returncode)
            kept = [b"xk1" in entry and b"xk2" in entry for entry in pattern_entries(file.read_bytes())]
            check(f"session {turn}: unknown keys kept", [True, True], kept)
    print(f"shada_saved_patterns_parity: {'FAIL' if failures else 'pass'} ({len(want)} steps)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

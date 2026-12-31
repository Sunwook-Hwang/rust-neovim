#!/usr/bin/env python3
"""A large file keeps its buffer text whatever happens to the file on disk.

Files over the large-file threshold were read lazily from the user's own inode, so a
truncate or rewrite in place by another process emptied or replaced lines of the open
buffer, and :w saved the damage without an error. The same steps run in nvim 0.12.6.
Usage: large_file_private_snapshot_parity.py [rvi-binary]
"""
from __future__ import annotations

import hashlib
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
TEXT = "".join(f"line {i} the quick brown \u00e9\ud55c\uae00 fox\n" for i in range(1, 6001)).encode()

# What another process does to the open file "f". All but "replace" and "unlink" keep the inode.
CHANGES = {
    "none": "true",
    "truncate": ": > f",
    "shorten": "head -c 70001 f > g; cat g > f",
    "rewrite": "sed s/quick/SLOW/ f > g; cat g > f",
    "other": "yes other content | head -n 20000 > g; cat g > f",
    "same_size": "tr a-y b-z < f > g; cat g > f",
    "append": "echo appended >> f",
    "recreate": "rm f; yes other | head -n 9 > f",
    "unlink": "rm f",
    "replace": "yes other | head -n 9 > g; mv g f",
}

# What the user does then. Every step reads lines that were not loaded before the change.
STEPS = [
    "write! saved",
    "write!",
    "3000delete | 10put ='new line' | write! saved | undo | write! saved2",
    "4000,4100yank | $put | write! saved",
    "%substitute/brown/BROWN/ | write! saved",
    "global/line 5..9 /delete | write! saved",
    "call cursor(1, 1) | call search('line 5999 ') | call append('$', line('.')) | write! saved",
    "call append('$', [line2byte(4500), byte2line(150000), wordcount().bytes]) | write! saved",
    "2000,5000write! saved | 5500,$write! >> saved",
    "set fileformat=dos | write! saved",
    "set backupcopy=yes writebackup | write!",
    "set nowritebackup | write!",
    "1delete | write! | checktime | silent! undo | write! saved",
    "edit! | write! saved",
    # insert and replace at the head, in the middle and at the end, then undo and redo it all
    "call append(0, 'H') | call append(3000, ['M', 'N']) | call append('$', 'T') | write! saved"
    " | silent undo | write! saved2 | silent redo | write! saved",
    "call setline(1, 'H') | call setline(3000, 'M') | call setline('$', 'T') | write! saved"
    " | silent undo | write! saved2 | silent redo | write! saved",
    "1delete | 3000,3500delete | $delete | write! saved | silent undo | write! saved2"
    " | silent redo | write! saved",
    "checktime | write! saved",
    "call setline(5, 'mine') | checktime | write! saved",
    "call setline(5, 'mine') | preserve | write! saved",
]

SCRIPT = r"""
set autoread directory=.
let s:out = []
edit f
call add(s:out, getline(1) . getline(100))
call system('cd ' . shellescape(getcwd()) . '; {change}')
let v:errmsg = ''
try
  silent {step}
catch
  call add(s:out, v:exception)
endtry
call add(s:out, line('$') . ' ' . &modified . ' ' . v:errmsg)
" :w! to another file never writes less than the buffer holds without an error.
let s:empty = line('$') == 1 && getline(1) == ''
let s:held = s:empty ? 0 : line2byte(line('$') + 1) - 1
silent! write! all
call add(s:out, 'short write: ' . (getfsize('all') != s:held && v:errmsg == '' && &eol))
call add(s:out, sha256(join(getline(1, '$'), "\n")))
call add(s:out, getline(2999, 3001) + getline(5998, 6004))
call writefile([string(s:out)], 'out.txt')
qa!
"""


def digest(path: Path) -> str:
    if not path.exists():
        return "missing"
    data = path.read_bytes()
    return f"{len(data)}:{hashlib.sha256(data).hexdigest()[:12]}"


def run(binary: Path, change: str, step: str, text: bytes) -> tuple[str, ...]:
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        work, private = tmp / "work", tmp / "private"
        work.mkdir()
        private.mkdir()
        (work / "f").write_bytes(text)
        script = tmp / "s.vim"
        script.write_text(SCRIPT.replace("{change}", CHANGES[change]).replace("{step}", step))
        env = dict(os.environ, XDG_STATE_HOME=str(tmp), XDG_DATA_HOME=str(tmp),
                   XDG_CONFIG_HOME=str(tmp), TMPDIR=str(private), RVIM_LARGE_FILE_THRESHOLD="65536")
        env.pop("VIMRUNTIME", None)
        subprocess.run([str(binary), "-u", "NONE", "-i", "NONE", "--headless", "-S", str(script)],
                       env=env, cwd=work, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        out = work / "out.txt"
        left = sorted(p.name for p in private.rglob("rvim.snapshot*"))
        names = sorted(p.name for p in work.iterdir())
        if "short write: 1" in (out.read_text() if out.exists() else ""):
            names.append("SHORT WRITE WITHOUT ERROR")
        return (out.read_text() if out.exists() else "NO OUTPUT", digest(work / "f"),
                digest(work / "saved"), digest(work / "saved2"), str(names), str(left))


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=work.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    cases = [(c, s, TEXT) for c in CHANGES for s in STEPS]
    crlf, no_eol = TEXT.replace(b"\n", b"\r\n"), TEXT[:-1]
    cases += [(c, s, t) for c in ("truncate", "rewrite") for s in STEPS[:3] for t in (crlf, no_eol)]
    fails = 0
    with ThreadPoolExecutor(4) as pool:
        results = list(pool.map(lambda case: (run(rvi, *case), run(ORACLE, *case)), cases))
    for (change, step, text), (got, want) in zip(cases, results):
        if got != want or want[0] == "NO OUTPUT" or "SHORT WRITE" in got[4]:
            fails += 1
            print(f"FAIL {change} | {step}\n  rvi={str(got)[:700]}\n  nvim={str(want)[:700]}")
    print(f"large_file_private_snapshot_parity: {len(cases) - fails}/{len(cases)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())

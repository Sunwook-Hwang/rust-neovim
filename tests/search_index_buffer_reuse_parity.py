#!/usr/bin/env python3
"""Searches in a new buffer never use matches of an earlier, wiped buffer.

searchit()'s shared MatchIndex (RS-167) is keyed by the raw buf_T pointer + changedtick
(+ a number that moves with each change of a text). A wiped buffer's
memory is reused by a later buffer whose changedtick restarts at the same values, so the key
matches and /, ?, n, dn, gn jump to the OLD buffer's match positions: wrong cursor, wrong
deletes, and deletes that split a multibyte char (then getreg() on the result hangs).

Each scenario churns bufhidden=wipe buffers with distinct content and searches only in some
of them, so a later buffer reuses an earlier searched buffer's allocation.
Usage: search_index_buffer_reuse_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# (name, keys run in every searched buffer; result = cursor, searchcount() and buffer text)
SCENARIOS = [
    ("slash", "gg/a\\r"),
    ("question-wrap", "gg?a\\r"),
    ("n-after-search", "gg/a\\rggn"),
    ("delete-to-match", "ggd/a\\r"),
    ("dn", "gg/a\\rggdn"),
    ("gn", "gg/a\\rggdgn"),
    ("star", "gg/a\\rgg*"),
]

SCRIPT = r"""
let s:o = []
for s:every in [2, 3]
  for s:i in range(40)
    enew!
    setlocal bufhidden=wipe noswapfile
    call setline(1, map(range(8), {k, v -> k == (s:i * 3) % 8 ? 'a' . s:i . ' é' : 'x é'}))
    if s:i % s:every == 0
      try
        exe "normal! {keys}"
      catch
        call add(s:o, 'EXC')
      endtry
      let s:sc = searchcount()
      call add(s:o, s:every . '/' . s:i . ':' . line('.') . ',' . col('.') . ' ' . s:sc.current . '/' . s:sc.total . ' ' . join(getline(1, '$'), '|'))
    endif
  endfor
endfor
call writefile(s:o, '{out}')
qa!
"""


def run(binary: Path, keys: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{keys}", keys).replace("{out}", str(out)))
        env = dict(os.environ, XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        try:
            subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)], env=env,
                           cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        return out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    fails = 0
    for name, keys in SCENARIOS:
        got, want = run(rvi, keys), run(ORACLE, keys)
        if got != want:
            fails += 1
            bad = next((i for i, (g, w) in enumerate(zip(got, want)) if g != w), min(len(got), len(want)))
            print(f"FAIL {name}: first diff at {bad}: rvi={got[bad:bad + 1]} nvim={want[bad:bad + 1]}")
    print(f"search_index_buffer_reuse_parity: {len(SCENARIOS) - fails}/{len(SCENARIOS)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())

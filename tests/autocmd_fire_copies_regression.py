#!/usr/bin/env python3
# mode: engine-independent core path; bare --clean (default startup mode) as users run it
"""RED-first regression for RS-127 (per-fire copies in autocmd apply).

Every autocmd fire copied the file name 3-4 times and, for every matched
pattern, translated and `snprintf`-formatted `<event> Autocommands for "<pat>"`
into a freshly allocated string for the execution stack, although only errors,
`:verbose` and `expand('<stack>')`/`<sfile>` read it.

1. Parity: `<afile>`, `<amatch>`, `<stack>`, `v:throwpoint` and an error raised
   inside an autocmd read the same as official nvim.
2. Copies: `RVI_AUTOCMD_FIRE_STATS` counts file-name copies and estack-name
   builds. Each extra fire of a User autocmd may make at most one copy (one
   shared allocation holding every name, `<afile>` and `<amatch>` included;
   expanding `<afile>` replaces the global, not the bytes) and no name build
   (originally 4 copies, 1 name build).
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env  # noqa: E402
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

N = 200
MAX_COPIES = 1

DRIVER = r"""
let g:out = []
let g:count = 0
augroup RS127
  autocmd!
  autocmd User RS127 call add(g:out, [expand('<afile>'), expand('<amatch>'), substitute(expand('<stack>'), '\[\d\+\]', '', 'g')])
  autocmd User RS127E try | throw 'boom' | catch | call add(g:out, substitute(v:throwpoint, '.*\.\.', '', '')) | endtry
  autocmd User RS127F call foo#doesnotexist()
  autocmd BufEnter *.txt call add(g:out, [fnamemodify(expand('<afile>'), ':t'), fnamemodify(expand('<amatch>'), ':t'), substitute(expand('<stack>'), '^.*\.\.', '', '')])
  autocmd User RS127N let g:count += 1
  " Deleting the running autocmd must not free the name <stack> reads.
  autocmd User RS127O ++once call add(g:out, substitute(expand('<stack>'), '^.*\.\.', '', ''))
  autocmd User RS127D autocmd! RS127 User RS127D | call add(g:out, substitute(expand('<stack>'), '^.*\.\.', '', ''))
augroup END
execute 'edit' fnameescape($RS127_DIR . '/a.txt')
doautocmd User RS127
doautocmd User RS127E
try
  doautocmd User RS127F
catch
  call add(g:out, [substitute(v:exception, '^Vim(call):', '', ''), substitute(v:throwpoint, '.*\.\.', '', '')])
endtry
doautocmd BufEnter
doautocmd User RS127O
doautocmd User RS127O
doautocmd User RS127D
doautocmd User RS127D
for i in range(str2nr($RS127_N))
  doautocmd User RS127N
endfor
call add(g:out, g:count)
call writefile([json_encode(g:out)], $RS127_OUT)
qa!
"""


def run(binary: str, env: dict[str, str], td: Path, tag: str, n: int) -> tuple[list, dict]:
    out = td / f"{tag}.out"
    stats = td / f"{tag}.stats"
    env = dict(env, RS127_DIR=str(td), RS127_N=str(n), RS127_OUT=str(out), RVI_AUTOCMD_FIRE_STATS=str(stats))
    proc = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-S", str(td / "driver.vim")],
                          env=env, capture_output=True, text=True, timeout=60)
    if not out.exists():
        raise RuntimeError(f"{tag}: rc={proc.returncode}\n{proc.stderr}")
    counts = json.loads(stats.read_text()) if stats.exists() else {}
    return json.loads(out.read_text()), counts


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    oracle = os.environ.get("ORACLE_NVIM") or shutil.which("nvim", path="/opt/homebrew/bin:/usr/local/bin:/usr/bin")
    failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="rs127-") as tmp:
        td = Path(tmp).resolve()
        (td / "driver.vim").write_text(DRIVER, encoding="utf-8")
        (td / "a.txt").write_text("x\n", encoding="utf-8")
        env = editor_env(binary, VIMRUNTIME=str(merged_runtime(td)))
        got, few = run(binary, env, td, "few", N)
        _, many = run(binary, env, td, "many", 2 * N)
        if not few or not many:
            failures.append("RVI_AUTOCMD_FIRE_STATS was not written")
        else:
            fires = many["fires"] - few["fires"]
            copies = (many["copies"] - few["copies"]) / fires
            names = (many["names"] - few["names"]) / fires
            print(f"per autocmd fire: {copies:.2f} file-name copies, {names:.2f} estack-name builds ({fires} fires)")
            if copies > MAX_COPIES:
                failures.append(f"{copies:.2f} file-name copies per fire (want <= {MAX_COPIES})")
            if names > 0:
                failures.append(f"{names:.2f} estack-name builds per fire (want 0)")
        if oracle:
            o_env = editor_env(oracle)
            want, _ = run(oracle, o_env, td, "nvim", N)
            if got != want:
                failures.append(f"autocmd names differ from nvim:\n  rvi  {got}\n  nvim {want}")
        else:
            print("SKIP parity: official nvim not found")
    for failure in failures:
        print("FAIL:", failure)
    if failures:
        return 1
    print("PASS: autocmd_fire_copies_regression")
    return 0


if __name__ == "__main__":
    sys.exit(main())

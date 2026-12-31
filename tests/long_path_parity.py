"""File names longer than the system's PATH_MAX are handled as nvim 0.12.6 handles them (#178).

nvim's MAXPATHL is 4096 also on macOS, where PATH_MAX is 1024. Three copies of the constant in
rvim were 1024 there, so `:edit` of a name of 1024..4095 bytes was refused as "Illegal file name"
and the buffer was not made 'readonly'; ShaDa and `:runtime` used the same limit.

Usage: long_path_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

PROBE = r"""
set noswapfile shortmess-=F
let s:out = []
function! s:try(command) abort
  let result = ''
  try
    let result = execute(a:command)
  catch
    let result = v:exception
  endtry
  return substitute(result, "\n", '|', 'g')
endfunction
for s:name in ['z', 'nodir/z', './z']
  for s:length in [200, 300, 1000, 1023, 1024, 1100, 2000, 4095, 4096, 5000]
    silent! %bwipeout!
    let s:path = s:name . repeat('z', s:length - len(s:name))
    let s:edit = s:try('edit ' . s:path)
    call add(s:out, join([s:name, s:length, s:edit, &readonly, len(bufname()), s:try('write'), s:try('source ' . s:path),
          \ s:try('runtime ' . s:path), s:try('rshada ' . s:path), s:try('wshada ' . s:path)], ' ~ '))
  endfor
endfor
call writefile(s:out, 'out')
qa!
"""


def probe(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="long-path-") as raw:
        directory = Path(raw)
        (directory / "probe.vim").write_text(PROBE)
        run = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-S", "probe.vim"],
            env=editor_env(binary), cwd=directory, stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
        )
        out = directory / "out"
        if not out.exists():
            raise SystemExit(f"{binary}: no result, exit {run.returncode}: {run.stderr.decode(errors='replace')[-800:]}")
        return out.read_text().splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    actual = probe(binary)
    failures = [f"{line[:9]}: refused" for line in actual if line.startswith("z ~ 1100 ") and "Illegal file name" in line]
    if ORACLE.is_file():
        failures += [
            f"got  {got.replace('z' * 20, '')[:600]}\n     nvim {want.replace('z' * 20, '')[:600]}"
            for got, want in zip(actual, probe(ORACLE), strict=True)
            if got != want
        ]
    for failure in failures:
        print(f"FAIL {failure}")
    if not failures:
        print(f"long_path_parity: {len(actual)} names match nvim 0.12.6")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())

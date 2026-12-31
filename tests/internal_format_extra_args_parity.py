#!/usr/bin/env python3
"""Internal error messages ignore surplus format arguments, as C's va_list vim_snprintf() does.

Regression: internal messages are formatted through the Vimscript printf() engine with a typed
argument array. When a message's format consumes fewer arguments than it is given (nvim's own
`e_invalid_value_for_blob_nr` reads "0xllX", with no conversion), the engine reported
`E767: Too many arguments to printf()` instead of the real error. nvim 0.12.6 shows
`E1239: Invalid value for blob: 0xllX`. Only Vimscript printf() may raise E767.

Usage: internal_format_extra_args_parity.py [rvi-binary ...]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let s:out = []
let s:cases = [
      \ 'let b = 0z0102 | let b[0] = 300',
      \ 'let b = 0z0102 | let b[1] = -1',
      \ 'let b = 0z00 | call add(b, 256)',
      \ 'let b = 0z00 | call insert(b, -1)',
      \ 'let b = 0z00 | call insert(b, 999, 0)',
      \ 'echo printf("%d", 1, 2)',
      \ 'echo printf("x", 1)',
      \ 'echo printf("%s %s", 1)',
      \ 'echo printf("%d", 7)',
      \ 'call setline(1, 0z00)',
      \ 'buffer 1 2',
      \ 'set ts=0',
      \ ]
for s:c in s:cases
  try
    redir => s:got
    silent exe s:c
    redir END
    call add(s:out, s:c . ' => ok ' . trim(s:got))
  catch
    redir END
    call add(s:out, s:c . ' => ' . v:exception)
  endtry
endfor
call add(s:out, 'done')
call writefile(s:out, $PROBE_OUT)
qa!
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "probe.vim"
        probe.write_text(PROBE, encoding="utf-8")
        out = Path(tmp) / "out"
        env = dict(os.environ, PROBE_OUT=str(out), XDG_STATE_HOME=str(Path(tmp) / "state"))
        env.pop("VIMRUNTIME", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-n", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=60, cwd=tmp,
                              stdin=subprocess.DEVNULL)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8", errors="replace").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("internal_format_extra_args_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    binaries = [Path(a).resolve() for a in sys.argv[1:]] or [default_binary()]
    want = run(ORACLE, None) if ORACLE.is_file() else None
    status = 0
    for rvi in binaries:
        got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
        if not got or got[-1] != "done" or any("E767" in line for line in got[:5]):
            print(f"internal_format_extra_args_parity: FAIL ({rvi})\n  " + "\n  ".join(got))
            status = 1
        elif want is None:
            print(f"internal_format_extra_args_parity: ok ({rvi}; no v0.12.6 oracle; no E767 on internal messages)")
        elif want != got:
            diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
            print(f"internal_format_extra_args_parity: FAIL ({rvi}; {len(diff)} differ)\n" + "\n".join(diff[:10]))
            status = 1
        else:
            print(f"internal_format_extra_args_parity: ok ({rvi}; {len(got)} checks match nvim 0.12.6)")
    return status


if __name__ == "__main__":
    sys.exit(main())

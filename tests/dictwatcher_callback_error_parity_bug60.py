#!/usr/bin/env python3
"""Regression & parity test for P0 Bug #60:
dictwatcheradd callbacks and compiled userfunc_vm `:call` statements raising errors
(e.g., accessing missing `a:z.old` on new-key `extend(d, {'c': [1, 2]}, 'force')`)
must never SIGSEGV on NULL `ExCommand.stack` and must match nvim-0.12.6 parity.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CAND = ROOT / "build" / "reovim-verify" / "bin" / "nvim"
DEFAULT_BASE = pinned_nvim()

LUA_CASES: list[tuple[str, str]] = [
    (
        "dictwatcher_extend_new_key_missing_old_in_try",
        r"""
vim.cmd([[
  let g:log = []
  function! W(d, k, z)
    call add(g:log, a:z.old)
  endfunction
  let g:d = {'a': 1}
  call dictwatcheradd(g:d, '*', 'W')
  try
    call extend(g:d, {'c': [1, 2]}, 'force')
  catch
    call add(g:log, 'caught:' . v:exception)
  endtry
]])
io.write(vim.fn.string(vim.g.d) .. '|' .. vim.fn.string(vim.g.log) .. '\n')
""",
    ),
    (
        "dictwatcher_let_new_key_missing_old_silent",
        r"""
vim.cmd([[
  let g:log = []
  function! W(d, k, z)
    call add(g:log, a:z.old)
  endfunction
  let g:d = {'a': 1}
  call dictwatcheradd(g:d, '*', 'W')
  silent! let g:d.c = 42
]])
io.write(vim.fn.string(vim.g.d) .. '|' .. vim.fn.string(vim.g.log) .. '\n')
""",
    ),
    (
        "compiled_userfunc_call_error_direct_and_finally",
        r"""
vim.cmd([[
  let g:log = []
  function! DirectErr(z)
    call add(g:log, a:z.old)
  endfunction
  function! TryFinallyErr(z)
    try
      call add(g:log, a:z.old)
    finally
      call add(g:log, 'fin')
    endtry
  endfunction
  try
    call DirectErr({})
  catch
    call add(g:log, 'c1')
  endtry
  try
    call TryFinallyErr({})
  catch
    call add(g:log, 'c2')
  endtry
]])
io.write(vim.fn.string(vim.g.log) .. '\n')
""",
    ),
    (
        "dictwatcher_self_remove_and_error",
        r"""
vim.cmd([[
  let g:log = []
  function! SelfRem(d, k, z)
    call dictwatcherdel(a:d, '*', 'SelfRem')
    call add(g:log, a:z.old)
  endfunction
  let g:d = {'a': 1}
  call dictwatcheradd(g:d, '*', 'SelfRem')
  try
    let g:d.b = 2
  catch
    call add(g:log, 'caught')
  endtry
  let g:d.c = 3
]])
io.write(vim.fn.string(vim.g.d) .. '|' .. vim.fn.string(vim.g.log) .. '\n')
""",
    ),
    (
        "dictwatcher_add_overwrite_remove_normal",
        r"""
vim.cmd([[
  let g:events = []
  function! Rec(d, k, z)
    call add(g:events, [a:k, has_key(a:z, 'old') ? a:z.old : -1, has_key(a:z, 'new') ? a:z.new : -1])
  endfunction
  let g:d = {'a': 1}
  call dictwatcheradd(g:d, '*', 'Rec')
  call extend(g:d, {'a': 2, 'b': 3}, 'force')
  call remove(g:d, 'a')
]])
io.write(vim.fn.string(vim.g.events) .. '\n')
""",
    ),
]


def run_lua(bin_path: Path, code: str, is_cand: bool) -> tuple[int, str, str]:
    env = editor_env(bin_path)
    if is_cand:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(bin_path), "--headless", "--clean", "-i", "NONE", "-u", "NONE", "-l", "-"],
        input=code,
        capture_output=True,
        text=True,
        timeout=15,
        env=env,
    )
    return proc.returncode, proc.stdout.strip(), proc.stderr.strip()


def resolve_baseline() -> Path | None:
    env_base = os.environ.get("NVIM_BASELINE_BIN")
    if env_base:
        p = Path(env_base)
        return p if p.exists() else None
    for candidate in (DEFAULT_BASE,):
        if candidate.exists():
            return candidate
    return None


def main() -> int:
    cand_arg = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("RVIM_BIN", str(DEFAULT_CAND))
    cand = Path(cand_arg)
    if not cand.exists():
        print(f"FAIL: candidate binary missing: {cand}", file=sys.stderr)
        return 1
    base = resolve_baseline()
    failures: list[str] = []
    for label, code in LUA_CASES:
        c_rc, c_out, c_err = run_lua(cand, code, is_cand=True)
        if c_rc != 0:
            failures.append(f"{label}: cand rc={c_rc} out={c_out!r} err={c_err!r}")
            continue
        if base is not None:
            b_rc, b_out, b_err = run_lua(base, code, is_cand=False)
            if b_rc != 0 or c_out != b_out:
                failures.append(
                    f"{label}: mismatch cand=({c_rc},{c_out!r}) base=({b_rc},{b_out!r},{b_err!r})"
                )
    if failures:
        print("FAIL dictwatcher_callback_error_parity_bug60:")
        for item in failures:
            print(f"  - {item}")
        return 1
    mode = f"vs {base}" if base is not None else "self-checked"
    print(f"PASS dictwatcher_callback_error_parity_bug60 ({len(LUA_CASES)} cases {mode})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

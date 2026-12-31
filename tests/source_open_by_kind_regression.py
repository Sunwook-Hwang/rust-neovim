#!/usr/bin/env python3
# mode: engine-independent core path; bare --clean (default startup mode) as users run it
"""Match Neovim's source stream lifetime, events and errors.

The source stream stays open while Lua runs for `:source`, `:runtime` and startup
plugins. The error probe also covers Vimscript sources and SourceCmd overrides.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env  # noqa: E402
from defaults_harness import merged_runtime, resolve_binary  # noqa: E402

# Counts descriptors that resolve to this file (macOS F_GETPATH, Linux /proc/self/fd).
PROBE = r"""
local me = vim.uv.fs_realpath(debug.getinfo(1, 'S').source:sub(2))
local held = 0
if vim.fn.has('mac') == 1 then
  local ffi = require('ffi')
  pcall(ffi.cdef, 'int fcntl(int, int, ...);')
  local buf = ffi.new('char[1024]')
  for fd = 0, 1023 do
    if ffi.C.fcntl(fd, 50, buf) == 0 and vim.uv.fs_realpath(ffi.string(buf)) == me then
      held = held + 1
    end
  end
else
  for name in vim.fs.dir('/proc/self/fd') do
    local target = vim.uv.fs_readlink('/proc/self/fd/' .. name)
    if target and vim.uv.fs_realpath(target) == me then held = held + 1 end
  end
end
vim.g.rs185_held = (vim.g.rs185_held or 0) + held
vim.g.rs185_runs = (vim.g.rs185_runs or 0) + 1
"""

HELD = r"""
execute 'source' fnameescape($DIR .. '/probe.lua')
runtime probe_rt.lua
call writefile([g:rs185_runs . ' ' . g:rs185_held], $OUT)
qa!
"""

PARITY = r"""
let g:log = []
augroup rs185
  autocmd SourcePre * call add(g:log, 'pre ' . fnamemodify(expand('<afile>'), ':t'))
  autocmd SourcePost * call add(g:log, 'post ' . fnamemodify(expand('<afile>'), ':t'))
  autocmd SourceCmd */cmd.lua call add(g:log, 'cmd ' . fnamemodify(expand('<afile>'), ':t'))
augroup END
for f in ['ok.lua', 'ok.vim', 'ok.lua', 'missing.lua', 'missing.vim', 'noread.lua', 'noread.vim', 'cmd.lua', 'err.lua']
  try
    execute 'source' fnameescape($DIR .. '/' . f)
  catch
    let msg = substitute(v:exception, '\V' . escape($DIR, '\'), '<dir>', 'g')
    call add(g:log, f . ' ' . substitute(msg, 'rs185-[^/]*', 'rs185-X', 'g'))
  endtry
endfor
call add(g:log, 'g ' . get(g:, 'lua_runs', 0) . ' ' . get(g:, 'vim_runs', 0))
call writefile(g:log, $OUT)
qa!
"""


def fixture(tmp: Path) -> None:
    (tmp / "probe.lua").write_text(PROBE)
    (tmp / "rt").mkdir()
    (tmp / "rt" / "probe_rt.lua").write_text(PROBE)
    (tmp / "rt" / "plugin").mkdir()
    (tmp / "rt" / "plugin" / "probe_plugin.lua").write_text(PROBE)
    (tmp / "ok.lua").write_text("vim.g.lua_runs = (vim.g.lua_runs or 0) + 1\n")
    (tmp / "ok.vim").write_text("let g:vim_runs = get(g:, 'vim_runs', 0) + 1\n")
    (tmp / "cmd.lua").write_text("vim.g.cmd_ran = 1\n")
    (tmp / "err.lua").write_text("error('rs185 boom')\n")
    for name in ("noread.lua", "noread.vim"):
        (tmp / name).write_text("let g:x = 1\n")
        (tmp / name).chmod(0)


def run(binary: str, script: str, env: dict[str, str], args: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="rs185-") as tmp:
        tmp_path = Path(tmp).resolve()
        fixture(tmp_path)
        src = tmp_path / "script.vim"
        out = tmp_path / "out.txt"
        src.write_text(script)
        run_env = dict(env, OUT=str(out), DIR=str(tmp_path))
        argv = [binary, *args, "--headless", "-i", "NONE",
                "--cmd", f"set rtp^={tmp_path}/rt", "-S", str(src)]
        subprocess.run(argv, env=run_env, timeout=60, check=False,
                       stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return out.read_text().splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    runtime_dir = tempfile.TemporaryDirectory(prefix="rs185-rt-")
    env = editor_env(binary, VIMRUNTIME=str(merged_runtime(Path(runtime_dir.name))))
    failures: list[str] = []

    reference = str(ORACLE.resolve()) if ORACLE.is_file() else None
    ref_env = editor_env(reference)
    # `-u NORC` keeps plugin loading on, so startup plugins are covered too.
    held = run(binary, HELD, env, ["-u", "NORC"])
    expected_held = run(reference, HELD, ref_env, ["-u", "NORC"]) if reference else ["3 3"]
    if expected_held != ["3 3"] or held != expected_held:
        failures.append(f"runs/held descriptors for sourced .lua: rvim={held}, 0.12.6={expected_held}")

    parity = run(binary, PARITY, env, ["--clean"])
    if reference:
        expected = run(reference, PARITY, ref_env, ["--clean"])
        if parity != expected:
            failures.append(f"parity :source\n  rvi:  {parity}\n  nvim: {expected}")
    elif not any(line.startswith("g 2 1") for line in parity):
        failures.append(f"parity probe: {parity}")

    if failures:
        print("FAIL source_open_by_kind_regression")
        for f in failures:
            print(" -", f)
        return 1
    print("PASS source_open_by_kind_regression")
    return 0


if __name__ == "__main__":
    sys.exit(main())

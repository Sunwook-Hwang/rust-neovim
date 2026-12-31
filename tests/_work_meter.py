"""Work a running editor did, as retired instructions: the same number on a busy and on an idle machine.

A wall-clock bound fails when the machine is loaded, so cost tests count instructions of the editor's
process instead. Only macOS reports them per process without privileges; elsewhere `available()` is
false and a cost check says SKIP.
"""
# make-test: skip import-only helper of the cost tests
from __future__ import annotations

import sys
from collections.abc import Callable
from pathlib import Path
from statistics import median_low
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent / "benchmarks" / "perf-v3"))


def available() -> bool:
    return sys.platform == "darwin"


def retired(pid: int) -> int:
    import rusage

    return int(rusage.read(pid)["instructions"])


def lua_work(binary: str | Path, env: dict[str, str], setup: str, step: str, ui: int = 0) -> tuple[int, Any]:
    """Instructions a new editor retires for the Lua chunk `step` after `setup` (0 when not `available()`), and what `step` returns.

    With `ui`, a screen of that many columns is attached first.
    """
    from grid_ascii_runs_regression import Session

    session = Session(str(binary), env)
    try:
        if ui:
            session.request("nvim_ui_attach", [ui, 60, {"ext_linegrid": True, "rgb": True}], 120)
        session.request("nvim_exec_lua", [setup, []], 120)
        before = retired(session.proc.pid) if available() else 0
        result = session.request("nvim_exec_lua", [step, []], 120)
        return (retired(session.proc.pid) if available() else 0) - before, result
    finally:
        session.close()


def usual_work(run: Callable[[], int], runs: int) -> int:
    """The middle count of `runs` runs, for a limit within a few percent of the count.

    A Lua table finds a key after one step or after two or three, and which it is changes with the run and
    with the build: 20 to 50 instructions a call. The least of a few runs is a rare one by chance; the
    middle one is within 0.2 % each time. The limit must be over the longer way.
    """
    return median_low(run() for _ in range(runs))


# Defines the global Lua function `work()` in a probe script: millions of instructions this editor has
# retired so far. Off macOS it is always 0, so a caller must test `available()` before it judges a number.
LUA_WORK = r"""
do
  local ffi, count = require('ffi'), function() return 0 end
  if jit.os == 'OSX' then
    ffi.cdef('int proc_pid_rusage(int pid, int flavor, void *buffer);')
    local pid, info = vim.uv.os_getpid(), ffi.new('uint64_t[64]')
    count = function()
      assert(ffi.C.proc_pid_rusage(pid, 4, info) == 0)
      return tonumber(info[31]) / 1e6 -- rusage_info_v4.ri_instructions
    end
  end
  function _G.work() return count() end
end
"""

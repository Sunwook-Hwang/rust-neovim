#!/usr/bin/env python3
"""Regression & parity test for P0 Bug #59:
jobpid(), jobstop(), jobresize(), jobwait(), chansend(), chanclose(), and GC channel
marking must all query the live ChannelTable (`channel::find` / `channel::for_each`)
instead of the retired legacy `hosts::channels` Map.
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
        "jobpid_jobstop_jobwait_live_job",
        r"""
local jid = vim.fn.jobstart({ '/bin/sleep', '30' })
assert(jid > 0, 'jobstart failed: ' .. tostring(jid))
local ok_pid, pid = pcall(vim.fn.jobpid, jid)
local ok_stop, stopped = pcall(vim.fn.jobstop, jid)
local waited = vim.fn.jobwait({ jid }, 3000)
io.write(string.format(
  'ok_pid=%s pid_pos=%s ok_stop=%s stopped=%s waited_done=%s\n',
  tostring(ok_pid),
  tostring(ok_pid and type(pid) == 'number' and pid > 0),
  tostring(ok_stop),
  tostring(stopped),
  tostring(waited[1] ~= -1 and waited[1] ~= -2)
))
""",
    ),
    (
        "jobresize_non_pty_and_pty",
        r"""
local jid_pipe = vim.fn.jobstart({ '/bin/sleep', '30' })
local ok_pipe, err_pipe = pcall(vim.fn.jobresize, jid_pipe, 80, 24)
vim.fn.jobstop(jid_pipe)
vim.fn.jobwait({ jid_pipe }, 2000)

local pty_exited, pty_ready = false, false
local jid_pty = vim.fn.jobstart({ '/bin/sh', '-c', 'echo ready; exec /bin/sleep 30' }, {
  pty = true, width = 80, height = 24,
  on_stdout = function(_, data)
    if table.concat(data):find('ready', 1, true) then pty_ready = true end
  end,
  on_exit = function() pty_exited = true end,
})
-- Stop only once the child runs in its own pty session: a jobstop that lands
-- before the child's setsid() can SIGHUP the editor's own process group
-- (nvim 0.12.6 on macOS dies or blocks in jobwait that way).
vim.wait(5000, function() return pty_ready end, 10)
local ok_pty, res_pty = pcall(vim.fn.jobresize, jid_pty, 100, 40)
vim.fn.jobstop(jid_pty)
vim.wait(2000, function() return pty_exited end, 10)

local is_e904 = (not ok_pipe) and tostring(err_pipe):find('E904', 1, true) ~= nil
io.write(string.format(
  'pipe_e904=%s pty_ok=%s pty_res=%s\n',
  tostring(is_e904),
  tostring(ok_pty),
  tostring(res_pty)
))
""",
    ),
    (
        "chansend_chanclose_jobwait_cat",
        r"""
local chunks = {}
local jid = vim.fn.jobstart({ '/bin/cat' }, {
  on_stdout = function(_, data)
    for _, line in ipairs(data) do
      if line ~= '' then
        table.insert(chunks, line)
      end
    end
  end,
})
assert(jid > 0, 'cat jobstart failed')
local sent = vim.fn.chansend(jid, 'bug59-ping\n')
local closed = vim.fn.chanclose(jid, 'stdin')
local waited = vim.fn.jobwait({ jid }, 3000)
io.write(string.format(
  'sent_ok=%s closed=%s exit=%s out=%s\n',
  tostring(sent > 0),
  tostring(closed),
  tostring(waited[1]),
  table.concat(chunks, ',')
))
""",
    ),
    (
        "invalid_channel_id_errors",
        r"""
local ok_pid, err_pid = pcall(vim.fn.jobpid, 999999)
local ok_rsz, err_rsz = pcall(vim.fn.jobresize, 999999, 80, 24)
local ok_stp, res_stp = pcall(vim.fn.jobstop, 999999)
io.write(string.format(
  'pid_e900=%s rsz_e900=%s stp_ok=%s stp_res=%s\n',
  tostring((not ok_pid) and tostring(err_pid):find('E900', 1, true) ~= nil),
  tostring((not ok_rsz) and tostring(err_rsz):find('E900', 1, true) ~= nil),
  tostring(ok_stp),
  tostring(res_stp)
))
""",
    ),
    (
        "gc_marks_live_channel_callbacks",
        r"""
vim.cmd([[
  let g:bug59_exited = 0
  function! Bug59OnExit(id, code, ev) dict
    let g:bug59_exited = self.marker
  endfunction
  let s:cb = {'marker': 77}
  let s:cb.cycle = s:cb
  let g:bug59_jid = jobstart(['/bin/cat'], {'on_exit': function('Bug59OnExit', [], s:cb)})
  unlet s:cb
  call garbagecollect(1)
  call chanclose(g:bug59_jid, 'stdin')
  call jobwait([g:bug59_jid], 3000)
]])
io.write('gc_exit=' .. tostring(vim.g.bug59_exited) .. '\n')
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
        timeout=30,  # case-internal jobwait budgets sum to ~8 s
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
    expected_exact = {
        "jobpid_jobstop_jobwait_live_job": "ok_pid=true pid_pos=true ok_stop=true stopped=1 waited_done=true",
        "jobresize_non_pty_and_pty": "pipe_e904=true pty_ok=true pty_res=1",
        "chansend_chanclose_jobwait_cat": "sent_ok=true closed=1 exit=0 out=bug59-ping",
        "invalid_channel_id_errors": "pid_e900=true rsz_e900=true stp_ok=true stp_res=0",
        "gc_marks_live_channel_callbacks": "gc_exit=77",
    }
    for label, code in LUA_CASES:
        c_rc, c_out, c_err = run_lua(cand, code, is_cand=True)
        if c_rc != 0:
            failures.append(f"{label}: cand rc={c_rc} out={c_out!r} err={c_err!r}")
            continue
        if c_out != expected_exact[label]:
            failures.append(f"{label}: cand={c_out!r} expected={expected_exact[label]!r}")
            continue
        if base is not None:
            b_rc, b_out, b_err = run_lua(base, code, is_cand=False)
            if b_rc != 0 or c_out != b_out:
                failures.append(
                    f"{label}: mismatch cand=({c_rc},{c_out!r}) base=({b_rc},{b_out!r},{b_err!r})"
                )
    if failures:
        print("FAIL job_channel_table_parity_bug59:")
        for item in failures:
            print(f"  - {item}")
        return 1
    mode = f"vs {base}" if base is not None else "self-checked"
    print(f"PASS job_channel_table_parity_bug59 ({len(LUA_CASES)} cases {mode})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

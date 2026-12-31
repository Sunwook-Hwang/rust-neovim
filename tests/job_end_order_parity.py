#!/usr/bin/env python3
"""The order at the end of a job and of a channel equals nvim's.

Read data comes before the last empty list of its stream, and both come before on_exit. That holds when the
process ends before its pipes, for more output than one buffer holds, when the callback waits for the job or
closes the channel it runs for, when a channel is closed twice, and when the editor exits with a job running.

A terminal job that is stopped right after its start is not compared: nvim, as rvim without rvim-pty-helper,
can close the terminal before the child has it, and then the job ends two seconds later. With the helper it
always ends at once.

Usage: job_end_order_parity.py <candidate> [case ...]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

# `log` has what happened, with the consecutive chunks of one stream joined. stdout and stderr are two
# pipes without an order between them, so each has a log of its own and both end with the exit.
PRELUDE = r"""
local logs = { stdout = {}, stderr = {} }
local exits = 0
local function add(name, entry)
  local log = logs[name]
  local last = log[#log]
  if type(entry) == 'string' and type(last) == 'string' and entry:sub(1, 5) == 'data:'
    and last:sub(1, 5) == 'data:' then
    log[#log] = last .. entry:sub(6)
  else
    log[#log + 1] = entry
  end
end
local function output(_, data, name)
  if #data == 1 and data[1] == '' then
    add(name, 'end')
  else
    add(name, 'data:' .. table.concat(data, '|'))
  end
end
local function on_exit(_, code)
  exits = exits + 1
  add('stdout', 'exit' .. code)
  add('stderr', 'exit' .. code)
end
local function wait_exit() return vim.wait(8000, function() return exits > 0 end, 5) end
local function text(value) return (vim.inspect(value):gsub('%s+', ' ')) end
local function report(...)
  local parts = { text(logs.stdout), text(logs.stderr), 'exits=' .. exits }
  for _, value in ipairs({ ... }) do parts[#parts + 1] = text(value) end
  io.write(table.concat(parts, ' ') .. '\n')
end
-- The error without the place it was raised at.
local function try(f, ...)
  local ok, result = pcall(f, ...)
  return ok, ok and result or (tostring(result):gsub('^.-(E%d+:)', '%1'))
end
"""

CASES: dict[str, str] = {
    "output_end_exit": r"""
vim.fn.jobstart({ '/bin/sh', '-c', 'printf "a\nb"; printf "e\n" >&2; exit 3' },
  { on_stdout = output, on_stderr = output, on_exit = on_exit })
report(wait_exit())
""",
    "no_output": r"""
vim.fn.jobstart({ '/usr/bin/true' }, { on_stdout = output, on_stderr = output, on_exit = on_exit })
report(wait_exit())
""",
    "more_than_a_buffer": r"""
vim.fn.jobstart({ '/bin/sh', '-c', 'head -c 300000 /dev/zero | tr "\\0" x' },
  { on_stdout = output, on_exit = on_exit })
wait_exit()
local data = logs.stdout[1]
logs.stdout[1] = #data
report(data:sub(6):find('[^x]') == nil)
""",
    "buffered": r"""
local job = { stdout_buffered = true, stderr_buffered = true, on_exit = on_exit }
job.on_stdout, job.on_stderr = output, output
vim.fn.jobstart({ '/bin/sh', '-c', 'echo one; echo two; echo err >&2' }, job)
report(wait_exit())
""",
    "process_ends_before_its_pipes": r"""
vim.fn.jobstart({ '/bin/sh', '-c', '(sleep 2; echo late) & echo early' },
  { on_stdout = output, on_exit = on_exit })
local start = vim.uv.now()
wait_exit()
local soon = vim.uv.now() - start < 1500
vim.wait(100)
report(soon)
""",
    "jobwait_in_its_own_callback": r"""
local waited
vim.fn.jobstart({ '/bin/sh', '-c', 'echo x; exit 4' }, {
  on_stdout = function(id, data, name)
    output(id, data, name)
    if not waited then waited = vim.fn.jobwait({ id }, 5000) end
  end,
  on_exit = on_exit,
})
wait_exit()
report(waited)
""",
    "stdin_closed_in_its_own_callback": r"""
local closed = {}
local id = vim.fn.jobstart({ '/bin/cat' }, {
  on_stdout = function(id, data, name)
    output(id, data, name)
    if #closed == 0 then
      closed[1] = { try(vim.fn.chanclose, id, 'stdin') }
      closed[2] = { try(vim.fn.chanclose, id, 'stdin') }
      closed[3] = { try(vim.fn.chansend, id, 'late') }
    end
  end,
  on_exit = on_exit,
})
local sent = vim.fn.chansend(id, 'ping\n')
wait_exit()
report(sent, closed)
""",
    "stdout_closed_in_its_own_callback": r"""
local closed = {}
local id = vim.fn.jobstart({ '/bin/cat' }, {
  on_stdout = function(id, data, name)
    output(id, data, name)
    if #closed == 0 then
      closed[1] = { try(vim.fn.chanclose, id, 'stdout') }
      closed[2] = { try(vim.fn.chanclose, id, 'stdout') }
      closed[3] = { try(vim.fn.chanclose, id, 'stdin') }
    end
  end,
  on_exit = on_exit,
})
vim.fn.chansend(id, 'ping\n')
wait_exit()
report(closed)
""",
    "channel_used_in_and_after_on_exit": r"""
local inside = {}
local id = vim.fn.jobstart({ '/bin/cat' }, {
  on_stdout = output,
  on_exit = function(id, code)
    on_exit(id, code)
    inside[1] = { try(vim.fn.chanclose, id, 'stdin') }
    inside[2] = { try(vim.fn.chansend, id, 'late') }
    inside[3] = vim.fn.jobwait({ id }, 0)
    inside[4] = { try(vim.fn.jobpid, id) }
  end,
})
local both = { try(vim.fn.chanclose, id) }
wait_exit()
vim.wait(50)
report(both[1], #inside, inside[1], inside[2], inside[3], inside[4][1],
  { try(vim.fn.chanclose, id) }, { try(vim.fn.chansend, id, 'x') }, vim.fn.jobwait({ id }, 0))
""",
    "rpc_channel_closes_itself": r"""
local address = vim.fn.serverstart()
_G.id = vim.fn.sockconnect('pipe', address, { rpc = true })
local before = vim.rpcrequest(id, 'nvim_eval', '1+1')
local during = { pcall(vim.rpcrequest, id, 'nvim_exec_lua', 'return vim.fn.chanclose(_G.id)', {}) }
local after = { try(vim.fn.chanclose, id) }
vim.wait(50)
report(before, during[1], after, { try(vim.fn.chanclose, id) })
""",
    # The editor ends the job itself. The exit callback must not come after VimLeave.
    "exit_with_a_running_job": r"""
vim.fn.jobstart({ '/bin/cat' }, { on_stdout = output, on_exit = function() io.write('on_exit ') end })
vim.api.nvim_create_autocmd('VimLeave', { callback = function() io.write('VimLeave ') end })
vim.cmd('cquit 7')
""",
    "status_and_pid_after_the_end": r"""
local id = vim.fn.jobstart({ '/bin/sh', '-c', 'exit 7' }, { on_stdout = output, on_exit = on_exit })
local pid = vim.fn.jobpid(id)
local first, second = vim.fn.jobwait({ id }, 8000), vim.fn.jobwait({ id }, 0)
wait_exit()
report(pid > 1, first, second, { try(vim.fn.jobpid, id) })
""",
    "wait_that_runs_out": r"""
local id = vim.fn.jobstart({ '/bin/sleep', '30' }, { on_exit = on_exit })
local running, shorter = vim.fn.jobwait({ id }, 0), vim.fn.jobwait({ id, 9999 }, 50)
local stopped, again = vim.fn.jobstop(id), vim.fn.jobstop(id)
local ended = vim.fn.jobwait({ id }, 8000)
wait_exit()
report(running, shorter, stopped, again, ended, vim.fn.jobwait({ id }, 0))
""",
    "stop_in_the_callback_of_the_output": r"""
vim.fn.jobstart({ '/bin/sh', '-c', 'echo a; exec sleep 30' }, { on_stdout = function(id, data, name)
  output(id, data, name)
  if data[1] == 'a' then add('stdout', 'stop' .. vim.fn.jobstop(id)) end
end, on_exit = on_exit })
report(wait_exit())
""",
    "pty_resize_and_info": r"""
local id = vim.fn.jobstart({ '/bin/sh', '-c', 'read x; stty size; exit 4' },
  { pty = true, width = 33, height = 9, on_stdout = function(_, data) add('stdout', 'data:' .. table.concat(data)) end,
    on_exit = on_exit })
local info = vim.api.nvim_get_chan_info(id)
local resized = vim.fn.jobresize(id, 41, 12)
vim.fn.chansend(id, 'go\n')
wait_exit()
local joined = table.concat(vim.tbl_filter(function(e) return type(e) == 'string' end, logs.stdout))
io.write(text({ joined:find('12 41', 1, true) ~= nil, joined:find('exit4', 1, true) ~= nil, resized,
  info.argv, info.pty:sub(1, 5), info.stream, { try(vim.fn.jobresize, id, 1, 1) } }) .. '\n')
""",
    "resize_without_a_terminal": r"""
local id = vim.fn.jobstart({ '/bin/cat' }, { on_exit = on_exit })
local info = vim.api.nvim_get_chan_info(id)
local resized = { try(vim.fn.jobresize, id, 10, 10) }
vim.fn.chanclose(id, 'stdin')
report(wait_exit(), resized, info.argv, info.pty == nil)
""",
    "pty_that_is_stopped": r"""
local id = vim.fn.jobstart({ '/bin/sleep', '30' }, { pty = true, on_exit = on_exit })
vim.uv.sleep(100)
local stopped = vim.fn.jobstop(id)
report(stopped, wait_exit(), vim.fn.jobwait({ id }, 0))
""",
    "pty_that_is_detached": r"""
report({ try(vim.fn.jobstart, { '/usr/bin/true' }, { pty = true, detach = true, on_exit = on_exit }) })
""",
    "environment_and_directory": r"""
vim.fn.jobstart({ '/bin/sh', '-c', 'pwd; echo "$ONE-$TWO-${HOME:+home}"' },
  { cwd = '/usr', env = { ONE = 'a b', TWO = 2 }, clear_env = true, on_stdout = output, on_exit = on_exit })
report(wait_exit())
""",
    "environment_of_a_terminal": r"""
local id = vim.fn.jobstart({ '/bin/sh', '-c', 'pwd; echo "$ONE:$COLUMNS"; exit 5' },
  { pty = true, cwd = '/usr', env = { ONE = 'a b' }, on_stdout = output, on_exit = on_exit })
report(wait_exit())
""",
    "program_that_does_not_start": r"""
report({ try(vim.fn.jobstart, { '/nonexistent/program' }, { on_exit = on_exit }) },
  { try(vim.fn.jobstart, { '/etc/hosts' }, { on_exit = on_exit }) },
  { try(vim.fn.jobstart, { '/usr/bin/true' }, { cwd = '/nonexistent', on_exit = on_exit }) })
""",
    "interpreter_that_is_not_there": r"""
local script = vim.fn.tempname()
vim.fn.writefile({ '#!/nonexistent/interpreter' }, script)
vim.fn.setfperm(script, 'rwx------')
local function shown(value) return (tostring(value):gsub(vim.pesc(script), 'SCRIPT')) end
local _, plain = try(vim.fn.jobstart, { script }, { on_stdout = output, on_exit = on_exit })
local _, system = try(vim.fn.system, { script })
local id = vim.fn.jobstart({ script }, { pty = true, on_exit = on_exit })
report(shown(plain), shown(system), vim.v.shell_error, id > 0, wait_exit())
""",
    "system_of_a_child_that_is_killed": r"""
local out = vim.fn.system({ '/bin/sh', '-c', 'echo before; kill -9 $$' })
local status = vim.v.shell_error
local echoed = vim.fn.system({ '/bin/cat' }, ('x'):rep(200000))
report(out, status, #echoed, vim.v.shell_error, vim.fn.system('exit 6'), vim.v.shell_error)
""",
    "terminal_that_ends": r"""
local id = vim.fn.jobstart({ '/bin/sh', '-c', 'echo shown; exit 3' }, { term = true, on_exit = on_exit })
wait_exit()
vim.wait(8000, function() return vim.api.nvim_buf_get_lines(0, 0, 1, false)[1] == 'shown' end, 5)
report(vim.api.nvim_buf_get_lines(0, 0, 1, false), vim.fn.jobwait({ id }, 0), vim.bo.buftype)
vim.cmd('bwipeout!')
local info = vim.api.nvim_get_chan_info(id)
report({ try(vim.fn.jobpid, id) }, info.argv, info.mode, info.exitcode)
""",
    "terminal_wiped_while_it_runs": r"""
local id = vim.fn.jobstart({ '/bin/sleep', '30' }, { term = true, on_exit = on_exit })
vim.uv.sleep(100)
vim.cmd('bwipeout!')
report(wait_exit(), vim.fn.jobwait({ id }, 0))
""",
    "server_over_stdio": r"""
local id = vim.fn.jobstart({ vim.v.progpath, '--embed', '--headless', '--clean', '-i', 'NONE' },
  { rpc = true, on_exit = on_exit })
local sum = vim.fn.rpcrequest(id, 'nvim_eval', '40 + 2')
local lost = { try(vim.fn.rpcrequest, id, 'nvim_command', 'qall!') }
report(sum, lost[1], wait_exit(), vim.fn.jobwait({ id }, 0))
""",
    "exit_with_many_jobs": r"""
for _, options in ipairs({ vim.empty_dict(), { pty = true }, { detach = true, on_stdout = output } }) do
  vim.fn.jobstart({ '/bin/sh', '-c', 'exec sleep 2' }, options)
end
io.write('leaving\n')
""",
}

STOPPED_AT_ONCE = r"""
local codes = {}
for _ = 1, 10 do
  local code
  local id = vim.fn.jobstart({ '/bin/sleep', '30' }, { pty = true, on_exit = function(_, c) code = c end })
  vim.fn.jobstop(id)
  vim.wait(8000, function() return code ~= nil end, 2)
  codes[#codes + 1] = tostring(code)
end
io.write(table.concat(codes, ' ') .. '\n')
"""


def run(editor: Path, code: str, candidate: bool) -> tuple[int, str, str]:
    env = editor_env(editor)
    if candidate:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    done = subprocess.run(
        [str(editor), "--headless", "--clean", "-i", "NONE", "-u", "NONE", "-l", "-"],
        input=PRELUDE + code,
        capture_output=True,
        text=True,
        timeout=60,
        env=env,
    )
    return done.returncode, done.stdout.strip(), done.stderr.strip()


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    candidate, nvim = Path(sys.argv[1]), pinned_nvim()
    wanted = sys.argv[2:] or list(CASES)
    failures = []
    for name in wanted:
        want = run(nvim, CASES[name], False)
        got = run(candidate, CASES[name], True)
        # jobwait() in a callback of the job: -3 when the end of the job was seen first. nvim says both.
        # A terminal job of nvim that is stopped before it has its terminal gets no SIGHUP, but SIGTERM later on.
        repeats = {"jobwait_in_its_own_callback": 60, "pty_that_is_stopped": 10, "terminal_wiped_while_it_runs": 10}
        for _ in range(repeats.get(name, 0)):
            if got == want:
                break
            want = run(nvim, CASES[name], False)
        if got != want:
            failures.append(f"{name}:\n    nvim {want}\n    rvim {got}")
    # Only macOS starts terminal jobs through the helper; elsewhere forkpty() does it, as in nvim.
    if sys.platform == "darwin" and len(sys.argv) == 2 and candidate.resolve().with_name("rvim-pty-helper").exists():
        code, codes, _ = run(candidate, STOPPED_AT_ONCE, True)
        if (code, codes) != (0, " ".join(["129"] * 10)):
            failures.append(f"stopped at once: exit codes {codes}, not 129")
    if failures:
        print("FAIL job_end_order_parity:")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    if sys.platform == "linux":
        print("job_end_order_parity: no case for rvim-pty-helper, which only macOS uses")
    print(f"PASS job_end_order_parity ({len(wanted)} cases)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

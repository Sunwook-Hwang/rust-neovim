#!/usr/bin/env python3
"""The main loop and its child processes answer as in Neovim 0.12.6.

Covers the order of output, exit and close of jobs, a job that ignores the first signal (the kill
timer of the loop), a pty job that ignores SIGHUP, callbacks that stop their own job, wait() and
:sleep with events, large input and output of system(), errors that a libuv callback queues, and
the exit of the editor with running jobs. Every signal goes to a child that the script started.
"""
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

SCRIPT = r"""
let g:log = []
func Log(...) abort
  let g:log += [join(map(copy(a:000), 'type(v:val) == v:t_string ? v:val : string(v:val)'), ' ')]
endfunc
func On(name, id, data, event) abort
  call Log(a:name, a:event, a:event ==# 'exit' ? a:data : a:data)
endfunc
func Job(name, cmd, opts) abort
  let l:On = function('On', [a:name])
  return jobstart(a:cmd, extend({'on_exit': l:On, 'on_stdout': l:On, 'stdout_buffered': v:true}, a:opts))
endfunc
func Late(limit, start) abort
  return reltimefloat(reltime(a:start)) < a:limit ? 'early' : 'late'
endfunc

" The order of two streams that end together is not fixed, in Neovim neither: one stream per job.
let j = Job('errors', ['sh', '-c', 'echo err >&2; exit 4'],
      \ {'on_stdout': v:null, 'stdout_buffered': v:false, 'on_stderr': function('On', ['errors']), 'stderr_buffered': v:true})
call Log('wait', jobwait([j]))
let j = Job('plain', ['sh', '-c', 'echo out; exit 3'], {})
call Log('wait', jobwait([j]), jobwait([j]), jobstop(j))
let j = Job('cat', ['cat'], {})
call Log('send', chansend(j, ["a\nb", 'c']), jobwait([j], 20))
call Log('close', chanclose(j, 'stdin'), jobwait([j]))
call Log('missing', jobwait([99999]))

" Three jobs at once, each left before the next: the list of the children loses its first,
" its middle and its last entry.
let js = map(range(3), {_, n -> Job('three' .. n, ['cat'], {})})
for n in [1, 0, 2]
  call chansend(js[n], 'x' .. n)
  call chanclose(js[n], 'stdin')
  call Log('left', n, jobwait([js[n]]))
endfor

" A job that ignores SIGTERM is killed after two seconds.
let t = reltime()
let g:ready = 0
let j = jobstart(['sh', '-c', 'trap "" TERM; echo up; while :; do sleep 0.1; done'],
      \ {'on_stdout': {-> execute('let g:ready = 1')}, 'on_exit': function('On', ['stubborn'])})
call Log('ready', wait(5000, 'g:ready'))
call Log('stop', jobstop(j), jobwait([j], 6000), Late(1.5, t))

" A pty job that ignores SIGHUP gets SIGTERM after two seconds.
let g:ready = 0
let t = reltime()
let j = jobstart(['sh', '-c', 'trap "" HUP; echo up; while :; do sleep 0.1; done'],
      \ {'pty': v:true, 'on_stdout': {-> execute('let g:ready = 1')}, 'on_exit': function('On', ['pty'])})
call Log('ready', wait(5000, 'g:ready'))
call Log('stop', jobstop(j), jobwait([j], 8000), Late(1.5, t))

" A callback that stops its own job.
let j = jobstart(['sh', '-c', 'echo go; exec sleep 20'],
      \ {'on_stdout': {id, d, e -> jobstop(id)}, 'on_exit': function('On', ['self'])})
call Log('self', jobwait([j], 6000))

" wait() and :sleep run events and end in time.
let g:n = 0
let timer = timer_start(20, {-> execute('let g:n += 1')}, {'repeat': 5})
call Log('wait', wait(3000, 'g:n >= 3'), wait(30, 'v:false'), wait(0, 'v:false'))
let g:n = 0
call timer_start(10, {-> execute('let g:n += 1')})
sleep 80m
call Log('sleep', g:n)

let big = repeat('0123456789abcde' .. "\n", 200000)
let back = system('cat', big)
call Log('system', len(back), sha256(back) ==# sha256(big), v:shell_error)
call Log('systemlist', len(systemlist('i=0; while [ $i -lt 3000 ]; do echo $i; i=$((i+1)); done; exit 4')), v:shell_error)
call Log('bang', split(execute('!printf "one\ntwo\n"; exit 5'), "\n")[1:], v:shell_error)

" Errors from callbacks of the loop, and what vim.schedule() puts behind them.
lua << EOF
vim.g.order = ''
local timer = vim.uv.new_timer()
timer:start(1, 0, function()
  timer:close()
  vim.schedule(function() vim.g.order = vim.g.order .. 'scheduled ' end)
  error('from the timer')
end)
EOF
call Log('order', wait(3000, 'g:order != ""'), g:order)
sleep 20m
call Log('messages', filter(split(execute('messages'), "\n"), 'v:val =~# "from the timer"')[0][-14:])

" Left running: the editor stops the pipe job and the pty job, and leaves the detached one.
let dir = $PROBE_DIR
let run = 'trap "echo term >%s/%s; exit 0" TERM HUP; echo up; while :; do sleep 0.05; done'
let g:up = {}
func Up(name, id, data, event) abort
  let g:up[a:name] = 1
endfunc
call jobstart(['sh', '-c', printf(run, dir, 'pipe')], {'on_stdout': function('Up', ['pipe'])})
call jobstart(['sh', '-c', printf(run, dir, 'pty')], {'pty': v:true, 'on_stdout': function('Up', ['pty'])})
call jobstart(['sh', '-c', 'echo up; sleep 0.3; echo lived >' .. dir .. '/detached'],
      \ {'detach': v:true, 'on_stdout': function('Up', ['detached'])})
call Log('running', wait(9000, 'len(g:up) == 3'), sort(keys(g:up)))
call writefile(g:log, $PROBE_DIR .. '/log')
cquit 7
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp, "probe.vim")
        script.write_text(SCRIPT, encoding="utf-8")
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)],
                              env=editor_env(binary, PROBE_DIR=tmp), stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=120, cwd=tmp)
        # The detached job outlives the editor and says so then.
        end = time.monotonic() + 10
        while proc.returncode == 7 and time.monotonic() < end and not Path(tmp, "detached").is_file():
            time.sleep(0.05)
        log = Path(tmp, "log")
        lines = log.read_text(encoding="utf-8").splitlines() if log.is_file() else [proc.stderr[-400:]]
        for name in ("pipe", "pty", "detached"):
            mark = Path(tmp, name)
            lines.append(f"{name}: {mark.read_text().strip() if mark.is_file() else 'nothing'}")
        return [*lines, f"exit {proc.returncode}"]


def main() -> int:
    got = run(Path(sys.argv[1]).resolve())
    oracle = pinned_nvim()
    if not oracle.is_file():
        print("event_loop_children_parity: FAIL: no nvim 0.12.6")
        return 1
    want = run(oracle)
    if len(want) < 30 or want != got:
        diff = [f"  nvim {w!r}\n  rvim {g!r}" for w, g in zip(want, got) if w != g]
        print(f"event_loop_children_parity: FAIL ({len(want)} and {len(got)} lines)\n" + "\n".join(diff[:12]))
        return 1
    print(f"event_loop_children_parity: ok ({len(got)} lines as in nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

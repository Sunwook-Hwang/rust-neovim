#!/usr/bin/env python3
"""Channels whose owner goes away while events wait, and long transfers, answer as in Neovim 0.12.6.

Covers 50 MB through a pipe, nested rpcrequest(), a peer that goes away during a request, sockets
and servers, a callback that closes its own channel or wipes its own terminal, and the exit of the
editor from inside a callback. Each case has an editor of its own. No case sends a signal.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PRELUDE = r"""
func Log(...) abort
  call writefile([join(map(copy(a:000), 'type(v:val) == v:t_string ? v:val : string(v:val)'), ' ')], $PROBE_DIR .. '/log', 'a')
endfunc
func Try(name, call) abort
  try
    call Log(a:name, a:call())
  catch
    call Log(a:name, substitute(substitute(v:exception, '\V\(/private\)\?' .. $PROBE_DIR, 'DIR', 'g'), '\d\+', 'N', 'g'))
  endtry
endfunc
let g:child = [v:progpath, '--clean', '--embed', '--headless']
"""

# name -> script. A script that does not leave by itself ends with exit code 0.
CASES = {
    "big output": r"""
let g:sum = 0
func Count(id, data, event) abort
  let g:sum += len(join(a:data, "\n"))
endfunc
let j = jobstart(['sh', '-c', 'head -c 52428800 /dev/zero | tr "\0" x'], {'on_stdout': function('Count')})
call Log('job', jobwait([j]), g:sum)
let j = jobstart(['sh', '-c', 'head -c 52428800 /dev/zero | tr "\0" x'], {'on_stdout': {i, d, e -> execute('let g:sum = len(d) .. " " .. len(d[0])')}, 'stdout_buffered': v:true})
call Log('buffered', jobwait([j]), g:sum)
call Log('system', len(system('head -c 52428800 /dev/zero | tr "\0" x')), v:shell_error)
""",
    "big input": r"""
let g:out = ''
let j = jobstart(['wc', '-c'], {'on_stdout': {i, d, e -> execute('let g:out = trim(d[0])')}, 'stdout_buffered': v:true})
let part = repeat('y', 1048576)
let sent = 0
for i in range(50)
  let sent += chansend(j, part)
endfor
call chanclose(j, 'stdin')
call Log('sent', sent, jobwait([j]), g:out)
call Log('system', trim(system('wc -c', repeat(part, 50))))
""",
    "rpc nested": r"""
let c = jobstart(g:child, {'rpc': v:true})
func Deeper(n) abort
  return a:n == 0 ? 0 : 1 + rpcrequest(g:c, 'nvim_eval', printf('rpcrequest(1, "nvim_call_function", "Deeper", [%d])', a:n - 1))
endfunc
call Try('deep', {-> Deeper(6)})
call Try('error', {-> rpcrequest(g:c, 'nvim_eval', 'rpcrequest(1, "nvim_command", "throw 42")')})
call Try('missing', {-> rpcrequest(g:c, 'no_such_method')})
call rpcnotify(c, 'nvim_command', 'call rpcnotify(1, "nvim_command", "let g:told = 1")')
call Log('notify', wait(5000, 'exists("g:told")'))
call Log('blob', len(rpcrequest(c, 'nvim_eval', 'repeat("z", 3000000)')))
call Log('stop', jobstop(c), jobwait([c], 5000) == [-1])
""",
    "rpc peer gone": r"""
let g:left = 0
let c = jobstart(g:child, {'rpc': v:true, 'on_exit': {i, s, e -> [Log('exit', s), execute('let g:left = 1')]}})
call Try('quit', {-> rpcrequest(g:c, 'nvim_command', 'cquit 3')})
call Try('after', {-> rpcrequest(g:c, 'nvim_eval', '1')})
call Try('notify', {-> rpcnotify(g:c, 'nvim_eval', '1')})
" Its channel is gone once the exit was told; before that jobwait() would still give the status.
call Log('told', wait(5000, 'g:left'))
call Log('wait', jobwait([c], 5000))
let c = jobstart(g:child, {'rpc': v:true})
func Gone() abort
  call chanclose(g:c)
  return 5
endfunc
call Try('closed inside', {-> rpcrequest(g:c, 'nvim_eval', 'rpcrequest(1, "nvim_call_function", "Gone", [])')})
call Try('closed', {-> rpcrequest(g:c, 'nvim_eval', '1')})
call Try('no channel', {-> rpcrequest(999, 'nvim_eval', '1')})
""",
    "sockets": r"""
let s = serverstart($PROBE_DIR .. '/sock')
call Log('listed', index(serverlist(), s) >= 0)
let c = sockconnect('pipe', s, {'rpc': v:true})
call Log('kind', nvim_get_chan_info(c).stream, nvim_get_chan_info(c).mode)
let g:n = 7
call Try('self', {-> rpcrequest(g:c, 'nvim_eval', 'g:n')})
call Log('stopped', serverstop(s), serverstop(s), index(serverlist(), s))
call Try('still', {-> rpcrequest(g:c, 'nvim_eval', 'g:n + 1')})
call Try('refused', {-> sockconnect('pipe', $PROBE_DIR .. '/sock', {'rpc': v:true})})
call Log('close', chanclose(c))
call Try('gone', {-> rpcrequest(g:c, 'nvim_eval', '1')})
let t = serverstart('127.0.0.1:0')
let g:got = []
let r = sockconnect('tcp', t, {'on_data': {i, d, e -> add(g:got, len(join(d, '-')))}})
call Log('raw', chansend(r, 0z940001A96E76696D5F6576616C91A3312B31) > 0, wait(5000, 'len(g:got)') , g:got)
call chansend(r, 0zC1)
call Log('dropped', wait(5000, 'get(g:got, -1, 1) == 0'), g:got)
call Log('tcp stop', serverstop(t), len(filter(serverlist(), 'v:val =~ "127"')))
call Log('port again', serverstop(serverstart('127.0.0.1:0')), serverstop(serverstart('localhost:0')))
call Try('taken', {-> serverstart('no/such/dir/x')})
""",
    "close in on_stdout": r"""
let g:seen = 0
func Close(id, data, event) abort
  let g:seen += 1
  if g:seen == 1
    call Log('close', chanclose(a:id))
    call Try('send', {-> chansend(a:id, 'x')})
  endif
endfunc
let j = jobstart(['sh', '-c', 'echo one; cat; exit 6'], {'on_stdout': function('Close'), 'on_exit': {i, s, e -> Log('exit', s)}})
call Log('wait', jobwait([j], 5000), g:seen > 0)
let g:seen = 0
let j = jobstart(['sh', '-c', 'echo one; cat; exit 6'], {'on_stdout': {i, d, e -> execute('let g:seen = 1 | silent! call chanclose(i, "stdin")')}})
call Log('stdin', jobwait([j], 5000), g:seen)
""",
    "wipe own terminal": r"""
func Wipe(when, id, data, event) abort
  if a:event ==# a:when && bufexists(g:b)
    execute 'bwipeout!' g:b
    call Log(a:when, bufexists(g:b))
  endif
endfunc
for when in ['stdout', 'exit']
  for cmd in ['echo one; read x', 'echo one; exit 2']
    if when ==# 'exit' && cmd =~# 'read'
      continue
    endif
    enew
    let g:b = bufnr()
    let j = jobstart(['sh', '-c', cmd], {'term': v:true, 'on_stdout': function('Wipe', [when]), 'on_exit': function('Wipe', [when])})
    call Log(when, wait(5000, '!bufexists(g:b)'), len(jobwait([j], 5000)))
    sleep 50m
    redraw
  endfor
endfor
enew
let g:b = bufnr()
autocmd TermClose * execute 'bwipeout!' g:b
call jobstart(['sh', '-c', 'exit 1'], {'term': v:true})
call Log('TermClose', wait(5000, '!bufexists(g:b)'))
""",
    "timer and scheduled": r"""
lua <<EOL
local order = {}
vim.schedule(function() order[#order + 1] = 'a'; vim.schedule(function() order[#order + 1] = 'c' end) end)
vim.schedule(function() order[#order + 1] = 'b' end)
vim.wait(1000, function() return #order == 3 end)
vim.fn.Log('order', table.concat(order))
local fast = {}
vim.schedule(function() fast[1] = true end)
vim.fn.Log('fast only', vim.wait(30, function() return fast[1] end, 5, true), vim.wait(1000, function() return fast[1] end))
EOL
let g:n = 0
let t = timer_start(1, {t -> [execute('let g:n += 1'), g:n == 3 ? timer_stop(t) : 0]}, {'repeat': -1})
call Log('timer', wait(3000, 'g:n >= 3'), wait(30, 'g:n > 3'), timer_info(t))
""",
    "exit in on_stdout": r"""
call jobstart(['sh', '-c', 'echo one; sleep 0.2'], {'on_stdout': {i, d, e -> execute('cquit 5')}})
sleep 5
call Log('not reached')
""",
    "exit in on_exit": r"""
call jobstart(['sh', '-c', 'exit 9'], {'on_exit': {i, s, e -> execute('cquit ' .. s)}})
sleep 5
call Log('not reached')
""",
    "exit in a timer": r"""
call timer_start(1, {t -> execute('cquit 4')})
call jobwait([jobstart(['sh', '-c', 'sleep 0.5'])])
sleep 5
call Log('not reached')
""",
    "exit in a request": r"""
let c = jobstart(g:child, {'rpc': v:true})
call rpcrequest(c, 'nvim_eval', 'rpcrequest(1, "nvim_command", "cquit 8")')
call Log('not reached')
""",
}


def run(binary: Path, script: str) -> list[str]:
    with tempfile.TemporaryDirectory(dir="/tmp") as made:
        tmp = str(Path(made).resolve())
        probe = Path(tmp, "probe.vim")
        probe.write_text(PRELUDE + script + "\nqall!\n", encoding="utf-8")
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=editor_env(binary, PROBE_DIR=tmp), stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, errors="replace", timeout=120, cwd=tmp)
        log = Path(tmp, "log")
        lines = log.read_text(encoding="utf-8").replace(tmp, "DIR").splitlines() if log.is_file() else []
        return [*lines, f"exit {proc.returncode}", proc.stderr.replace(tmp, "DIR").strip()]


def main() -> int:
    binary, oracle = Path(sys.argv[1]).resolve(), pinned_nvim()
    if not oracle.is_file():
        print("channel_owner_gone_parity: FAIL: no nvim 0.12.6")
        return 1
    failed, lines = 0, 0
    for name, script in CASES.items():
        want, got = run(oracle, script), run(binary, script)
        lines += len(want)
        if want != got:
            failed += 1
            print(f"  {name}:\n    nvim {want}\n    rvim {got}")
        elif "-v" in sys.argv:
            print(f"  {name}: {want}")
    if failed:
        print(f"channel_owner_gone_parity: FAIL ({failed} of {len(CASES)} cases)")
        return 1
    print(f"channel_owner_gone_parity: ok ({len(CASES)} cases, {lines} lines as in nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

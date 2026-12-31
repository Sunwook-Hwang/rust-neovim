#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity of timers that stop, close, pause or start each other while their calls wait.

A timer is a record in a table on a handle of the loop. The handle closes later than timer_stop(): the calls that are
due by then still come first and do nothing, and timer_info() shows the timer until the close had its turn.

usage: timer_handles_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

SCRIPT = r"""
let g:out = []
func Log(what)
  call add(g:out, string(a:what))
endfunc
func Shown(ids)
  return map(copy(a:ids), {_, id -> map(timer_info(id), {_, t -> [t.time, t.repeat, t.paused]})})
endfunc
func Block(ms)
  call v:lua.vim.uv.sleep(a:ms)
endfunc

" Both are due at once: the first stops the second, whose call waits already.
func First(t)
  call Log('first')
  call timer_stop(g:second)
  call Log(Shown([g:first, g:second]))
endfunc
let g:first = timer_start(5, 'First')
let g:second = timer_start(5, {-> Log('second')})
call Block(20) | sleep 20m
call Log(Shown([g:first, g:second]))

" A timer that stops itself is shown until its call is over.
func Own(t)
  call timer_stop(a:t)
  call Log(['own', Shown([a:t])])
endfunc
let g:own = timer_start(1, 'Own', {'repeat': 5})
sleep 20m
call Log(Shown([g:own]))

" The last of the repeats, and the count that is left in each.
let g:left = timer_start(1, {t -> Log(['left', Shown([t])])}, {'repeat': 3})
sleep 60m
call Log(Shown([g:left]))

" The calls that pile up while nothing polls become one.
let g:calls = 0
let g:pile = timer_start(1, {-> execute('let g:calls += 1')}, {'repeat': -1})
call Block(40)
call timer_pause(g:pile, 1)
sleep 10m
call Log(['pile', g:calls])
call timer_pause(g:pile, 0) | call timer_pause(g:pile, 0)
sleep 30m
call Log(['pile goes on', g:calls > 2])
call timer_stop(g:pile) | call timer_stop(g:pile)
call timer_pause(g:pile, 1) | call timer_pause(g:pile, 0)
call Log(Shown([g:pile]))
sleep 5m
call Log(Shown([g:pile]))

" No time: every turn of the loop, and a new start from the callback itself.
let g:zero = 0
func Zero(t)
  let g:zero += 1
  if g:zero < 4 | call timer_start(0, 'Zero') | endif
endfunc
call timer_start(0, 'Zero')
let g:turns = 0
let g:every = timer_start(0, {t -> execute('let g:turns += 1 | if g:turns == 5 | call timer_stop(' .. t .. ') | endif')}, {'repeat': -1})
sleep 50m
call Log(['zero', g:zero, g:turns])

" Three errors end a timer.
let g:bad = timer_start(1, {-> execute('throw "bad"')}, {'repeat': -1})
silent! sleep 60m
call Log(['bad', Shown([g:bad])])

" All stop from inside of one; a new one lives on.
func Everyone(t)
  call timer_stopall()
  let g:new = timer_start(1, {-> Log('new')})
endfunc
let g:others = [timer_start(2, {-> Log('other')}), timer_start(900, {-> Log('late')})]
call timer_start(1, 'Everyone')
sleep 40m
call Log(Shown(g:others))

" wait() has a timer of its own, which looks at the condition again; one inside of another, and an error in it.
let g:n = 0
func Count()
  let g:n += 1
  return g:n >= 4
endfunc
call Log(['wait', wait(2000, 'Count()', 1), g:n])
call Log(['wait in wait', wait(1000, {-> wait(5, {-> 0}, 1) == -1}, 1), wait(10, {-> 0}, 3), wait(0, {-> 1})])
try
  call Log(wait(100, {-> execute('throw "inside"')}, 1))
catch
  call Log(v:exception)
endtry
call timer_start(3, {-> execute('let g:n = -1')})
call Log(['wait for a timer', wait(2000, {-> g:n == -1}, 500), g:n])

" Any number of timers can wait at once, more than 65536 too.
let g:many = 0
func Many(t)
  let g:many += 1
endfunc
for i in range(70000)
  let g:last = timer_start(0, 'Many')
endfor
call Log(['many', wait(30000, {-> g:many >= 70000}, 20), g:many, Shown([g:last]), len(timer_info())])
call writefile(g:out, $TIMER_OUT)
qall!
"""


def run(binary, directory, name):
    script, out = directory / f"{name}.vim", directory / f"{name}.out"
    script.write_text(SCRIPT)
    env = editor_env(binary) | {"TIMER_OUT": str(out), "NVIM_LOG_FILE": str(directory / f"{name}.log")}
    done = subprocess.run([binary, "--clean", "--headless", "-n", "-S", str(script)],
                          env=env, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
    assert out.exists(), f"{name} rc={done.returncode}\n{done.stderr}"
    return out.read_text().splitlines()


def main():
    with tempfile.TemporaryDirectory() as directory:
        directory = Path(directory)
        want = run(str(pinned_nvim()), directory, "nvim")
        got = run(str(Path(sys.argv[1]).resolve()), directory, "rvim")
    print("\n".join(want)) if "-v" in sys.argv else None
    assert len(want) > 15, want
    for line, (a, b) in enumerate(zip(want, got, strict=False)):
        assert a == b, f"row {line}\n nvim {a}\n rvim {b}"
    assert len(want) == len(got), (want, got)
    print(f"timer_handles_parity: OK ({len(want)} rows)")


if __name__ == "__main__":
    main()

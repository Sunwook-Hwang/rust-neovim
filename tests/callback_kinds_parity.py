#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity of every kind of callback: none, function name, script-local name, Partial, lambda and Lua.

Each value goes through the places that parse, keep, copy, compare, print and release a callback: timers, the function
options, dictionary watchers, prompt buffers, jobs, the quickfix text function and autocommands, some of which delete or
replace themselves while they run.

usage: callback_kinds_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

SCRIPT = r"""
let s:out = []
let g:calls = []
func s:Run(cmd) abort
  let g:got = 'none'
  let g:calls = []
  let messages = execute(a:cmd, 'silent!')
  let row = a:cmd .. ' => ' .. string(g:got) .. ' | ' .. string(g:calls) .. ' | ' .. messages
  call add(s:out, substitute(substitute(row, '\n', '~', 'g'), '<lambda>\d\+', '<lambda>', 'g'))
endfunc
func Any(...)
  call add(g:calls, ['Any', a:0])
  return 0
endfunc
func s:Local(...)
  call add(g:calls, ['Local', a:0])
  return 0
endfunc
func g:Fuzzy(...)
  call add(g:calls, ['Fuzzy', a:0])
  return []
endfunc
let g:d = {'n': 1}
func g:d.Method(...)
  call add(g:calls, ['Method', self.n, a:0])
  return 0
endfunc
" A null List or Dict is missing below: nvim crashes on it.
let g:kinds = ['Any', 'g:Any', '<SID>Local', 's:Local', '', '9x', 'NoSuchFunction', v:null, v:true, 0, 1, 1.5, [], {}, 0z00,
      \ function('Any'), function('Any', [1, 2]), function(g:d.Method, [7], {'n': 5}), g:d.Method, {-> add(g:calls, ['lambda'])},
      \ v:_null_string, 'v:lua.Global', 'v:lua.none']
lua function Global(...) vim.g.calls = { 'lua', select('#', ...) } return 0 end
for s:i in range(len(g:kinds))
  let s:k = 'g:kinds[' .. s:i .. ']'
  call s:Run('let g:got = timer_start(0, ' .. s:k .. ') > 0 | sleep 5m')
  call s:Run('let t = timer_start(10000, ' .. s:k .. ') | let g:got = map(timer_info(t), {_, v -> string(v.callback)}) | call timer_stop(t)')
  for s:o in ['completefunc', 'omnifunc', 'thesaurusfunc', 'tagfunc', 'operatorfunc', 'quickfixtextfunc', 'findfunc']
    call s:Run('let &' .. s:o .. ' = ' .. s:k .. ' | let g:got = substitute(&' .. s:o .. ", '\\d\\+', 'N', 'g')")
  endfor
  call s:Run('exe "normal! g@l"')
  call s:Run('call setline(1, "abc") | exe "normal! A\<C-x>\<C-u>\<C-x>\<C-o>\<Esc>"')
  call s:Run('let g:got = taglist("x")')
  call s:Run('call setqflist([], " ", {"lines": ["a:1:b"], "efm": "%f:%l:%m", "quickfixtextfunc": ' .. s:k .. '}) | let g:got = string(getqflist({"quickfixtextfunc": 1}))')
  call s:Run('copen | let g:got = getline(1, "$") | cclose')
  call s:Run('let w = {} | call dictwatcheradd(w, "a*", ' .. s:k .. ') | let w.ab = 1 | let w.b = 1 | unlet w.ab | call dictwatcherdel(w, "a*", ' .. s:k .. ') | let w.ac = 1')
  call s:Run('let w = {} | call dictwatcheradd(w, "a", ' .. s:k .. ') | call dictwatcherdel(w, "a", "Other")')
  call s:Run('let w = {} | call dictwatcheradd(w, "a", ' .. s:k .. ') | call dictwatcheradd(w, "a", ' .. s:k .. ')')
  call s:Run('let j = jobstart(["true"], {"on_exit": ' .. s:k .. '}) | let g:got = jobwait([j], 5000) | call wait(400, {-> !empty(g:calls)}, 5)')
  call s:Run('new | set bt=prompt | call prompt_setcallback("", ' .. s:k .. ') | call prompt_setinterrupt("", ' .. s:k .. ') | bwipe!')
  if string(g:kinds[s:i]) != "'9x'"  " nvim aborts with E685 on this one
    call s:Run('let g:got = nvim_create_autocmd("User", {"pattern": "X", "callback": ' .. s:k .. '}) > 0 | let g:got = map(nvim_get_autocmds({"event": "User", "pattern": "X"}), {_, v -> get(v, "callback", "-")}) | doautocmd User X | call nvim_clear_autocmds({"event": "User"})')
  endif
  call s:Run('call garbagecollect(1) | sleep 1m | let g:got = &omnifunc =~ "x"')
endfor
func Gone(...)
  call nvim_clear_autocmds({'event': 'User'})
  call garbagecollect(1)
  call add(g:calls, 'gone')
endfunc
for s:f in ['"Gone"', 'function("Gone")', 'function("Gone", [1])', '{-> Gone()}']
  for s:once in ['v:true', 'v:false']
    call s:Run('call nvim_create_autocmd("User", {"pattern": "X", "once": ' .. s:once .. ', "callback": ' .. s:f .. '}) | doautocmd User X | doautocmd User X')
  endfor
endfor
lua vim.g.calls = {}
for s:body in ['return true', 'return false', 'vim.api.nvim_clear_autocmds({event="User"})', 'error("bad")', 'vim.g.calls = { vim.inspect(...) }']
  call s:Run('call luaeval("vim.api.nvim_create_autocmd(\"User\", {pattern=\"X\", callback=load(_A)})", ' .. string(s:body) .. ') | doautocmd User X | let g:got = len(nvim_get_autocmds({"event": "User"})) | call nvim_clear_autocmds({"event": "User"})')
endfor
" The prompt of input() owns its highlight callback; the color function of the command line is looked up each time.
func s:Color(cmdline)
  call add(g:calls, a:cmdline)
  return []
endfunc
for s:i in range(3)
  call s:Run('let L = {t -> s:Color(t)} | let g:name = get(L, "name") | call feedkeys("ab\<CR>", "t") | let g:got = input({"prompt": ">", "highlight": L}) | unlet L | call garbagecollect(1) | sleep 1m | let g:got = [g:got, exists("*" .. g:name)]')
  call s:Run('let g:Nvim_color_cmdline = function("s:Color") | call feedkeys(":let g:x = 1\<CR>", "tx") | unlet g:Nvim_color_cmdline')
endfor
call s:Run('call feedkeys("ab\<CR>", "t") | let g:got = input({"highlight": "NoSuch"})')
call writefile(s:out + ['END'], $OUT, 'b')
qall!
"""


def run(binary: Path, home: Path) -> list[bytes]:
    home.mkdir()
    (home / "probe.vim").write_text(SCRIPT, encoding="utf-8")
    out = home / "out.txt"
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-S", "probe.vim"],
        env=editor_env(binary, home, OUT=str(out)), cwd=home, capture_output=True, timeout=240,
    )
    lines = out.read_bytes().replace(str(home).encode(), b"<home>").split(b"\n") if out.is_file() else []
    if lines[-1:] != [b"END"]:
        raise SystemExit(f"{binary}: ended early (exit code {result.returncode})\n{result.stderr[-2000:]!r}")
    return lines


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="callback-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
    failed = [(nvim, rvim) for nvim, rvim in zip(want, got) if nvim != rvim]
    for nvim, rvim in failed[:15]:
        print(f"nvim {nvim[:300]!r}\nrvim {rvim[:300]!r}")
    if failed or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} rows differ (rvim made {len(got)})")
    print(f"PASS: {len(want)} rows are the same")


if __name__ == "__main__":
    main()

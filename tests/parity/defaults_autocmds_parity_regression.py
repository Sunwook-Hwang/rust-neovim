#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""The `_defaults` terminal and swapfile autocmd callbacks, rvim vs official Neovim.

Covers the `nvim.terminal` callbacks (autoclose, "[Process exited N]" message, OSC 11 color
replies, OSC 133 prompt marks and `[[`/`]]` with counts and as operator motions, Visual `*`/`#`
counts) and the `nvim.swapfile` W325 auto-edit. The probe is plain Vimscript, run with an
empty init.lua so the default runtime plugins load.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, isolated_env, report  # noqa: E402

CHILD_OSC = r"""
import os, sys, termios, tty, select
tty.setraw(0)
os.write(1, b'\x1b]11;?\x07')
data = b''
while select.select([0], [], [], 30)[0]:
    chunk = os.read(0, 64)
    if not chunk:
        break
    data += chunk
    if data.endswith(b'\x07'):
        break
with open(sys.argv[1] + '.part', 'w') as out:
    out.write(data.hex())
os.rename(sys.argv[1] + '.part', sys.argv[1])
"""

CHILD_PROMPTS = r"""
import os, sys, time
for i in range(5):
    os.write(1, b'\x1b]133;A\x07$ cmd%d\r\nout%d\r\n' % (i, i))
while not os.path.exists(sys.argv[1]):
    time.sleep(0.01)
"""

PROBE = r"""
let s:out = {}
let s:root = '{root}'
set nomore
" Every result is waited for: how long a child or a reply takes depends on the machine's load.
let s:exit_ns = nvim_create_namespace('nvim.terminal.exitmsg')
func s:Marks(buf, ns) abort
  return nvim_buf_get_extmarks(a:buf, a:ns, 0, -1, {'details': v:true})
endfunc

" 1. '[Process exited 3]' virtual text.
enew
call jobstart(['sh', '-c', 'exit 3'], {'term': v:true})
let s:exit_buf = bufnr()
call wait(30000, {-> !empty(s:Marks(s:exit_buf, s:exit_ns))})
let s:out.exitmsg = map(s:Marks(s:exit_buf, s:exit_ns), 'v:val[3].virt_text[0][0]')

" 2. Autoclose: a plain shell exiting 0 deletes its buffer.
let &shell = '/bin/sh'
terminal
let s:shell_buf = bufnr()
call chansend(&channel, "exit 0\n")
call wait(30000, {-> !bufexists(s:shell_buf)})
let s:out.autoclosed = !bufexists(s:shell_buf)

" 3. OSC 11 request answered from 'background'.
set background=light
enew
let s:osc_file = s:root . '/osc.hex'
call jobstart(['python3', '-c', {child_osc}, s:osc_file], {'term': v:true})
call wait(35000, {-> filereadable(s:osc_file)})
let s:out.osc11_reply = filereadable(s:osc_file) ? readfile(s:osc_file) : []

" 4. OSC 133 prompt marks and ]] / [[.
enew
let s:prompts_read = s:root . '/prompts-read'
call jobstart(['python3', '-c', {child_prompts}, s:prompts_read], {'term': v:true})
let s:prompt_buf = bufnr()
let s:pns = nvim_create_namespace('nvim.terminal.prompt')
call wait(30000, {-> len(s:Marks(s:prompt_buf, s:pns)) >= 5 && !empty(filter(getline(1, '$'), 'v:val ==# "out4"'))})
call writefile([], s:prompts_read)
call wait(30000, {-> !empty(s:Marks(s:prompt_buf, s:exit_ns))})
let s:out.prompts = map(s:Marks(s:prompt_buf, s:pns), 'v:val[1]')
" Five prompts on lines 1, 3, 5, 7, 9: a lost count would make 3]] equal ]].
call cursor(1, 1)
normal ]]
let s:out.after_next = line('.')
call cursor(1, 1)
normal 3]]
let s:out.after_next3 = line('.')
normal [[
let s:out.after_prev = line('.')
normal 2[[
let s:out.after_prev2 = line('.')
" Operator-pending: the jump must be the motion (yank in the terminal buffer).
call cursor(1, 1)
normal y]]
let s:out.yank_next = [getreg('"'), getregtype('"'), line('.')]
call cursor(7, 1)
normal y2[[
let s:out.yank_prev2 = [getreg('"'), getregtype('"'), line('.')]
" d]] / d[[ on a modifiable copy carrying the same marks and buffer-local maps.
let s:lines = getline(1, '$')
let s:marks = s:out.prompts
let s:omaps = map([']]', '[['], 'maparg(v:val, "o", 0, 1)')
enew!
call setline(1, s:lines)
for s:row in s:marks
  call nvim_buf_set_extmark(0, s:pns, s:row, 0, {})
endfor
for s:m in s:omaps
  call mapset('o', 0, s:m)
endfor
call cursor(1, 1)
normal d]]
let s:out.delete_next = getline(1, 4)
call cursor(5, 1)
normal d2[[
let s:out.delete_prev2 = getline(1, 4)

" 4b. Visual * / # keep their count.
enew!
call setline(1, ['a foo', 'b foo', 'c foo', 'd foo', 'e foo', 'f foo'])
call cursor(1, 3)
execute "normal viw3*\<Esc>"
let s:out.visual_star3 = getpos('.')[1:2]
call cursor(6, 3)
execute "normal viw2#\<Esc>"
let s:out.visual_hash2 = getpos('.')[1:2]

" 5. Swapfile owned by an Nvim process of this user: edit without the prompt.
messages clear
execute 'edit' fnameescape(s:root . '/swapped.txt')
let s:out.swap_edit = [bufname() =~# 'swapped.txt', &readonly, getline(1)]
let s:out.w325 = len(filter(split(execute('messages'), "\n"), 'v:val =~# "^W325: Ignoring swapfile from Nvim process"'))

call writefile([json_encode(s:out)], s:root . '/state.json')
qa!
"""



def vim_str(text: str) -> str:
    """Vimscript double-quoted literal (keeps the newlines of a multi-line script)."""
    escaped = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
    return '"' + escaped + '"'


def make_swapfile(binary: Path, root: Path, swapdir: Path, env: dict) -> subprocess.Popen:
    """Start an editor process of this user that holds a swapfile; the caller kills it."""
    target = root / "swapped.txt"
    target.write_text("hello\n", encoding="utf-8")
    proc = subprocess.Popen(
        [
            str(binary), "--headless", "--clean", "-i", "NONE",
            "--cmd", f"set directory={swapdir}//",
            "-c", f"edit {target}", "-c", "normal! ix", "-c", "preserve",
        ],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    for _ in range(600):
        if any(swapdir.iterdir()):
            break
        subprocess.run(["sleep", "0.05"], check=False)
    assert any(swapdir.iterdir()), "helper process left no swapfile"
    return proc


def run_one(binary: Path, root: Path) -> dict:
    root.mkdir()
    swapdir = root / "swap"
    swapdir.mkdir()
    env = isolated_env(root / "xdg", {"HOME": str(root), "LC_ALL": "C"})
    holder = make_swapfile(binary, root, swapdir, env)
    init = root / "init.lua"
    init.write_text("-- empty user config\n", encoding="utf-8")
    probe = root / "probe.vim"
    probe.write_text(
        PROBE.replace("{root}", str(root))
        .replace("{child_osc}", vim_str(CHILD_OSC))
        .replace("{child_prompts}", vim_str(CHILD_PROMPTS)),
        encoding="utf-8",
    )
    try:
        proc = subprocess.run(
            [str(binary), "--headless", "-u", str(init), "-i", "NONE",
             "--cmd", f"set directory={swapdir}//", "-S", str(probe)],
            cwd=root, env=env, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=240, check=False,
        )
    finally:
        holder.kill()
        holder.wait()
    state_file = root / "state.json"
    assert state_file.is_file(), (
        f"{binary} wrote no state (rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
    )
    return json.loads(state_file.read_text(encoding="utf-8"))


EXPECTED = {
    "exitmsg": ["[Process exited 3]"],
    "autoclosed": 1,
    # 'background' is light: bg request answers white, BEL terminated.
    "osc11_reply": [b"\x1b]11;rgb:ffff/ffff/ffff\x07".hex()],
    "swap_edit": [1, 0, "hello"],
    "w325": 1,
}


def check(got: dict) -> list[str]:
    bad = [f"{k}: expected {v!r}, got {got.get(k)!r}" for k, v in EXPECTED.items() if got.get(k) != v]
    if len(got.get("prompts", [])) != 5:
        bad.append(f"prompt marks: {got.get('prompts')}")
    # A kept count and a working operator must be told apart from lost ones.
    if not (got.get("after_next") == 3 and got.get("after_next3") == 7):
        bad.append(f"]]/3]]: {got.get('after_next')}, {got.get('after_next3')}")
    if not (got["visual_star3"][0] == 4 and got["visual_hash2"][0] == 4):
        bad.append(f"visual count: {got['visual_star3']}, {got['visual_hash2']}")
    if not (got["yank_next"][0] and got["yank_prev2"][0]):
        bad.append("y]]/y2[[ yanked nothing")
    if got["delete_next"][0] == "$ cmd0":
        bad.append("d]] deleted nothing")
    return [f"rvim {b}" for b in bad]


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    with tempfile.TemporaryDirectory(prefix="defaults-autocmds-") as td:
        base = Path(td).resolve()
        got = run_one(rvim, base / "rvim")
        ref = run_one(nvim, base / "nvim")
    return report(name, got, ref, extra_failures=check(got))


if __name__ == "__main__":
    raise SystemExit(main())

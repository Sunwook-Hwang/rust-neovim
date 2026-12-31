#!/usr/bin/env python3
"""Leaving the editor while something still holds a lambda, a partial or a Lua function ends like nvim
0.12.6: same exit code, same messages, no abort.

What the editor owns is not freed at exit. A function that is freed there needs an interpreter, and the
interpreter may already have ended, so every place that can hold a function is left with one in it here.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402

FUNCTIONS = {
    "lambda": "{-> 1}",
    "closure": "Closure()",
    "partial": "function('len', [[1]])",
    "dict function": "g:object.method",
    "lua": "v:lua.vim.deepcopy",
    "nested": "[{'a': {-> 1}}, {-> 2}]",
}
PRELUDE = """
func! Closure()
  let l:held = {'list': [1]}
  return {-> l:held}
endfunc
let g:object = {}
func! g:object.method() dict
  return self
endfunc
let g:object.me = g:object
"""
HOLDERS = {
    "g:": "let g:F = %s",
    "b:": "let b:f = %s",
    "w:": "let w:f = %s",
    "t:": "let t:f = %s",
    "t: of other tab pages": "let t:f = %s | tabnew | let t:f = %s | tabnew",
    "s:": "let s:f = %s",
    "hidden buffer": "let b:f = %s | set hidden | enew",
    "quickfix context": "call setqflist([], ' ', {'context': %s, 'items': [{'text': 'x', 'user_data': %s}]})",
    "location list context": "call setloclist(0, [], ' ', {'context': %s})",
    "timer": "call timer_start(100000, {-> %s})",
    "tag stack": "call settagstack(1, {'items': [{'tagname': 'x', 'from': [1, 1, 1, 0], 'user_data': %s}]})",
    "dict watcher": "let t:w = 1 | call dictwatcheradd(t:, 'w', {-> %s})",
    "option": "let &operatorfunc = {-> 1} | let &completefunc = {-> 2} | let &tagfunc = {-> 3} | let t:f = %s",
}
LUA_HOLDERS = {
    "vim.t": "vim.t.f = function() end",
    "vim.t nested": "vim.t.f = { a = { function() end } }",
    "vim.w vim.b vim.g": "vim.w.f = print; vim.b.f = print; vim.g.f = print",
    "keymap": "vim.keymap.set('n', 'x', function() end); vim.keymap.set('n', 'y', function() end, { buffer = true })",
    "autocommand": "vim.api.nvim_create_autocmd('User', { callback = function() end })",
    "command": "vim.api.nvim_create_user_command('Xx', function() end, { complete = function() end })",
    "on_key": "vim.on_key(function() end)",
    "decoration": "vim.api.nvim_set_decoration_provider(vim.api.nvim_create_namespace('x'), { on_win = function() end })",
    "buffer events": "vim.api.nvim_buf_attach(0, false, { on_lines = function() end, on_detach = function() end })",
    "option": "vim.o.operatorfunc = 'v:lua.vim.deepcopy'; vim.go.findfunc = 'v:lua.vim.deepcopy'",
    "ui": "vim.ui_attach(vim.api.nvim_create_namespace('u'), { ext_messages = true }, function() end)",
    "luv timer": "_G.t = vim.uv.new_timer(); _G.t:start(100000, 0, function() end)",
    "defer": "vim.defer_fn(function() end, 100000)",
}
LEAVE = {"qa": "qa!", "cquit": "cquit 3", "tabclose": "silent! tabonly! | quit!", "leave event": "au VimLeave * let t:g = {-> t:} | qa!"}


def cases() -> list[tuple[str, str]]:
    scripts = []
    for holder, text in HOLDERS.items():
        for name, function in FUNCTIONS.items():
            scripts.append((f"{holder}, {name}", PRELUDE + text.replace("%s", function)))
    for holder, text in LUA_HOLDERS.items():
        scripts.append((f"lua {holder}", f"lua {text}"))
    return [
        (f"{name}, {way}", script + "\n" + leave)
        for i, (name, script) in enumerate(scripts)
        for j, (way, leave) in enumerate(LEAVE.items())
        if way == "qa" or i % 3 == j - 1
    ]


def leave(binary: Path, base: Path, case: tuple[str, str]) -> tuple[int, str]:
    home = Path(tempfile.mkdtemp(dir=base))
    (home / "case.vim").write_text(case[1] + "\n", encoding="utf-8")
    command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", "case.vim", "-c", "cquit 9"]
    run = subprocess.run(
        command, env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=60, check=False,
    )
    return run.returncode, run.stderr.decode(errors="replace").replace(str(home), "HOME")


def main() -> int:
    binary = Path(resolve_binary(sys.argv)).resolve()
    every = cases()
    with tempfile.TemporaryDirectory(prefix="rvi-exit-held-") as tmp, ThreadPoolExecutor(3) as pool:
        got = list(pool.map(lambda case: leave(binary, Path(tmp), case), every))
        want = list(pool.map(lambda case: leave(Path(oracle_path()), Path(tmp), case), every))
    bad = [(case[0], g, w) for case, g, w in zip(every, got, want) if g != w]
    for name, g, w in bad[:40]:
        print(f"{name}\n  rvim: {g[0]} {ascii(g[1][-300:])}\n  nvim: {w[0]} {ascii(w[1][-300:])}")
    assert not bad, f"{len(bad)} of {len(every)} exits differ from nvim"
    print(f"exit_held_callbacks_parity: ok ({len(every)} exits as nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

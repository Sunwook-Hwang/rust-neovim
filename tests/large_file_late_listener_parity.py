#!/usr/bin/env python3
"""on_bytes and on_lines sizes for edits a large-file buffer saw before anybody listened (#219).

Usage: large_file_late_listener_parity.py [rvi-binary]

nvim counts the old size of an edited line twice when the line outgrew its memline block, keeps the
sum in the undo history and tells it to whoever listens at the undo, at the redo, after a reload or
in the next session. Every case runs in the pinned nvim and in rvim with the large file storage.
"""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

COMMON = r"""
local api, fn, cmd = vim.api, vim.fn, vim.cmd
local out, on = {}, false
cmd('set nomore undolevels=1000 undoreload=-1 shortmess+=F')
local function say(...) out[#out + 1] = table.concat({ ... }, ' ') end
local function listen()
  on = true
  api.nvim_buf_attach(0, false, {
    on_bytes = function(_, _, _, ...) if not on then return true end say('bytes', ...) end,
    on_lines = function(_, _, _, first, last, new, size) if not on then return true end say('lines', first, last, new, size) end,
    on_reload = function() say('reload') end,
  })
end
local function long(n, l) fn.setline(n, ('x'):rep(l or 3000)) end
local function undo(n) for _ = 1, n or 3 do cmd('silent! undo') end end
local function redo(n) for _ = 1, n or 3 do cmd('silent! redo') end end
local function finish() fn.writefile(out, 'out.txt') cmd('qa!') end
"""

# What is edited before anybody listens; undo and redo are listened to.
BEFORE = {
    "dd": "long(500) cmd('normal! 500Gdd')",
    "delete three": "long(500) cmd('499,501d')",
    "dj": "long(500) cmd('normal! 500Gd3j')",
    "first line": "long(1) cmd('1d')",
    "last line": "long(2000) cmd('$d')",
    "two long lines": "long(500) long(503) cmd('498,505d')",
    "typed": "cmd('normal! 500G3000Ay') cmd('normal! dd')",
    "substitute": "cmd([[500s/$/\\=repeat('z',3000)/]]) cmd('500d')",
    "join": "long(500) cmd('500join')",
    "join after a flush": "long(500) fn.getline(1) cmd('500join') cmd('500d')",
    "move": "long(500) cmd('500move 3') cmd('4d')",
    "set lines": "long(500) api.nvim_buf_set_lines(0, 498, 502, true, {'a', 'b'})",
    "set text": "long(500) api.nvim_buf_set_text(0, 499, 3, 501, 2, {'a', 'b'})",
    "insert, then delete": "fn.append(500, {'n', 'm'}) long(501) long(502) cmd('501,502d')",
    "delete all": "long(500) cmd('%d')",
    "filter": "long(500) cmd('499,501!sort')",
    "undone before": "long(500) cmd('500d') undo(2) redo(2)",
    "changed twice": "long(500) fn.getline(1) long(500, 5000) fn.getline(1) cmd('500d')",
    "global": "cmd([[g/7 /s/$/\\=repeat('q',900)/]]) cmd('g/3 /d')",
}
SCRIPTS = {name: f"{edit} listen() undo() redo() finish()" for name, edit in BEFORE.items()}
SCRIPTS |= {
    "listener between edit and delete": "long(500) fn.getline(1) listen() cmd('500d') undo() redo() finish()",
    "listener between edit and change": "long(500) fn.getline(1) listen() fn.append(3, 'n') long(500, 9) fn.getline(1) cmd('499,501d') undo(4) finish()",
    "listener comes and goes": "listen() long(500) cmd('500d') on = false long(600) long(601) cmd('600d') listen() long(700) cmd('700d') undo(7) redo(7) finish()",
    "reload": "long(500) cmd('500d') cmd('silent edit!') listen() undo() redo() finish()",
    "read again after a change outside": "long(500) cmd('500d') cmd('silent write') long(400) cmd('400d') cmd('silent write') cmd('set autoread')"
    " fn.system('printf \"a\\nb\\n\" >> text.txt') cmd('silent checktime') listen() undo(6) redo(6) finish()",
    "undo after a write": "long(500) cmd('500d') cmd('silent write') long(9) cmd('9d') listen() undo(4) redo(4) finish()",
    "undo file": "cmd('set undofile undodir=.') long(500) cmd('500d') long(9) cmd('9d') cmd('silent write') cmd('qa!')",
}
AFTER_UNDO_FILE = "cmd('set undofile undodir=.') cmd('silent edit text.txt') listen() undo(5) redo(5) finish()"

RANDOM = r"""
local state = SEED
local function rnd(n)
  state = state * 16807 % 2147483647
  return math.floor(state / 8) % n + 1
end
local edits = {
  function(c) local at = rnd(c) long(at, rnd(3) == 1 and rnd(9000) or rnd(300)) if rnd(2) == 1 then fn.getline(1) end end,
  function(c) cmd(('silent %dd _'):format(rnd(c))) end,
  function(c) local at = rnd(c) cmd(('silent %d,%dd _'):format(at, math.min(c, at + rnd(120)))) end,
  function(c) fn.append(rnd(c), { 'new', ('n'):rep(rnd(4000)) }) end,
  function(c) cmd(('silent! %dnormal! 2J'):format(rnd(c))) end,
  function(c) local at = rnd(c) cmd(([[silent! %d,%ds/$/\=repeat('s', line('.') * 37 %% 700)/]]):format(at, math.min(c, at + rnd(40)))) end,
  function(c) local at = rnd(c) api.nvim_buf_set_lines(0, at - 1, math.min(c, at + rnd(5)), true, { ('l'):rep(rnd(5000)), 'k' }) end,
  function(c) cmd(('silent %dmove %d'):format(rnd(c), rnd(c))) end,
  function() undo(rnd(6)) end,
  function() redo(rnd(6)) end,
}
for step = 1, 600 do
  if rnd(25) == 1 then
    if on then on = false else listen() end
  end
  local which = rnd(#edits)
  local ok = pcall(edits[which], api.nvim_buf_line_count(0))
  say('step', step, which, tostring(ok), api.nvim_buf_line_count(0))
end
on = false
fn.append(0, 'x')
listen()
undo(300)
redo(300)
finish()
"""
SCRIPTS |= {f"random {seed}": RANDOM.replace("SEED", str(seed)) for seed in range(1, 7)}


def run(binary: Path, scripts: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        text = "".join(f"line {i} {'lorem ' * (i * 7 % 9)}\n" for i in range(2000))
        (Path(tmp) / "text.txt").write_text(text)
        env = editor_env(binary, tmp, RVIM_LARGE_FILE_THRESHOLD="1")
        for number, script in enumerate(scripts):
            (Path(tmp) / "s.lua").write_text(COMMON + script)
            # The second session reads what the first one wrote.
            cmd = [str(binary), "-n", "--clean", "--headless", *(["text.txt"] if number == 0 else []), "-S", "s.lua", "-c", "cquit"]
            try:
                done = subprocess.run(cmd, env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
            except subprocess.TimeoutExpired:
                return ["TIMEOUT"]
            if done.returncode != 0:
                return [f"EXIT {done.returncode} {done.stderr[-400:]}"]
        out = Path(tmp) / "out.txt"
        return out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    fails, events = [], 0
    for name, script in SCRIPTS.items():
        scripts = [script, AFTER_UNDO_FILE] if name == "undo file" else [script]
        got, want = run(rvi, scripts), run(ORACLE, scripts)
        events += len(want)
        if not any(re.match("bytes|lines", line) for line in want):
            fails.append(f"FAIL {name}: the oracle told nothing: {want[-1:]}")
        if got != want:
            at = next((i for i, (g, w) in enumerate(zip(got, want)) if g != w), min(len(got), len(want)))
            fails.append(f"FAIL {name}, result {at}:\n  rvi ={got[at:at + 1]}\n  nvim={want[at:at + 1]}")
    print("\n".join([*fails, f"large_file_late_listener_parity: {len(SCRIPTS)} cases, {events} results, {len(fails)} failures"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())

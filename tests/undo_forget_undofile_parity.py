#!/usr/bin/env python3
"""The undo file of a tree that lost steps is written and read as nvim 0.12.6 does.

`:undo!` (one step, several, to a number, to 0), low values of 'undolevels', another change after an
undo, :earlier and :later, also in a buffer that is not the current one: what is left of the undo tree
is written, and both editors read the files of both. The text, undotree(), the messages and every
state of the tree must then be the same, and so what :undo!, undo, redo and a change do to the tree
that was read.
"""

from __future__ import annotations

import json
import random
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

DRIVE = r"""
local work = vim.fn.getcwd()
vim.cmd('set nofsync noswapfile hidden')
local cases = vim.json.decode(table.concat(vim.fn.readfile('cases.json')))
local out = io.open('out', 'a')
local function strip(entries)
  local r = {}
  for i, e in ipairs(entries) do
    r[i] = { e.seq, e.save or 0, e.newhead or 0, e.curhead or 0, e.alt and strip(e.alt) or 0 }
  end
  return r
end
local function tree()
  local t = vim.fn.undotree()
  return { t.seq_cur, t.seq_last, t.save_cur, t.save_last, t.synced, strip(t.entries) }
end
local function text() return table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '~') end
local function run(command)
  vim.v.errmsg = ''
  pcall(vim.cmd, 'silent! ' .. command)
  return (vim.v.errmsg:gsub('%): .*', ')'))
end
local function change(what) return { 'normal! ' .. what, 'let &l:undolevels = &l:undolevels' } end
local function write_case(i, case)
  local r = {}
  local buf = vim.api.nvim_get_current_buf()
  if case.away then vim.cmd('new') end
  for _, step in ipairs(case.steps) do
    vim.api.nvim_buf_call(buf, function()
      for _, command in ipairs(step:match('^[Ao]') and change(step) or { step }) do
        r[#r + 1] = { command, run(command), text(), tree() }
      end
    end)
  end
  if case.away then vim.cmd('close!') end
  vim.fn.writefile(vim.api.nvim_buf_get_lines(0, 0, -1, false), i .. '.txt')
  r[#r + 1] = run('wundo! ' .. i .. '.un')
  return r
end
local function read_case(from)
  local r = {}
  vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.fn.readfile(from .. '.txt'))
  r[1] = { run('rundo ' .. from .. '.un'), tree(), text() }
  for seq = 0, vim.fn.undotree().seq_last do r[#r + 1] = { seq, run('undo ' .. seq), text(), tree() } end
  run('rundo ' .. from .. '.un')
  for _, step in ipairs({ 'undo', 'redo', 'normal! Ax', 'let &l:undolevels = &l:undolevels', 'undo', 'undo', 'redo',
    'redo', 'earlier 2', 'later 3', 'undo!', 'undo', 'undo! 0', 'redo' }) do
    r[#r + 1] = { step, run(step), text(), tree() }
  end
  return r
end
for i = vim.g.first, #cases do
  local case = cases[i]
  vim.cmd('enew!')
  vim.cmd('setlocal undolevels=1000')
  out:write(vim.json.encode(case.from and read_case(case.from) or write_case(i, case)), '\n')
  out:flush()
  vim.cmd('bwipe!')
end
vim.cmd('qa!')
"""

# Each ends in a state that the random histories seldom have.
BY_HAND = [
    ["Aa", "Ab", "undo", "Ac", "undo!"],
    ["Aa", "Ab", "undo", "Ac", "undo", "Ad", "undo!", "undo!"],
    ["Aa", "Ab", "undo", "Ac", "undo!", "undo"],
    ["Aa", "Ab", "undo", "Ac", "undo!", "undo", "undo"],
    ["Aa", "Ab", "undo", "Ac", "undo!", "redo"],
    ["Aa", "Ab", "Ac", "undo 1", "Ad", "Ae", "undo! 1"],
    ["Aa", "Ab", "Ac", "undo 1", "Ad", "Ae", "undo! 1", "Af"],
    ["Aa", "Ab", "Ac", "undo 1", "Ad", "undo 3", "undo! 1"],
    ["Aa", "Ab", "Ac", "Ad", "undo! 0"],
    ["Aa", "Ab", "Ac", "Ad", "undo! 2"],
    ["Aa", "undo", "Ab", "undo!"],
    ["Aa", "Ab", "undo", "Ac", "setlocal undolevels=1", "Ad", "undo!"],
    ["Aa", "Ab", "undo", "Ac", "setlocal undolevels=0", "undo!"],
    ["Aa", "Ab", "undo", "Ac", "undo!", "setlocal undolevels=0", "Ad"],
    ["Aa", "Ab", "setlocal undolevels=-1", "Ac", "setlocal undolevels=1000", "Ad", "undo", "Ae", "undo!"],
    ["Aa", "Ab", "undo", "Ac", "earlier 1", "later 2", "undo!", "earlier 1", "later 1"],
]

ENTRY, HEADER = 0xF518, 0x5FD0


def parse(data: bytes) -> list[tuple[str, int, int]]:
    """(name, offset, width) of every field."""
    fields, at = [], 0

    def take(name: str, width: int) -> int:
        nonlocal at
        fields.append((name, at, width))
        at += width
        assert at <= len(data), (name, at, len(data))
        return int.from_bytes(data[at - width : at], "big")

    def text(name: str) -> None:
        if length := take(f"{name}-length", 4):
            take(name, length)

    def extra() -> None:
        while length := take("extra-length", 1):
            take("extra-kind", 1)
            take("extra-value", length)

    take("magic", 9), take("version", 2), take("hash", 32), take("line-count", 4)
    text("U-line")
    for name in ("U-lnum", "U-column", "old", "new", "cur", "heads", "seq-last", "seq-cur"):
        take(name, 4)
    take("time", 8), extra()
    while take("header-magic", 2) == HEADER:
        for name in ("next", "previous", "alternate", "alternate-previous", "sequence"):
            take(name, 4)
        for name in ("line", "column", "coladd", "virtual"):
            take(f"cursor-{name}", 4)
        take("flags", 2)
        for index in range(26 * 3 + 8):
            take("marks" if index else "first-mark", 4)
        take("time", 8), extra()
        while take("entry-magic", 2) == ENTRY:
            take("top", 4), take("bottom", 4), take("entry-line-count", 4)
            for _ in range(take("size", 4)):
                text("saved-line")
        while take("extmark-magic", 2) == ENTRY:
            take("extmark-kind", 4), take("extmark", 48)
    assert at == len(data), (at, len(data))
    return fields


def history(rnd: random.Random) -> list[str]:
    steps, made = [], 0
    if rnd.random() < 0.3:
        steps.append(f"setlocal undolevels={rnd.choice([0, 1, 2, 3, 5])}")
    for _ in range(rnd.randint(6, 26)):
        kind = rnd.random()
        if kind < 0.45 or made < 3:
            made += 1
            steps.append(rnd.choice("AAo") + rnd.choice("abcdef"))
        elif kind < 0.60:
            steps.append("undo")
        elif kind < 0.66:
            steps.append("redo")
        elif kind < 0.74:
            steps.append(f"undo {rnd.randint(0, made)}")
        elif kind < 0.80:
            steps.append(f"{rnd.choice(['earlier', 'later'])} {rnd.randint(1, 4)}")
        elif kind < 0.94:
            steps.append("undo!")
        elif kind < 0.97:
            steps.append(f"undo! {rnd.randint(0, made)}")
        else:
            steps.append(f"setlocal undolevels={rnd.choice([0, 2, 4, 1000, 1000])}")
    return steps


def answers(binary: str, work: Path, cases: list[dict], left_out: set[int] | None = None) -> list:
    """The answer to each case. nvim crashes when it forgets the first change of a buffer that has another
    branch: such a case, and only of nvim, is added to `left_out` and has no answer."""
    work.mkdir(exist_ok=True)
    (work / "cases.json").write_text(json.dumps(cases))
    (work / "drive.lua").write_text(DRIVE)
    given: list = []
    while len(given) < len(cases):
        out = work / "out"
        out.write_text("")
        done = subprocess.run([binary, "--clean", "--headless", "-n", "-i", "NONE", "--cmd",
                               f"let g:first = {len(given) + 1}", "-c", "luafile drive.lua"],
                              cwd=work, env=editor_env(binary, work), stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=120, check=False)
        given += [json.loads(line) for line in out.read_text().splitlines()]
        if len(given) < len(cases):
            assert left_out is not None, f"{binary}: exit {done.returncode} at {cases[len(given)]}"
            left_out.add(len(given))
            given.append(None)
    return given


def without_times(path: Path) -> list[tuple[str, bytes]] | None:
    if not path.exists():
        return None
    data = path.read_bytes()
    return [(name, data[at : at + width]) for name, at, width in parse(data) if name != "time"]


def first_difference(theirs: list, ours: list) -> tuple:
    return next((pair for pair in zip(theirs, ours) if pair[0] != pair[1]), (len(theirs), len(ours)))


def main() -> int:
    rvim, nvim = str(Path(sys.argv[1]).resolve()), str(oracle_path())
    rnd = random.Random(810)
    histories = BY_HAND + [history(rnd) for _ in range(350)]
    cases = [{"steps": steps, "away": number % 7 == 3} for number, steps in enumerate(histories)]
    wrong = []
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory).resolve()
        dead: set[int] = set()
        want = answers(nvim, root / "nvim", cases, dead)
        got = answers(rvim, root / "rvim", cases)
        reads, readable = [], 0
        for number, steps in enumerate(histories):
            if number in dead:
                continue
            if want[number] != got[number]:
                wrong.append(("history", steps, *first_difference(want[number], got[number])))
            theirs, ours = (without_times(root / n / f"{number + 1}.un") for n in ("nvim", "rvim"))
            if theirs != ours:
                wrong.append(("undo file", steps, *first_difference(theirs or [], ours or [])))
            if theirs:
                reads += [(steps, {"from": str(root / n / str(number + 1))}) for n in ("nvim", "rvim")]
        files = [case for _, case in reads]
        dead_reads: set[int] = set()
        want = answers(nvim, root / "r-nvim", files, dead_reads)
        got = answers(rvim, root / "r-rvim", files)
        for number, (steps, _) in enumerate(reads):
            if number in dead_reads:
                continue
            readable += want[number][0][0] == ""
            if want[number] != got[number]:
                wrong.append(("read", steps, *first_difference(want[number], got[number])))
    if wrong or len(reads) < 600 or readable < 500 or len(dead) + len(dead_reads) > 40:
        for what, steps, theirs, ours in wrong[:4]:
            print(f"{what} after {steps}\n  nvim {str(theirs)[:500]}\n  rvim {str(ours)[:500]}")
        print(f"FAIL: {len(wrong)} differ of {len(histories)} histories and {len(reads)} reads ({readable} without"
              f" a message), nvim crashed {len(dead)} and {len(dead_reads)} times")
        return 1
    print(f"PASS: {len(histories)} histories, {len(reads)} undo files read, {readable} without a message")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""The old sizes that on_lines and on_bytes report for changes, undo and redo of thousands of lines (#251, #590, #591).

Usage: deleted_size_matrix_parity.py [rvi-binary]

nvim counts every line it deletes, and counts a replaced line once more if the new text does not fit
in the 4 KiB block of the old one. So the sizes depend on which lines share a block, and that depends
on how every change before put the lines there. Each command runs in the pinned nvim and in rvim, in
the ordinary and in the large file storage, with a listener that is there before the command, comes
between the command and the undo, or comes only after undo and redo. At the end single lines grow
all over the buffer: that shows whether the lines still share the same blocks.
"""
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

COMMON = r"""
local api, fn, cmd = vim.api, vim.fn, vim.cmd
local out, on = {}, 0
cmd('set nomore undolevels=1000 undoreload=-1 shortmess+=F shiftwidth=4 noswapfile')
local function say(...) out[#out + 1] = table.concat(vim.tbl_map(tostring, { ... }), ' ') end
local function listen(utf_sizes)
  on = on + 1
  local id = on
  api.nvim_buf_attach(0, false, {
    utf_sizes = utf_sizes,
    on_bytes = function(_, _, _, ...) if on ~= id then return true end say('bytes', ...) end,
    on_lines = function(_, _, _, ...) if on ~= id then return true end say('lines', ...) end,
  })
end
local function stats() local s = api.nvim__buf_stats(0) say('left', s.dirty_bytes, s.dirty_bytes2) end
local function run(name, f) say(name) say(name, tostring(pcall(f))) stats() end
local function undo() run('undo', function() cmd('silent undo') end) end
local function redo() run('redo', function() cmd('silent redo') end) end
-- Every line that outgrows its block is counted twice.
local function grow()
  for line = 1, api.nvim_buf_line_count(0), 41 do
    fn.setline(line, fn.getline(line) .. ('g'):rep(200 + line % 300))
  end
  fn.getline(1)
  run('grow', function() cmd('silent 1,$delete _') end)
  undo()
end
local modes = {
  before = function(edit) listen() run('edit', edit) undo() redo() undo() grow() end,
  ['before, characters'] = function(edit) listen(true) run('edit', edit) undo() redo() undo() grow() end,
  between = function(edit) run('edit', edit) listen() undo() redo() undo() grow() end,
  after = function(edit) run('edit', edit) undo() redo() listen() undo() redo() grow() end,
  ['changed before'] = function(edit)
    for line = 5, 3000, 97 do fn.setline(line, ('c'):rep(line % 900)) end
    listen() run('edit', edit) undo() undo() redo() redo() undo() grow()
  end,
}
"""

EDITS = {
    "sort": "cmd('silent %sort! n')",
    "sort the middle": "cmd('silent 700,2300sort')",
    "sort without the first line": "cmd('silent 2,$sort!')",
    "shift": "cmd('silent %>')",
    "shift the middle": "cmd('silent 300,2800>>')",
    "indent operator": "cmd('silent normal! 1000G=300j')",
    "filter": "cmd('silent %!cat')",
    "filter to fewer": "cmd('silent 100,2900!head -50')",
    "filter to more": "cmd('silent 5,9!cat text.txt')",
    "put below": "cmd('silent 1,2000yank') cmd('silent 1500put')",
    "put above everything": "cmd('silent %yank') cmd('silent 0put')",
    "put over": "cmd('silent 1,1500yank') cmd('silent normal! 1000GVGp')",
    "copy": "cmd('silent 500,2500copy 3')",
    "move down": "cmd('silent 1,1500move $')",
    "move up": "cmd('silent 1500,$move 0')",
    "global delete": "cmd('silent g/7/delete _')",
    "global delete all": "cmd('silent g/^/delete _')",
    "global move": "cmd('silent 1,1500g/^/move 0')",
    "global normal": "cmd('silent g/3/normal! Ayyyyyyyyyy')",
    "global join": "cmd('silent g/9/join')",
    "substitute": r"cmd([[silent %s/a/bbbbbb/ge]])",
    "substitute adds lines": r"cmd([[silent %s/ /\r/e]])",
    "substitute joins lines": r"cmd([[silent %s/5\n/;/e]])",
    "join many": "cmd('silent 200,2600join')",
    "delete all": "cmd('silent %delete _')",
    "delete from the start": "cmd('silent 1,2900delete _')",
    "delete to the end": "cmd('silent 100,$delete _')",
    "delete the middle": "cmd('silent 3,2998delete _')",
    "case": "cmd('silent normal! 900GgU400j')",
    "block append": r'cmd([[exe "silent normal! gg0\<C-V>GAzzzz"]])',
    "block delete": r'cmd([[exe "silent normal! gg0\<C-V>G3ld"]])',
    "add to numbers": r'cmd([[exe "silent normal! ggVG7g\<C-A>"]])',
    "format": "cmd('silent normal! 100GgqG')",
    "read a file": "cmd('silent 1000read text.txt')",
    "set all lines": "local l = fn.getline(1, '$') for i = 1, #l, 3 do l[i] = l[i]:rep(2) end api.nvim_buf_set_lines(0, 0, -1, true, l)",
    "set fewer lines": "api.nvim_buf_set_lines(0, 10, 2900, true, fn.getline(1, 40))",
    "set text": "api.nvim_buf_set_text(0, 9, 0, 2799, 0, fn.getline(1, 900))",
    "set text inside of lines": "for i = 0, 2999, 41 do api.nvim_buf_set_text(0, i, 0, i, 0, { ('t'):rep(100 + i) }) end",
    "setline": "local l = fn.getline(1, '$') fn.reverse(l) fn.setline(1, l)",
    "luado": "cmd('silent luado return line:sub(3)')",
    "retab": "cmd('silent %>') cmd('silent undojoin | %retab! 7')",
    "changes in one undo step": "cmd('silent %>') cmd('silent undojoin | 400,2700sort') cmd('silent undojoin | g/4/delete _')",
}


# Other things that show whether undo really deletes the lines and puts new ones in.
SMALL = {
    # A line that undo put back is a new line: `:global` does not visit it any more (#590).
    "undo under global": r"""
for _, command in ipairs({ 'undo', 'normal! u', 'redo', 'undo | undo', 'silent! undo 2', 'earlier 2' }) do
  for _, pattern in ipairs({ '.', 'a', '[bd]' }) do
    cmd('enew!') fn.setline(1, { 'a', 'b', 'c', 'd' }) vim.o.undolevels = vim.o.undolevels
    for i = 1, 5 do cmd('%s/$/' .. i .. '/') vim.o.undolevels = vim.o.undolevels end
    cmd('silent undo')
    say(command, pattern, tostring(pcall(cmd, ('silent g/%s/%s'):format(pattern, command))), fn.string(fn.getline(1, '$')))
  end
end""",
    # The places of the lines (#591).
    "line2byte": r"""
for _, keys in ipairs({ 'ix', 'ix\ry', 'ix\27dd', 'i\r', 'yyp', 'dG' }) do
  for _, first in ipairs({ {}, { 'one' }, { 'one', '', 'three' } }) do
    cmd('enew!') fn.setline(1, first) vim.o.undolevels = vim.o.undolevels
    local function places(name) say(name, keys, fn.line2byte(1), fn.line2byte(2), fn.line2byte(3), fn.line2byte(4), fn.wordcount().bytes) end
    listen() places('start') cmd('normal! ' .. vim.api.nvim_replace_termcodes(keys, true, true, true)) places('changed')
    cmd('undo') places('undone') cmd('redo') places('redone') cmd('undo') places('undone again')
  end
end""",
}


def text() -> str:
    def line(i: int) -> str:
        if i % 7 == 0:
            return ""
        size = 5000 if i % 911 == 0 else i * 7919 % (400 if i % 50 == 0 else 60)
        return f"{'  ' * (i % 3)}abc {i * 7919 % 1000} {'é' * (i % 4)}{'x' * size}"

    return "".join(line(i) + "\n" for i in range(1, 3001))


def run(binary: Path, name: str, threshold: str | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "text.txt").write_text(text())
        loop = """
local names = vim.tbl_keys(modes)
table.sort(names)
for _, name in ipairs(names) do
  cmd('silent edit! text.txt')
  say('MODE', name)
  modes[name](function() %s end)
  cmd('bwipe!')
end
fn.writefile(out, 'out.txt')
cmd('qa!')
"""
        end = "\nfn.writefile(out, 'out.txt') cmd('qa!')"
        (Path(tmp) / "s.lua").write_text(COMMON + (SMALL[name] + end if name in SMALL else loop % EDITS[name]))
        env = editor_env(binary, tmp, LC_ALL="C", **({"RVIM_LARGE_FILE_THRESHOLD": threshold} if threshold else {}))
        cmd = [str(binary), "-n", "--clean", "--headless", "-S", "s.lua", "-c", "cquit"]
        try:
            done = subprocess.run(cmd, env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=150)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        if done.returncode != 0:
            return [f"EXIT {done.returncode} {done.stderr[-400:]}"]
        return (Path(tmp) / "out.txt").read_text().splitlines()


def compare(rvi: Path, name: str) -> tuple[int, list[str]]:
    want = run(ORACLE, name, None)
    fails = []
    if name in EDITS and not any(line.startswith("lines") for line in want) or len(want) < 2:
        fails.append(f"FAIL {name}: the oracle told nothing: {want[-1:]}")
    for storage, threshold in (("ordinary", None), ("large file", "1")):
        got = run(rvi, name, threshold)
        if got != want:
            at = next((i for i, (g, w) in enumerate(zip(got, want)) if g != w), min(len(got), len(want)))
            mode = next((line for line in reversed(want[: at + 1]) if line.startswith("MODE")), "")
            step = next((line for line in reversed(want[:at]) if re.fullmatch("edit|undo|redo|grow", line)), "")
            fails.append(f"FAIL {name}, {storage}, {mode}, {step}, result {at}:\n  rvi ={got[at:at + 1]}\n  nvim={want[at:at + 1]}")
    return len(want), fails


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    names = [name for name in (*EDITS, *SMALL) if len(sys.argv) < 3 or re.search(sys.argv[2], name)]
    with ThreadPoolExecutor(3) as pool:
        done = list(pool.map(lambda name: compare(rvi, name), names))
    fails = [fail for _, some in done for fail in some]
    print("\n".join([*fails, f"deleted_size_matrix_parity: {2 * len(names)} cases, {sum(n for n, _ in done)} results, {len(fails)} failures"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())

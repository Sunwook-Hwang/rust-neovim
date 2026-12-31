#!/usr/bin/env python3
"""The byte where a line starts, after every kind of change (#769), and of a new buffer that is emptied again.

Usage: line_start_memory_parity.py [rvi-binary]

The start of the line that was read last is remembered, and a change must not leave it behind for
another line: listeners get the byte of a change from it (tree-sitter and LSP clients follow the text
with it). Random changes of every kind (API, functions, Ex and Normal mode commands, undo and redo, in
all file formats, with and without a last line end) go with random reads that fill the memory.
nvim_buf_get_offset() and line2byte() have to give what the text itself says. Every on_bytes and on_lines
event is the one of nvim, but its start byte may also be what the text says: nvim remembers a wrong one
in the cases of #769.
"""
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SEEDS = 24

# The case of the report: line 3 is read, then its start is asked for, then line 1 changes.
FIRST = r"""
local api, fn = vim.api, vim.fn
api.nvim_buf_set_lines(0, 0, -1, false, { 'abcd', 'efg', 'hij' }) fn.setline(1, 'abc')
local starts = {}
api.nvim_buf_attach(0, false, { on_bytes = function(_, _, _, _, _, start) starts[#starts + 1] = start end })
for _ = 1, 2 do
  fn.getline(3) fn.line2byte(3)
  api.nvim_buf_set_text(0, 0, 0, 0, 0, { 'q' })
  starts[#starts + 1] = api.nvim_buf_get_offset(0, 0)
end
io.write(table.concat(starts, ' '), '\nend\n')
"""

RANDOM = r"""
local api, fn = vim.api, vim.fn
local seed = tonumber(arg[1])
local function rnd(n) seed = (seed * 1103515245 + 12345) % 2147483648 return math.floor(seed / 65536) % n end
local function pick(t) return t[rnd(#t) + 1] end
local parts = { '', 'a', 'é漢', 'x y', 'q\0r', '\195', '\t', 'ABCdef', ('z'):rep(40), ('é'):rep(700), ('ab '):rep(1700) }
local function text() return pick(parts) .. pick(parts) end
local ns = api.nvim_create_namespace('o')
local events, bad, step, name = {}, {}, 0, ''
local shadow
local function start_of(lines, row) local n = 0 for i = 1, row do n = n + #lines[i] + 1 end return n end
local function check(when)
  local lines = api.nvim_buf_get_lines(0, 0, -1, true)
  local n = #lines
  local empty = n == 1 and lines[1] == '' and fn.line2byte(1) == -1
  local order = {}
  for i = 0, n do order[i + 1] = rnd(3) == 0 and rnd(n + 1) or i end
  for _, row in ipairs(order) do
    if rnd(4) == 0 then fn.getline(rnd(n) + 1) end
    if rnd(6) == 0 then fn.line2byte(rnd(n) + 1) end
    if rnd(9) == 0 then vim.cmd('silent! normal! ' .. pick { 'gg', 'G', 'j', 'k', '$' }) end
    local got = api.nvim_buf_get_offset(0, row)
    local want = start_of(lines, row)
    if row == n and not vim.bo.endofline and (vim.bo.binary or not vim.bo.fixendofline) then want = want - 1 end
    if got ~= want and not (empty and row == 1) then bad[#bad + 1] = ('%d %s %s: offset %d = %d, text %d'):format(step, name, when, row, got, want) end
    if row < n and not empty then
      local dos = vim.bo.fileformat == 'dos' and not vim.bo.binary and row or 0
      local l = fn.line2byte(row + 1)
      if l ~= start_of(lines, row) + 1 + dos then bad[#bad + 1] = ('%d %s %s: line2byte %d = %d'):format(step, name, when, row + 1, l) end
    end
  end
end
local function normal(keys) vim.cmd('silent! normal! ' .. api.nvim_replace_termcodes(keys, true, true, true)) end
local function row() return rnd(fn.line('$')) end
local function len(r) return #api.nvim_buf_get_lines(0, r, r + 1, true)[1] end
local ops = {
  set_lines = function() local a = row() local b = math.min(a + rnd(4), fn.line('$')) local t = {} for i = 1, rnd(4) do t[i] = text() end api.nvim_buf_set_lines(0, a, b, true, t) end,
  set_text = function() local a = row() local b = math.min(a + rnd(3), fn.line('$') - 1) local c, d = rnd(len(a) + 1), rnd(len(b) + 1) if a == b and d < c then c, d = d, c end
    local t = {} for i = 1, 1 + rnd(3) do t[i] = text() end api.nvim_buf_set_text(0, a, c, b, d, t) end,
  setline = function() local t = {} for i = 1, 1 + rnd(3) do t[i] = text():gsub('%z', '') end fn.setline(row() + 1, t) end,
  append = function() fn.append(pick { 0, row(), row() + 1 }, { 'one', '', (text():gsub('%z', '')) }) end,
  delete = function() local a = row() + 1 vim.cmd('silent ' .. a .. ',' .. math.min(a + rnd(4), fn.line('$')) .. 'delete') end,
  put = function() normal(pick { 'yyp', 'yyP', '2yy3p', 'ylp', 'y$P', 'vjyp', 'Vjp', '<C-v>jy3p' }) end,
  join = function() normal(pick { 'J', '3J', 'gJ', '5gJ' }) end,
  insert = function() normal(pick { 'iab<Esc>', 'Aé<Esc>', 'o<Esc>', 'Oq<CR>r<CR><CR><Esc>', 'i<CR><Esc>', 'I<BS><BS>k<Esc>', 'S<Esc>', 'cwhey<Esc>', 'Rxyz<CR>q<Esc>', 'ia<Up><Down>b<Esc>', '3ix<CR><Esc>', 'A<Del><Del><Esc>', 'i<C-u><C-w><Esc>' }) end,
  edit = function() normal(pick { 'x', 'X', 'D', '~', 'rZ', 'r<CR>', '5~', 'dw', 'd3w', 'gUU', '>>', '<<', '<C-a>', 'dj', 'dk', 'dgg', 'gwip', 'g??', 'vjd', '<C-v>jd', '<C-v>jIqq<Esc>', '<C-v>j$Aqq<Esc>', '.' }) end,
  undo = function() for _ = 1, 1 + rnd(3) do vim.cmd('silent! undo') end end,
  redo = function() for _ = 1, 1 + rnd(3) do vim.cmd('silent! redo') end end,
  sub = function() vim.cmd(pick { [[silent! %s/a/bb/g]], [[silent! %s/z\+/\=len(submatch(0))/]], [[silent! %s/x/\r/]], [[silent! %s/\n//]], [[silent! %s/$/!/]], [[silent! s/./&&/g]], [[silent! g/^$/d]], [[silent! g/a/normal! x]], [[silent! g/a/s/a/c/ | s/c/d\r/]], [[silent! %s/b/\=line2byte(line('.'))/e]] }) end,
  lines = function() vim.cmd('silent! ' .. (row() + 1) .. pick { 'move 0', 'move $', 'copy 0', 'copy $', 'join', 'delete', '>', 'left', 'center 80', ',$sort', ',+2luado return line .. "l"', ',$normal! Ax', '!cat', 'read !echo a' }) end,
  format = function() vim.bo.fileformat = pick { 'dos', 'unix', 'mac' } end,
  eol = function() vim.bo.endofline = rnd(2) == 0 vim.bo.fixendofline = rnd(2) == 0 vim.bo.binary = rnd(4) == 0 end,
  mark = function() local r = row() api.nvim_buf_set_extmark(0, ns, r, 0, { end_row = r, end_col = len(r) }) end,
  all = function() if rnd(6) == 0 then vim.cmd('silent %delete _') end end,
}
local names = vim.tbl_keys(ops) table.sort(names)
local STEPS = 60
for round = 1, 6 do
  vim.cmd('silent! enew!') vim.o.undolevels = 1000 vim.o.report = 9999 vim.o.more = false vim.bo.swapfile = false
  local t = {} for i = 1, pick { 1, 1, 3, 30, 300 } do t[i] = text() end api.nvim_buf_set_lines(0, 0, -1, true, t)
  local listen = round % 3 ~= 0
  if listen then api.nvim_buf_attach(0, false, { utf_sizes = round % 2 == 0,
    on_bytes = function(_, _, _, r, c, off, ...)
      local l = api.nvim_buf_get_lines(0, 0, r, false)
      local want = #l == r and start_of(l, r) + c or -1
      events[#events + 1] = ('%d %s bytes %d %d %s'):format(step, name, off, want, table.concat({ r, c, ... }, ',')) end,
    on_lines = function(_, _, _, ...) events[#events + 1] = ('%d %s lines %s'):format(step, name, table.concat({ ... }, ',')) end }) end
  for _ = 1, STEPS do
    step = step + 1
    if api.nvim_buf_get_offset(0, fn.line('$')) > 2e5 then vim.cmd('silent! 2,$d') end
    api.nvim_win_set_cursor(0, { row() + 1, 0 }) normal(pick { '0', '$', 'w', 'l' })
    local what = rnd(5)
    if what == 1 then fn.getline(3) fn.line2byte(3) elseif what == 2 then api.nvim_buf_get_offset(0, row()) elseif what == 3 then fn.getline(row() + 1) end
    name = names[rnd(#names) + 1]
    local ok, e = pcall(ops[name]) if not ok then events[#events + 1] = step .. ' ' .. name .. ' error ' .. tostring(e) end
    vim.cmd('let &undolevels=&undolevels')
    if rnd(2) == 0 then check('after') end
  end
  check('end')
  events[#events + 1] = 'text ' .. fn.sha256(table.concat(api.nvim_buf_get_lines(0, 0, -1, true), '\n'))
end
for _, l in ipairs(bad) do io.write('wrong ', l, '\n') end
for _, l in ipairs(events) do io.write('event ', l, '\n') end
io.write('end\n')
"""

# A new buffer that has text and is emptied again: whether line 1 has a start depends on what wrote the line to its block.
EMPTIED = r"""
local api, fn, seed = vim.api, vim.fn, 1
local function pick(list) seed = (seed * 1103515245 + 12345) % 2147483648 return list[math.floor(seed / 65536) % #list + 1] end
local function keys(text) return function() api.nvim_feedkeys(api.nvim_replace_termcodes(text, true, true, true), 'tx', false) end end
local ops = {
  function() fn.setline(1, '') end, function() fn.setline(1, 'abc') end, keys 'iabc<Esc>', keys 'A<BS><BS><BS><BS><Esc>', keys 'A<C-u><C-u><Esc>',
  keys 'dd', keys '0x', keys '0D', keys 'cc<Esc>', keys 'u', keys '<C-r>', keys 'o<Esc>', keys 'ggJ', keys 'p',
  function() return fn.line2byte(1) end, function() return fn.line2byte(2) end, function() return fn.byte2line(1) end,
  function() return api.nvim_buf_get_offset(0, 0) end, function() return fn.getline(1) end, function() return fn.wordcount().bytes end,
  function() api.nvim_buf_set_text(0, 0, 0, 0, 0, { 'z' }) end, function() api.nvim_buf_set_text(0, 0, 0, 0, math.min(1, #fn.getline(1)), { '' }) end,
  function() api.nvim_buf_set_lines(0, 0, -1, false, {}) end, function() vim.cmd('silent! %d') end, function() vim.cmd('silent! undo 0') end,
}
vim.o.showmode = false
local sizes = { 1, 2, 3, 4, 5, 6, 7, 8 }
for case = 1, 1500 do
  vim.cmd('silent enew!')
  local got = {}
  for _ = 1, pick(sizes) do
    _G.op = pick(ops)
    vim.cmd('silent! lua _, op = pcall(op)')
    got[#got + 1] = tostring(op)
  end
  io.write(case, ' ', table.concat(got, ' '), ' end ', fn.line2byte(1), ' ', fn.line2byte(2), ' ', fn.line2byte(3), ' ', fn.byte2line(1), ' ', fn.wordcount().bytes, '\n')
  vim.cmd('silent bwipe!')
end
io.write('end\n')
"""


def run(binary: Path, script: str, *args: str) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        path = Path(home) / "case.lua"
        path.write_text(script)
        command = [binary, "--headless", "--clean", "-n", "-i", "NONE", "-l", path, *args]
        done = subprocess.run(
            list(map(str, command)), env=editor_env(ROOT, home), cwd=home, stdin=subprocess.DEVNULL,
            capture_output=True, timeout=120,
        )
    lines = (done.stdout + done.stderr).decode("utf-8", "replace").split("\n")
    lines = [line for line in lines if line]
    if done.returncode or not lines or lines[-1] != "end":
        raise SystemExit(f"FAIL {binary} {args}: exit code {done.returncode}, {lines[-3:]}")
    return lines


def same(got: str, want: str) -> bool:
    if got == want:
        return True
    a, b = got.split(" "), want.split(" ")
    # event STEP NAME bytes START TEXT_START REST
    return len(a) == len(b) == 7 and a[3] == "bytes" and a[4] == a[5] and a[:4] + a[5:] == b[:4] + b[5:]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    failures = []
    first = run(binary, FIRST)
    if first != ["0 0 0 0", "end"]:
        failures.append(f"changes of line 1 after a look at line 3: {first}")
    for got, want in zip(run(binary, EMPTIED), run(ORACLE, EMPTIED), strict=True):
        if got != want:
            failures.append(f"an emptied buffer: {got}\n  nvim: {want}")
    events = 0
    with ThreadPoolExecutor(max_workers=4) as pool:
        jobs = [
            (seed, pool.submit(run, binary, RANDOM, str(seed)), pool.submit(run, ORACLE, RANDOM, str(seed)))
            for seed in range(1, SEEDS + 1)
        ]
        for seed, mine, theirs in jobs:
            mine, theirs = mine.result(), theirs.result()
            failures += [f"seed {seed}: {line[:200]}" for line in mine if line.startswith("wrong ")]
            mine, theirs = ([line for line in lines if line.startswith("event ")] for lines in (mine, theirs))
            events += len(mine)
            if len(mine) != len(theirs):
                failures.append(f"seed {seed}: {len(mine)} events, nvim {len(theirs)}")
            for got, want in zip(mine, theirs):
                if not same(got, want):
                    failures.append(f"seed {seed}: {got[:200]}\n  nvim: {want[:200]}")
                    break
    for failure in failures[:20]:
        print("FAIL", failure)
    print(f"line_start_memory_parity: {SEEDS} runs, {events} events, {len(failures)} failures")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

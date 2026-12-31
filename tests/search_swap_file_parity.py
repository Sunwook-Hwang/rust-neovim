#!/usr/bin/env python3
"""Searches in a buffer with an open swap file give what nvim 0.12.6 gives.

The block scan (`storage::parallel_search`) reads the text of whole memfile blocks. With a swap file
those blocks can leave memory, which `mf_release_all()` does here on demand: before a search, between
two edits, and from code that runs while a search, `:s`, `:g` or `:vimgrep` is going on.

  search_swap_file_parity.py <rvim>
"""

from __future__ import annotations

import json
import random
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, runtime_for, same_directory

PROBE = r"""
local fn, cmd = vim.fn, vim.cmd
local ffi = require('ffi')
ffi.cdef('bool mf_release_all(void);')
local out = {}
local tag = ''
local evictions = 0
function Evict()
  evictions = evictions + (ffi.C.mf_release_all() and 1 or 0)
  return 0
end
local function text() return fn.sha256(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n')) end
local function note(name, f)
  vim.v.errmsg = ''
  local ok, result = pcall(f)
  out[#out + 1] = { tag .. name, ok, result == nil and vim.NIL or (ok and result or tostring(result):gsub('^.-:%d+: ', '')),
    fn.getcurpos(), vim.v.errmsg, fn.line('$') }
end
local function at(line) fn.cursor(line, 1) end
local function keys(k) vim.api.nvim_feedkeys(vim.keycode(k), 'xt', false) end
-- The swap file is written and every block that is not in use leaves memory.
local function evicted() cmd('silent! preserve'); Evict() end

local patterns = {
  'needle_one', [[\cNEEDLE_one]], [[needle_\(one\|two\)]], [[^needle_one]], [[needle_two$]], [[two\nline]],
  'absent_text', '한글_타겟', 'é', [[e\%u301]], [[\%xff]], [[x\%x00y]], [[\<two\>]], [[l\+ine 77\d]], [[\cK]], '$',
}
local function searches()
  local last = fn.line('$')
  for _, pat in ipairs(patterns) do
    for _, flags in ipairs({ 'w', 'bw', 'W', 'bW', 'eW', 'cnW' }) do
      for _, line in ipairs({ 1, math.max(1, math.floor(last / 2)), last }) do
        note(('search %s %s %d'):format(pat, flags, line), function() at(line); return fn.searchpos(pat, flags) end)
      end
    end
    note('stop ' .. pat, function() at(1); return fn.search(pat, 'W', math.floor(last * 2 / 3)) end)
    note('timeout ' .. pat, function() at(1); return fn.search(pat, 'W', 0, 60000) end)
    note('count ' .. pat, function() at(1); return fn.searchcount({ pattern = pat, maxcount = 0, timeout = 0 }) end)
    note('gn ' .. pat, function() return fn.execute('%s/' .. pat .. '/x/gne') end)
    note('g ' .. pat, function() return fn.sha256(fn.execute('g/' .. pat .. '/=')) end)
    note('every ' .. pat, function()
      at(1)
      local hits = {}
      while #hits < 300 do
        local hit = fn.searchpos(pat, 'W')
        if hit[1] == 0 then break end
        hits[#hits + 1] = hit
      end
      return fn.sha256(vim.json.encode(hits))
    end)
  end
  note('v', function() return fn.sha256(fn.execute('v/line/=')) end)
  note('n N * #', function()
    at(1); fn.setreg('/', 'needle_one')
    local seen = {}
    for _, k in ipairs({ 'n', 'n', '3n', 'N', 'N', 'N', '*', 'n', '#', 'n', 'gg0gn<Esc>', 'G$gN<Esc>', '2N' }) do
      pcall(cmd, 'normal! ' .. vim.keycode(k)); seen[#seen + 1] = fn.getcurpos()
    end
    return seen
  end)
end
local function changes()
  for _, c in ipairs({ '%s/needle_one/N/g', [[%s/needle_\(one\|two\)/<\1>/]], '%s/^line/L/', 'g/needle_two/d', 'g/needle_one/s//M/|m0',
    'g/needle_two/t.', 'v/line/d', [[%s/two\nline/J/]], [[g/needle_one/normal! Ax]], }) do
    note(c, function()
      local message = fn.execute(c)
      local after = text()
      pcall(cmd, 'silent undo')
      return { message, after, text() }
    end)
  end
end
-- Code that runs in the middle and makes the blocks leave memory.
local function callbacks()
  fn.setreg('/', 'needle_one')
  note('skip expression', function()
    at(1)
    return fn.searchpair('needle_one', '', 'needle_two', 'W', 'v:lua.Evict() + (line(".") % 3 == 0)')
  end)
  note('skip expression backward', function()
    at(fn.line('$'))
    return fn.searchpairpos('needle_one', '', 'needle_two', 'bW', 'v:lua.Evict()')
  end)
  note('search skip', function() at(1); return fn.searchpos('needle_one', 'W', 0, 0, 'v:lua.Evict() + line(".") < 900') end)
  note('replacement expression', function()
    cmd([[%s/needle_one/\='R' .. v:lua.Evict() .. line('.')/g]]); local after = text(); cmd('silent undo'); return { after, text() }
  end)
  note('global command', function()
    cmd([[g/needle_two/call v:lua.Evict() | s/two/2/ | call search('needle_one', 'W') | call v:lua.Evict()]])
    local after = text(); cmd('silent undo'); return { after, text() }
  end)
  note('confirm', function()
    at(1); keys(':%s/needle_one/C/gc<CR>ynyl'); local after = text(); cmd('silent undo'); return after
  end)
  note('incsearch', function()
    cmd('autocmd CmdlineChanged / call v:lua.Evict()')
    at(1); keys('/needle_o<C-g><C-g><C-t>ne<CR>'); local first = fn.getcurpos()
    keys('?needle_t<C-g><C-g><CR>'); cmd('autocmd! CmdlineChanged')
    return { first, fn.getcurpos(), fn.getreg('/') }
  end)
  note('global leaves the buffer', function()
    local buf = vim.api.nvim_get_current_buf()
    local ok, err = pcall(cmd, 'g/needle_one/enew')
    local name = fn.bufname(); cmd('buffer! ' .. buf); return { ok, err, name, text() }
  end)
end
local function swap_is_open() return fn.filereadable(fn.swapname('%')) == 1 end

local function matrix(file, full)
  tag = file .. ': '
  cmd('silent edit! ' .. file)
  note('swap file', swap_is_open)
  searches()
  tag = file .. ' evicted: '; evicted(); searches()
  if not full then return end
  tag = file .. ' changed: '
  changes(); callbacks()
  -- Every kind of change, each followed by a search over blocks that had left memory.
  local last = fn.line('$')
  local steps = {
    { 'replace', function() fn.setline(1500, 'a needle_one') end }, { 'head', function() fn.append(0, 'needle_two at the head') end },
    { 'middle', function() fn.append(math.floor(last / 2), { 'needle_one middle', 'x' }) end },
    { 'tail', function() fn.append(fn.line('$'), 'tail needle_two') end }, { 'delete', function() cmd('silent 40,900d') end },
    { 'join', function() cmd('silent 100,140join') end }, { 'long line', function() fn.setline(700, ('y'):rep(70000) .. 'needle_one') end },
    { 'undo', function() cmd('silent undo') end }, { 'redo', function() cmd('silent redo') end },
    { 'undo all', function() cmd('silent undo 0') end }, { 'redo all', function() cmd('silent redo') end },
    { 'typed', function() at(1300); keys('Aneedle_one<Esc>') end },
    { 'write', function() cmd('silent write') end }, { 'edit!', function() cmd('silent edit!') end },
    { 'unload', function() cmd('silent write'); cmd('enew | silent bunload #'); cmd('silent buffer! #') end },
  }
  for _, evict in ipairs({ false, true }) do
    for _, step in ipairs(steps) do
      tag = ('%s %s%s: '):format(file, step[1], evict and ' evicted' or '')
      note('step', function() step[2](); if evict then evicted() end; return text() end)
      for _, pat in ipairs({ 'needle_one', 'needle_two$', [[\cNEEDLE_TWO]], [[needle_\(one\|two\) \?mi]], 'absent_text' }) do
        note(pat, function()
          at(1); local forward = fn.searchpos(pat, 'W'); at(fn.line('$'))
          return { forward, fn.searchpos(pat, 'bW'), fn.searchcount({ pattern = pat, maxcount = 0, timeout = 0 }), fn.execute('%s/' .. pat .. '/x/gne') }
        end)
      end
      if evict then note('text', text) end
    end
  end
  tag = file .. ' recover: '
  note('recover', function()
    fn.setline(1200, 'unwritten needle_one'); cmd('silent preserve')
    fn.writefile(fn.readblob(fn.swapname('%')), 'copy.swp', 'b')
    cmd('silent! recover! copy.swp'); return { fn.getline(1200), text() }
  end)
  searches(); evicted(); searches()
end

-- The end of the swap file is gone: only a search that gets there says so.
local function damaged(file)
  cmd('silent edit! ' .. file); evicted()
  local swap = fn.swapname('%'); local bytes = fn.readblob(swap)
  fn.writefile(fn.readblob(swap, 0, math.floor(#bytes / 2)), swap, 'b'); Evict()
  tag = 'damaged: '
  for _, pat in ipairs({ 'needle_one', [[needle_\(one\|two\)]], 'line 2900 ', 'absent_text' }) do
    note(pat, function() at(1); return fn.searchpos(pat, 'W') end)
  end
  cmd('silent! bwipeout!')
end

local function run()
  vim.o.swapfile, vim.o.hidden, vim.o.updatecount = true, true, 200
  vim.o.shortmess = vim.o.shortmess .. 'A'
  local files = vim.json.decode(vim.env.FILES)
  if vim.env.BIG then
    tag = 'big: '
    cmd('silent edit! ' .. files[1]); note('swap file', swap_is_open)
    for _ = 1, 2 do
      for _, pat in ipairs({ 'needle_first', 'needle_last', 'needle_middle', 'absent_text', [[\cNEEDLE_MIDDLE]] }) do
        note(pat, function()
          at(1); local forward = fn.searchpos(pat, 'W'); at(fn.line('$'))
          return { forward, fn.searchpos(pat, 'bW'), fn.execute('%s/' .. pat .. '/x/gne'), fn.execute('g/' .. pat .. '/=') }
        end)
      end
      evicted()
    end
  else
    for i, file in ipairs(files) do matrix(file, i <= 2) end
    fn.writefile(fn.readblob(files[1]), 'damaged.txt', 'b')
    damaged('damaged.txt')
    tag = 'vimgrep: '
    cmd('autocmd BufReadPre * call v:lua.Evict()')
    for _, how in ipairs({ '/needle_one/gj', [[/\cneedle_two/j]], '/absent_text/j', [[/two\nline/j]] }) do
      note(how, function()
        cmd('silent vimgrep ' .. how .. ' ' .. table.concat(files, ' '))
        local list = fn.getqflist()
        return { #list, fn.sha256(vim.json.encode(vim.tbl_map(function(e) return { fn.bufname(e.bufnr), e.lnum, e.col, e.end_col, e.text } end, list))) }
      end)
    end
  end
  assert(evictions > 0, 'no block left memory')
end
local ok, err = xpcall(run, debug.traceback)
local file = assert(io.open('result.json', 'w'))
file:write(vim.json.encode({ out = out, error = ok and vim.NIL or err }))
file:close()
cmd('qa!')
"""


def text_files(directory: Path) -> list[str]:
    """Files of every shape: plain, multibyte and invalid text, lines longer than a block, tiny."""
    pick = random.Random(7)
    plain, mixed = [], []
    for n in range(1, 6001):
        line = f"line {n} filler text {n % 97}"
        if n % 401 == 0:
            line = f"needle_one {line}"
        elif n % 577 == 0:
            line += " needle_two"
        plain.append(line.encode())
        extra = pick.choice([b"", b"", b"", "한글 텍스트".encode(), "é".encode(), b"x\0y", b"\xff raw", "e\u0301".encode()])
        if n % 1500 == 0:
            extra = b"z" * 20000 + b" needle_one \xc1\xae"
        if n == 4000:
            extra = "한글_타겟 \u212a".encode()
        mixed.append(line.encode() + b" " + extra)
    shapes = {
        "plain.txt": b"\n".join(plain) + b"\n",
        "mixed.txt": b"\n".join(mixed),
        "one.txt": b"needle_one\n",
        "empty.txt": b"",
        "long.txt": b"a" * 300_000 + b" needle_one " + b"b" * 300_000 + b" needle_two\nline\n",
    }
    for name, data in shapes.items():
        (directory / name).write_bytes(data)
    return list(shapes)


def big_file(directory: Path) -> list[str]:
    """More text than one batch of the scan holds, in a buffer whose lines are in blocks."""
    lines = 900_000
    named = {30: "needle_first", lines // 2: "needle_middle", lines - 9: "needle_last"}
    (directory / "big.txt").write_text(
        "".join(f"{named.get(n, 'line')} {n} some filler text for the scan to pass\n" for n in range(lines))
    )
    return ["big.txt"]


def probe(binary: Path, make, **extra: str) -> list:
    with same_directory() as directory:
        files = make(directory)
        (directory / "probe.lua").write_text(PROBE, encoding="utf-8")
        run = subprocess.run(
            [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", "probe.lua"],
            cwd=directory,
            env=editor_env(binary, VIMRUNTIME=str(runtime_for(binary)), FILES=json.dumps(files), **extra),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=240,
        )
        result = directory / "result.json"
        if run.returncode or not result.exists():
            raise SystemExit(f"FAIL: {binary} ended with {run.returncode}: {run.stderr[-2000:]!r}")
        answer = json.loads(result.read_text(encoding="utf-8", errors="surrogateescape"))
        if answer["error"]:
            raise SystemExit(f"FAIL: {binary}: {answer['error']}")
        return answer["out"]


def main() -> int:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    rvim = Path(sys.argv[1]).resolve()
    oracle = Path(oracle_path())
    big = {"BIG": "1", "RVIM_LARGE_FILE_THRESHOLD": "1000000000"}
    failures = checks = 0
    for make, extra in ((text_files, {}), (big_file, big)):
        want = probe(oracle, make, **extra)
        checks += len(want)
        for threads in ("1", "4"):
            got = probe(rvim, make, RVIM_SEARCH_THREADS=threads, **extra)
            wrong = [(w, g) for w, g in zip(want, got) if w != g]
            failures += len(wrong) + abs(len(want) - len(got))
            for w, g in wrong[:8]:
                print(f"FAIL threads={threads}\n  nvim {str(w)[:600]}\n  rvim {str(g)[:600]}")
    print(f"{'FAIL' if failures else 'PASS'} search_swap_file_parity: {checks} results, {failures} differences")
    return int(failures != 0)


if __name__ == "__main__":
    raise SystemExit(main())

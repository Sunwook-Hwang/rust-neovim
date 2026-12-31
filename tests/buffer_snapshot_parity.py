#!/usr/bin/env python3
"""A `BufferSnapshot` has the text of the buffer as nvim 0.12.6 shows it, and keeps it.

The same edits run in rvim and in nvim, on files of every shape, with a swap file. After each edit rvim takes
a snapshot, which another thread reads: it must be what the buffer gives, and that must be what nvim has.
All snapshots stay until the buffer is wiped out and must not change. Needs an editor with the test hooks
(`cargo build --release -p rvi --features reovim-core/selftest`), as `run_script_tests.py` does.

  buffer_snapshot_parity.py <rvim>
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, runtime_for, same_directory
from run_script_tests import has_selftest

PROBE = r"""
local fn, cmd, api = vim.fn, vim.cmd, vim.api
local hook = vim._rvi_selftest
require('ffi').cdef('bool mf_release_all(void);')
local evictions, out, wrong, taken, tag, kept = 0, {}, {}, 0, '', {}
local function evicted() cmd('silent! preserve'); if require('ffi').C.mf_release_all() then evictions = evictions + 1 end end
local function bytes(text) return fn.iconv(text, 'utf-8', 'latin1') end
local function bad(name, what) if #wrong < 20 then wrong[#wrong + 1] = tag .. name .. ': ' .. what end end
-- The parts of a kept snapshot: tick, count, format, newline, and the text with a NUL in front of each line.
local function read(index)
  local all = hook('snapshot_read ' .. index)
  local head, text = all:match('^(%Z*)(.*)$')
  local tick, count, format, newline = head:match('^(%d+) (%d+) (%a+) (%a+) %d+$')
  local raw = {}
  for from = 1, #text, 1e6 do raw[#raw + 1] = text:sub(from, from + 1e6 - 1) end
  text = table.concat(raw):gsub('\195([\128-\191])', function(c) return string.char(c:byte() + 64) end):gsub('\194([\128-\191])', '%1')
  return { tonumber(tick), tonumber(count), format:lower(), newline == 'true' }, text
end
-- With a NL for each NUL, as a snapshot has them.
local function lines() return fn.getline(1, '$') end
local function note(name)
  local now = '\0' .. table.concat(lines(), '\0')
  out[#out + 1] = { tag .. name, fn.sha256((now:gsub('%z', '\1'))), fn.line('$'), vim.bo.ff, #now }
  return now
end
-- `see` is called where an edit can be under way: the snapshot comes first, because reading the lines ends that.
local function see(name)
  local took = hook and hook('snapshot_take')
  local now = note(name)
  if not hook then return end
  if took == 'none' then return bad(name, 'no snapshot') end
  taken = taken + 1
  local head, text = read(#kept)
  kept[#kept + 1] = { name, fn.sha256((text:gsub('%z', '\1'))) }
  if text ~= now then bad(name, ('the text differs: %d bytes, not %d'):format(#text, #now)) end
  local format = vim.bo.binary and 'unix' or vim.bo.ff
  if not vim.deep_equal({ head[1], head[2], head[3] }, { vim.b.changedtick, fn.line('$'), format }) then bad(name, vim.inspect(head)) end
  cmd('silent keepalt noautocmd write! ++p copy.out')
  local written = fn.readblob('copy.out')
  local last = #written > 0 and written:byte(-1)
  if #written > 0 and head[4] ~= (last == 10 or (format == 'mac' and last == 13)) then bad(name, 'the last line break') end
end
local function unchanged(when)
  for index, old in ipairs(kept) do
    local _, text = read(index - 1)
    if fn.sha256((text:gsub('%z', '\1'))) ~= old[2] then bad(old[1], 'the snapshot changed, seen ' .. when) end
  end
end
local function keys(k) api.nvim_feedkeys(vim.keycode(k), 'xt', false) end
function See(name) see(name) return '' end

local function edits()
  local function last() return fn.line('$') end
  local function middle() return math.max(1, math.floor(last() / 2)) end
  local function at(line) fn.cursor(line, 1) end
  return {
    { 'read', function() end },
    { 'insert head', function() fn.append(0, { 'new head', '', 'second' }) end },
    { 'insert middle', function() fn.append(middle(), { 'new middle', 'x\ny' }) end },
    { 'insert end', function() fn.append(last(), 'new end') end },
    { 'typed', function() at(middle()) keys([[otyped<Cmd>call v:lua.See('while typing')<CR> on<Cmd>call v:lua.See('typing on')<CR><Esc>]]) end },
    { 'typed change', function() at(middle()) keys([[ccother<Cmd>call v:lua.See('in cc')<CR><BS><BS><CR>line<Cmd>call v:lua.See('in cc, two lines')<CR><Esc>]]) end },
    { 'delete head', function() at(1) cmd('normal! dd') end },
    { 'delete middle', function() at(middle()) cmd('normal! 3dd') end },
    { 'delete end', function() at(last()) cmd('normal! dd') end },
    { 'delete, then put', function() at(1) cmd('normal! 2yyddP') at(last()) cmd('normal! p') end },
    { 'replace same length', function() at(1) cmd('normal! rQ') end },
    { 'replace', function() fn.setline(middle(), 'a line that is quite a bit longer than the one that was here') end },
    { 'replace with less', function() fn.setline(middle(), '') end },
    { 'long line', function() fn.setline(middle(), ('long '):rep(9000)) end },
    { 'substitute', function() cmd('silent! %s/e/EE/g') end },
    { 'set lines', function() api.nvim_buf_set_lines(0, 0, math.min(2, last()), false, { 'a', 'b', 'c', 'd' }) end },
    { 'set text', function() api.nvim_buf_set_text(0, 0, 0, 0, 1, { 'one', 'two' }) end },
    { 'global', function() cmd('silent! g/9/d _') end },
    { 'join', function() at(1) cmd('normal! 5J') end },
    { 'undo 3', function() cmd('silent! undo | silent! undo | silent! undo') end },
    { 'redo 2', function() cmd('silent! redo | silent! redo') end },
    { 'undo all', function() cmd('silent! undo 0') end },
    { 'redo all', function() for _ = 1, 60 do cmd('silent! redo') end end },
    { 'write', function() cmd('silent write! ++p written.out') end },
    { 'delete all', function() cmd('silent %d _') end },
    { 'undo delete all', function() cmd('silent undo') end },
  }
end
local function matrix(file, full)
  for _, evict in ipairs(full and { false, true } or { false }) do
    tag = file .. (evict and ' evicted ' or ' ')
    cmd('silent edit! ' .. file)
    for _, edit in ipairs(edits()) do
      if evict then evicted() end
      edit[2]()
      if evict then evicted() end
      see(edit[1])
    end
    unchanged('at the end')
    fn.setline(1, 'not written'); cmd('silent preserve')
    fn.writefile(fn.readblob(fn.swapname('%')), 'copy.swp', 'b')
    cmd('silent! recover! copy.swp'); see('recovered')
    cmd('silent bwipeout!'); collectgarbage(); evicted()
    unchanged('after the buffer is gone')
    if hook then hook('snapshot_drop') end
    kept = {}
  end
end
local function run()
  vim.o.swapfile, vim.o.hidden, vim.o.directory = true, true, '.'
  vim.o.fileformats = 'unix,dos,mac'
  vim.o.shortmess = vim.o.shortmess .. 'A'
  vim.opt.cpoptions:remove('F') -- `see` writes a copy, which must not name the buffer
  for i, file in ipairs(vim.json.decode(vim.env.FILES)) do matrix(file, i <= 3) end
  tag = 'options '
  cmd('silent edit! noeol.txt'); vim.bo.fixeol = false; see('nofixeol'); vim.bo.binary = true; see('binary'); cmd('silent bwipeout!')
  if hook then hook('snapshot_drop') kept = {} end
  tag = 'no lines '; cmd('enew!'); see('new buffer'); cmd('silent! undo'); see('nothing to undo')
  -- Both sides of the size from which a file is not in blocks.
  tag = ''
  for _, file in ipairs({ 'below.txt', 'above.txt' }) do
    if hook then hook('snapshot_drop') kept = {} end
    cmd('silent edit! ' .. file)
    if file == 'above.txt' then
      if hook and hook('snapshot_take') ~= 'none' then bad(file, 'a snapshot of a large file') end
      note(file)
    else see(file); fn.setline(5, 'changed'); see(file .. ' changed'); unchanged('large') end
    cmd('silent bwipeout!')
  end
  assert(evictions > 0, 'no block left memory')
end
local ok, err = xpcall(run, debug.traceback)
fn.writefile({ vim.json.encode({ out = out, wrong = wrong, taken = taken, error = ok and vim.NIL or err }) }, 'result.json')
cmd('qa!')
"""


def text_files(directory: Path) -> list[str]:
    lines = [f"line {n} of the text, {n * 7919 % 1000}".encode() for n in range(1, 2501)]
    odd = [b"x\0y", b"\0", b"", "한글 é e\u0301".encode(), b"\xff raw \xc1\xae", b"long " * 3000, b"\0\0 two", b"tail\r"]
    mixed = [line + odd[n % len(odd)] if n % 9 == 0 else line for n, line in enumerate(lines[:900])]
    files = {
        "unix.txt": b"\n".join(lines) + b"\n",
        "mixed.txt": b"\n".join(mixed) + b"\n",
        "dos.txt": b"\r\n".join(lines[:900]) + b"\r\n",
        "mac.txt": b"\r".join(lines[:300]) + b"\r",
        "noeol.txt": b"\n".join(lines[:300]),
        "one.txt": b"one line\n",
        "newline.txt": b"\n",
        "empty.txt": b"",
    }
    for name, data in files.items():
        (directory / name).write_bytes(data)
    row = b"sixteen MiB is where the store of large files begins..........\n"
    assert len(row) == 63
    (directory / "below.txt").write_bytes(row * ((16 << 20) // 63))
    (directory / "above.txt").write_bytes(row * ((16 << 20) // 63 + 1))
    return list(files)


def answers(binary: str) -> dict:
    with same_directory() as work:
        files = text_files(work)
        (work / "home").mkdir()
        (work / "probe.lua").write_text(PROBE)
        env = editor_env(binary, work / "home", FILES=json.dumps(files), VIMRUNTIME=str(runtime_for(binary)))
        command = [str(Path(binary).resolve()), "--clean", "--headless", "-i", "NONE", "-S", "probe.lua"]
        run = subprocess.run(command, cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=240, check=False)
        result = work / "result.json"
        assert result.exists(), (binary, run.returncode, run.stderr[-600:])
        return json.loads(result.read_text())


def main() -> int:
    binary = sys.argv[1]
    if not has_selftest(Path(binary).resolve()):
        print("SKIP: the editor lacks vim._rvi_selftest (build with --features reovim-core/selftest)")
        return 0
    got = answers(binary)
    assert got["error"] is None, got["error"]
    assert not got["wrong"], "\n".join(got["wrong"])
    if oracle := oracle_path():
        want = answers(oracle)
        assert want["error"] is None, want["error"]
        rows = [(right, seen) for right, seen in zip(want["out"], got["out"], strict=True) if right != seen]
        assert not rows, rows[:5]
    print(f"buffer_snapshot_parity: {got['taken']} snapshots, {len(got['out'])} texts as in nvim: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())

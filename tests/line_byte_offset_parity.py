#!/usr/bin/env python3
"""Byte offsets of lines under random edits: rvim against the pinned nvim and against the text itself.

Usage: line_byte_offset_parity.py [rvi-binary]

Random inserts, deletes, replacements, :s, :move, put, undo and redo at the head, in the middle, at
the end and all over buffers of 1 to 6000 lines are mixed with line2byte(), byte2line(),
nvim_buf_get_offset(), :goto, g CTRL-G (wordcount()) and the byte offsets on_bytes reports. In a
buffer with 'fileformat' unix every offset is also compared with one computed from the text.
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
STEPS = 260

SCRIPT = r"""
local cfg = vim.json.decode(io.open('cfg.json'):read('a'))
local out, state = {}, cfg.seed
local function rnd(n)
  state = state * 16807 % 2147483647
  return math.floor(state / 8) % n + 1
end
local function text(n)
  local t = {}
  for i = 1, n do
    local kind = rnd(12)
    t[i] = kind == 1 and '' or kind == 2 and ('long '):rep(rnd(900)) or ('가나 word%d '):format(rnd(999)):rep(rnd(5))
  end
  return t
end
local api, fn = vim.api, vim.fn
vim.cmd('set nomore undolevels=1000 ' .. cfg.set)
if cfg.file then vim.cmd('edit ' .. cfg.file) else api.nvim_buf_set_lines(0, 0, -1, true, text(cfg.lines)) end
vim.cmd('setlocal ' .. cfg.setlocal)
local events = {}
api.nvim_buf_attach(0, false, { on_bytes = function(_, _, _, ...)
  local event = { ... }
  events[#events + 1] = table.concat(event, ',')
end })
-- Edits all over a big file, which then consists of many pieces.
for i = 1, cfg.scattered do
  local at = rnd(api.nvim_buf_line_count(0))
  if i % 8 == 0 then vim.cmd(('silent %dd _'):format(at))
  elseif i % 8 == 1 then fn.append(at, 'new ' .. i)
  else fn.setline(at, ('edited %d '):format(i):rep(1 + i % 5)) end
end
events = {}
local function spot(count)
  local where = rnd(4)
  return where == 1 and 1 or where == 2 and count or where == 3 and math.floor(count / 2) + 1 or rnd(count)
end
local edits = {
  function(c) local n = rnd(cfg.block) local at = spot(c) api.nvim_buf_set_lines(0, at - 1, at - 1 + rnd(3), false, text(n)) end,
  function(c) local at = spot(c) api.nvim_buf_set_lines(0, at - 1, at - 1, true, text(rnd(cfg.block))) end,
  function(c) local at = spot(c) api.nvim_buf_set_lines(0, at - 1, math.min(c, at + rnd(cfg.block)), true, {}) end,
  function(c) fn.setline(spot(c), text(1)[1]) end,
  function(c) fn.append(c - (rnd(2) - 1), text(rnd(3))) end,
  function(c) vim.cmd(('silent %dd _'):format(spot(c))) end,
  function(c) vim.cmd(('silent %dyank | silent %dput'):format(spot(c), spot(c))) end,
  function(c) vim.cmd(('silent %dmove %d'):format(spot(c), spot(c))) end,
  function(c) local at = spot(c) vim.cmd(('silent! %d,%ds/word\\(\\d\\)/\\=submatch(1).submatch(0)/g'):format(at, math.min(c, at + rnd(60)))) end,
  function(c) local at = spot(c) vim.cmd(('silent! %d,%ds/ /\\r/'):format(at, math.min(c, at + rnd(9)))) end,
  function(c) vim.cmd(('silent! %dnormal! 3Jix\27x~'):format(spot(c))) end,
  function() vim.cmd('silent! normal! ' .. rnd(6) .. 'u') end,
  function() vim.cmd('silent! normal! ' .. rnd(6) .. '\18') end,
  -- :global marks lines; the command moves marked lines that it has not come to yet.
  function(c) local at = spot(c) vim.cmd(('silent! %d,%dg/[1-4]/t%d'):format(at, math.min(c, at + rnd(90)), math.min(c, at + rnd(90)))) end,
  function(c) local at = spot(c) vim.cmd(('silent! %d,%dg/[1-4]/+1,+2d _'):format(at, math.min(c, at + rnd(90)))) end,
  function() vim.cmd('silent! undo ' .. math.floor(fn.undotree().seq_last * rnd(8) / 8)) end,
  function(c)
    local first = spot(c)
    fn.cursor(first, 1)
    api.nvim_buf_set_text(0, first - 1, 0, math.min(c - 1, first + rnd(cfg.block)), 0, text(2))
  end,
}
local function try(name, f, ...)
  local ok, r = pcall(f, ...)
  return ok and r or name .. ': ' .. tostring(r):gsub('^.-:%d+: ', '')
end
for step = 1, cfg.steps do
  events = {}
  local which = rnd(#edits)
  local edited = try('edit', edits[which], api.nvim_buf_line_count(0))
  local count = api.nvim_buf_line_count(0)
  local line = { step, which, edited, count, #events > 40 and fn.sha256(table.concat(events, ';')) or table.concat(events, ';') }
  local starts, total = {}, 0
  if cfg.check then
    for i, l in ipairs(api.nvim_buf_get_lines(0, 0, -1, true)) do
      starts[i], total = total, total + #l + 1
    end
    starts[count + 1] = total
  end
  local size = math.max(fn.line2byte(count + 1), 1)
  for _, at in ipairs({ 1, count, count + 1, count + 2, spot(count), rnd(count), rnd(count) }) do
    local byte = fn.line2byte(at)
    line[#line + 1] = byte
    -- A buffer without any text has no offsets.
    if starts[at] and byte ~= starts[at] + 1 and not (total == 1 and byte == -1) then
      out[#out + 1] = ('step %d edit %d: line2byte(%d) = %d, the text says %d'):format(step, which, at, byte, starts[at] + 1)
    end
    line[#line + 1] = try('offset', api.nvim_buf_get_offset, 0, at - 1)
    -- The current line has a cached offset.
    if at <= count then fn.cursor(at, 1) line[#line + 1] = fn.line2byte('.') end
  end
  for _, at in ipairs({ -1, 0, 1, 2, size - 1, size, size + 1, rnd(size), rnd(size), math.max(fn.line2byte(rnd(count)) - rnd(3), 1) }) do
    line[#line + 1] = fn.byte2line(at)
    if at > 0 then
      vim.cmd('goto ' .. at)
      line[#line + 1] = table.concat(fn.getcurpos(), ',')
    end
  end
  if step % 8 == 0 then line[#line + 1] = vim.inspect(fn.wordcount()):gsub('%s+', ' ') end
  if step % 50 == 0 then
    -- A write flushes the cached line and takes other paths through the blocks.
    vim.cmd('silent write! copy.txt')
    line[#line + 1] = fn.getfsize('copy.txt')
  end
  out[#out + 1] = vim.inspect(line):gsub('%s+', ' ')
end
fn.writefile(vim.split(table.concat(out, '\n'), '\n'), 'out.txt')
vim.cmd('qa!')
"""

CASES = [
    {"name": f"{lines} lines, seed {seed}", "lines": lines, "seed": seed, "block": block, "check": True}
    for lines, block, seeds in [(1, 6, 3), (30, 20, 2), (900, 300, 2), (6000, 1300, 2)]
    for seed in range(1, seeds + 1)
] + [
    {"name": "dos", "lines": 3000, "seed": 11, "block": 500, "set": "fileformats=dos fileformat=dos"},
    {"name": "no end of line", "lines": 1500, "seed": 12, "block": 200, "setlocal": "binary noendofline"},
    {"name": "nofixendofline", "lines": 1500, "seed": 13, "block": 200, "setlocal": "nofixendofline noendofline"},
    {"name": "file", "file": "text.txt", "seed": 14, "block": 700, "check": True},
    {"name": "file, large file storage", "file": "text.txt", "seed": 15, "block": 700, "check": True, "large": True},
    {"name": "dos file", "file": "dos.txt", "seed": 16, "block": 700},
    {"name": "dos file, large file storage", "file": "dos.txt", "seed": 17, "block": 700, "large": True},
    {"name": "18 MB file", "file": "big.txt", "seed": 18, "block": 700, "scattered": 20000, "large": True},
]


def run(binary: Path, case: dict) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        cfg = {"set": "", "setlocal": "", "steps": STEPS, "scattered": 0, "large": False, "block": 5, **case}
        (Path(tmp) / "cfg.json").write_text(json.dumps(cfg))
        (Path(tmp) / "s.lua").write_text(SCRIPT)
        lines = [f"word{i} " * (i * 7 % 23) for i in range(5000)]
        (Path(tmp) / "text.txt").write_bytes("".join(line + "\n" for line in lines).encode())
        (Path(tmp) / "dos.txt").write_bytes("".join(line + "\r\n" for line in lines).encode())
        if case.get("file") == "big.txt":
            (Path(tmp) / "big.txt").write_text("".join(f"{i:07d} {'lorem ipsum ' * (i % 11)}\n" for i in range(265000)))
        env = editor_env(binary, tmp, **({"RVIM_LARGE_FILE_THRESHOLD": "1"} if case.get("large") and case["file"] != "big.txt" else {}))
        cmd = [str(binary), "-n", "--clean", "--headless", "-S", "s.lua"]
        try:
            done = subprocess.run(cmd, env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=240)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        out = Path(tmp) / "out.txt"
        return out.read_text().splitlines() if out.exists() else [f"NO OUTPUT {done.stderr[-300:]}"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    fails, count = [], 0
    for case in CASES:
        got, want = run(rvi, case), run(ORACLE, case)
        count += max(len(got), len(want))
        if len(want) < STEPS:
            fails.append(f"FAIL {case['name']}: the oracle gave {len(want)} results: {want[-1:]}")
        if got != want:
            at = next((i for i, (g, w) in enumerate(zip(got, want)) if g != w), min(len(got), len(want)))
            fails.append(f"FAIL {case['name']}, result {at}:\n  rvi ={got[at:at + 1]}\n  nvim={want[at:at + 1]}")
        fails += [f"FAIL {case['name']}: {line}" for line in got if "the text says" in line][:3]
    print("\n".join([*fails, f"line_byte_offset_parity: {len(CASES)} buffers, {count} steps, {len(fails)} failures"]))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())

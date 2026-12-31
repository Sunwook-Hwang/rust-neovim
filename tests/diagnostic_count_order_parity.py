#!/usr/bin/env python3
"""vim.diagnostic.count() lists the severities in nvim 0.12.6's order (#581).

nvim fills the table diagnostic by diagnostic, and the order of `pairs()` over it follows from that.
vim.diagnostic.status(), so the default 'statusline', shows the counts in this order.
usage: diagnostic_count_order_parity.py [binary]
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
local out = {}
local function counts(...)
  local ok, count = pcall(vim.diagnostic.count, ...)
  if not ok then return 'error ' .. tostring(count):gsub('^.-%.lua:%d+: ', '') end
  local items = {}
  for severity, n in pairs(count) do items[#items + 1] = tostring(severity) .. '=' .. n end
  return table.concat(items, ' ')
end
local function put(name, value) out[#out + 1] = name .. ': ' .. value end
local ok, err = pcall(function()
  local spaces = {}
  for i = 1, 5 do spaces[i] = vim.api.nvim_create_namespace('order' .. i) end
  local bufs = { vim.api.nvim_get_current_buf() }
  for i = 2, 4 do bufs[i] = vim.api.nvim_create_buf(true, false) end
  for _, buf in ipairs(bufs) do vim.api.nvim_buf_set_lines(buf, 0, -1, false, { 'a', 'b', 'c', 'd', 'e' }) end
  local function set(ns, buf, severities)
    local list = {}
    for i, severity in ipairs(severities) do
      list[i] = { lnum = i % 5, col = 0, severity = severity, message = 'm' .. i }
    end
    vim.diagnostic.set(ns, buf, list)
  end
  local function screen()
    vim.cmd('redrawstatus')
    local text = ''
    for column = 1, vim.o.columns do text = text .. vim.fn.screenstring(vim.o.lines - 1, column) end
    return vim.trim(text)
  end
  vim.o.laststatus = 2

  -- Every sequence of one to four severities.
  local function sequences(prefix)
    if #prefix > 0 then
      set(spaces[1], bufs[1], prefix)
      local name = table.concat(prefix)
      put(name, counts(0) .. ' | ' .. vim.diagnostic.status(0))
      if #prefix == 2 then put(name .. ' screen', screen()) end
    end
    if #prefix < 4 then
      for severity = 1, 4 do
        prefix[#prefix + 1] = severity
        sequences(prefix)
        prefix[#prefix] = nil
      end
    end
  end
  sequences({})

  -- Several namespaces and buffers, set in several orders; every kind of query.
  local seed = 7
  local function random(n)
    seed = (seed * 1103515245 % 2 ^ 31 + 12345) % 2 ^ 31
    return math.floor(seed / 65536) % n + 1
  end
  for round = 1, 60 do
    local severities = {}
    for i = 1, random(5) - 1 do severities[i] = random(4) end
    set(spaces[random(5)], bufs[random(4)], severities)
    if random(9) == 1 then vim.diagnostic.reset(spaces[random(5)], bufs[random(4)]) end
    if random(9) == 1 then vim.diagnostic.enable(random(2) == 1, { ns_id = spaces[random(5)], bufnr = bufs[random(4)] }) end
    put(round .. ' all', counts())
    put(round .. ' buffer', counts(bufs[random(4)]))
    put(round .. ' status', vim.diagnostic.status(bufs[random(4)]))
    put(round .. ' namespace', counts(nil, { namespace = spaces[random(5)] }))
    put(round .. ' namespaces', counts(bufs[random(4)], { namespace = { spaces[random(5)], spaces[random(5)] } }))
    put(round .. ' severity', counts(nil, { severity = { min = random(4) } }))
    put(round .. ' severities', counts(nil, { severity = { random(4), random(4) } }))
    put(round .. ' line', counts(nil, { lnum = random(5) - 1 }))
    put(round .. ' enabled', counts(nil, { enabled = random(2) == 1 }))
    local got = {}
    for i, d in ipairs(vim.diagnostic.get()) do got[i] = d.bufnr .. '/' .. d.severity .. d.message end
    put(round .. ' get', table.concat(got, ' '))
  end
  vim.diagnostic.reset()
  put('none', counts() .. '|' .. counts(0) .. '|' .. vim.diagnostic.status())
  set(spaces[1], bufs[1], { 'HINT', 'ERROR', 'INFO', 'ERROR' })
  put('names', counts(0))
  put('no buffer', counts(4711))
  put('wrong buffer', counts('x'))
  put('wrong options', counts(0, 'x'))
end)
if not ok then put('SCRIPT', tostring(err)) end
io.stdout:write(table.concat(out, '\n'), '\n')
vim.cmd('qa!')
"""


def answers(binary: Path, home: str, script: Path) -> list[str]:
    run = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", str(script)],
        env=editor_env(binary, home),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    return run.stdout.splitlines()


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    with tempfile.TemporaryDirectory(prefix="diagnostic-count-order-") as home:
        script = Path(home) / "t.lua"
        script.write_text(SCRIPT, encoding="utf-8")
        expected, actual = answers(ORACLE, home, script), answers(binary, home, script)
    wrong = [pair for pair in zip(expected, actual) if pair[0] != pair[1]]
    for want, got in wrong[:10]:
        print(f"nvim: {want}\nrvim: {got}")
    if wrong or len(expected) != len(actual) or len(expected) < 900 or any("SCRIPT" in x for x in expected):
        print(f"FAIL: {len(wrong)} of {len(expected)} answers differ, {len(actual)} given")
        return 1
    print(f"ok: {len(expected)} answers equal nvim's")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

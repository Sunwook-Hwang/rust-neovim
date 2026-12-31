#!/usr/bin/env python3
"""The history lines that `:rshada` and `:rshada!` take from a file, alone or merged with those of the
editor, are nvim's: text, order, the separator of a search, and the entries `:wshada` writes after it.

Usage: python3 tests/shada_history_read_parity.py target/release/rvi
"""
import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
vim.cmd('set shada=!,\'100,<50,s10,h')
local dir = vim.fn.fnamemodify(vim.env.OUT, ':h')
local kinds = { ':', '/', '=', '@', '>' }
local function entry(kind, time, text, ...)
  local body = vim.mpack.encode({ kind, text, ... })
  return vim.mpack.encode(4) .. vim.mpack.encode(time) .. vim.mpack.encode(#body) .. body
end
local function write(name, ...)
  local out = assert(io.open(dir .. '/' .. name, 'wb'))
  out:write(...)
  out:close()
end
local function history()
  local all = {}
  for _, kind in ipairs(kinds) do
    for index = 1, vim.fn.histnr(kind) do all[#all + 1] = { kind, index, vim.fn.histget(kind, index) } end
  end
  return all
end
-- The history entries of a ShaDa file, without the times the editor gave to its own.
local function written(name)
  local file = assert(io.open(dir .. '/' .. name, 'rb'))
  local data, at, all = file:read('*a'), 1, {}
  file:close()
  while at <= #data do
    local kind, size
    local unpacker = vim.mpack.Unpacker()
    kind, at = unpacker(data, at)
    _, at = unpacker(data, at)
    size, at = unpacker(data, at)
    if kind == 4 then all[#all + 1] = vim.mpack.decode(data:sub(at, at + size - 1)) end
    at = at + size
  end
  return all
end
local slash, question = ('/'):byte(), ('?'):byte()
local many = {}
for i = 1, 300 do many[i] = entry(0, 1000 + i, 'echo ' .. i % 170) end
write('many', table.concat(many))
write('kinds', entry(0, 50, 'echo "한글"'), entry(1, 51, 'needle', slash), entry(1, 52, 'back', question),
  entry(2, 53, '1+1'), entry(3, 54, 'input text'), entry(4, 55, 'debug'), entry(0, 56, ''))
write('extra', entry(0, 60, 'echo 1', 'more', { 7 }), entry(1, 61, 'needle', question, 'more'))
write('again', entry(0, 9999999999, 'echo "own"'), entry(0, 5, 'echo 2'), entry(1, 9999999999, 'own', question))
write('broken', entry(0, 60, 'fine'), entry(1, 61, 'no separator'), entry(0, 62, 'after'))
for _, limit in ipairs { 0, 5, 10000 } do
  for _, own in ipairs { false, true } do
    for _, files in ipairs { { 'many' }, { 'kinds' }, { 'extra' }, { 'again' }, { 'broken' }, { 'kinds', 'again', 'many', 'extra' } } do
      for _, bang in ipairs { '', '!' } do
        vim.o.history = 100
        for _, kind in ipairs(kinds) do vim.fn.histdel(kind) end
        vim.o.history = limit
        if own then
          for _, text in ipairs { 'echo 2', 'echo "own"', 'echo 3' } do vim.fn.histadd(':', text) end
          for _, text in ipairs { 'own', 'needle' } do vim.fn.histadd('/', text) end
        end
        local errors = {}
        for _, name in ipairs(files) do
          for _ = 1, 2 do
            local ok, message = pcall(vim.cmd, 'rshada' .. bang .. ' ' .. dir .. '/' .. name)
            errors[#errors + 1] = ok or message:gsub(vim.pesc(dir), '')
          end
        end
        local after = history()
        vim.fn.histadd(':', 'last')
        vim.cmd('wshada! ' .. dir .. '/out')
        result[table.concat({ limit, tostring(own), table.concat(files, '+'), bang }, ' | ')] = {
          vim.inspect(errors), vim.inspect(after), vim.inspect(written('out')),
        }
      end
    end
  end
end
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle = parser.parse_args().binary, oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    failures = compare(binary, str(oracle), MATRIX)
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())

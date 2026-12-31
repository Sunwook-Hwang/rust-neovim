#!/usr/bin/env python3
"""Characters that Insert and Replace mode copy or take literally are recorded as in nvim (#197).

Every key that inserts such a character x every class of character x mode x locale: the text, the
"." register and the text after "." must equal nvim's; for CTRL-E, CTRL-Y and CTRL-V also the register
a macro of the same keys is recorded in and the text after the macro is played back.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim
from _nvim_oracle import wrong_rows

LUA = r"""
local api, fn = vim.api, vim.fn
local chars = { 'a', 'Z', '7', 'o', 'x', '_', ' ', '"', '<', '|' }
for c = 1, 31 do if c ~= 10 then chars[#chars + 1] = string.char(c) end end
chars[#chars + 1] = '\127'
for c = 0x80, 0xff do chars[#chars + 1] = fn.nr2char(c) end
vim.list_extend(chars, {
  'Ā', 'ж', '한', '😀', 'e\204\129', 'é\204\129', '한\204\129', '👩‍💻', '\226\128\139', '\239\187\191',
  '\233', '\128', '\255', '\195',
})
local keys = {
  E = function() return '<C-E>' end,
  Y = function() return '<C-Y>' end,
  EE = function() return '<C-E><C-E>' end,
  V = function(c) return '<C-V>', c end,
  Q = function(c) return '<C-Q>', c end,
  dec = function(c) return ('<C-V>%03d'):format(math.min(fn.char2nr(c), 255)) end,
  hex = function(c) return ('<C-V>u%04x'):format(math.min(fn.char2nr(c), 65535)) end,
  R = function() return '<C-R>a' end,
  RR = function() return '<C-R><C-R>a' end,
  RO = function() return '<C-R><C-O>a' end,
  A = function() return 'q<C-A>' end,
}
local order = vim.tbl_keys(keys)
table.sort(order)
local results = { vim.v.ctype }
local function all()
  local function buffer() return api.nvim_buf_get_lines(0, 0, -1, false) end
  local function show(value)
    value = type(value) == 'table' and table.concat(value, '|') or value
    return (value:gsub('[^ -~]', function(byte) return ('<%02x>'):format(byte:byte()) end))
  end
  for _, command in ipairs { 'i', 'R', 'gR' } do
    for _, key in ipairs(order) do
      for _, char in ipairs(chars) do
        api.nvim_buf_set_lines(0, 0, -1, true, { char .. 'b', '', char .. 'b', '' })
        fn.setreg('a', char)
        local typed, literal = keys[key](char)
        typed = vim.keycode(command .. typed) .. (literal or '') .. 'z\27'
        api.nvim_win_set_cursor(0, { 2, 0 })
        -- In Replace mode there has to be something to replace.
        if command ~= 'i' then api.nvim_buf_set_lines(0, 1, 2, true, { 'uvwxyz' }) end
        local ok, err = pcall(api.nvim_feedkeys, typed, 'ntx', false)
        local first, dot = show(buffer()), show(fn.getreg('.'))
        api.nvim_win_set_cursor(0, { 4, 0 })
        pcall(api.nvim_feedkeys, '.', 'ntx', false)
        local again = show(buffer())
        local macro, recorded = '', ''
        -- Recording takes 10 ms in nvim too.
        if command == 'i' and (key == 'E' or key == 'Y' or key == 'V') then
          api.nvim_buf_set_lines(0, 0, -1, true, { char .. 'b', '', char .. 'b', '' })
          api.nvim_win_set_cursor(0, { 2, 0 })
          fn.setreg('q', '')
          pcall(api.nvim_feedkeys, 'qq' .. typed .. 'q', 'ntx', false)
          macro, recorded = show(fn.getreg('q')), show(buffer())
          api.nvim_win_set_cursor(0, { 4, 0 })
          pcall(api.nvim_feedkeys, '@q', 'ntx', false)
        end
        results[#results + 1] = { command .. ' ' .. key .. ' ' .. show(char),
          first, dot, again, ok or tostring(err), macro, recorded, show(buffer()) }
      end
    end
  end
end
local ok, err = xpcall(all, debug.traceback)
fn.writefile({ vim.json.encode(ok and results or err) }, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: Path, home: Path, locale: str) -> list:
    home.mkdir()
    script, out = home / "case.lua", home / "out.json"
    script.write_text(LUA, encoding="utf-8")
    process = subprocess.run(
        [binary, "--headless", "--clean", "-n", "-i", "NONE", "-S", script],
        env=editor_env(binary, home, OUT=str(out), LC_ALL=locale),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=120,
    )
    assert out.exists(), process.stderr.decode(errors="replace")[-2000:]
    results = json.loads(out.read_text(encoding="utf-8"))
    assert isinstance(results, list), results
    return results


def main() -> None:
    binary, cases, bad = Path(sys.argv[1]).resolve(), 0, []
    with tempfile.TemporaryDirectory() as scratch:
        for locale in ("en_US.UTF-8", "C"):
            got = run(binary, Path(scratch) / f"rvim-{locale}", locale)
            want = run(Path(pinned_nvim()), Path(scratch) / f"nvim-{locale}", locale)
            assert len(got) == len(want) > 1
            cases += len(want)
            chance = [row for row, case in enumerate(want) if row and re.search(r" R[OR]? <e9>$", case[0])]
            bad += [(locale, g, w) for row, (g, w) in enumerate(zip(got, want)) if g != w and row not in chance]
            why = "nvim moves the cursor by the 3 bytes that 0xe9 announces and copies a byte from behind the end of the line"
            rows = [[json.dumps(answers[row], sort_keys=True) for row in chance] for answers in (want, got)]
            for row in wrong_rows(f"insert_literal_register_parity {locale}", *rows, why, None):
                bad.append((locale, got[chance[row]], want[chance[row]]))
    for locale, g, w in bad[:12]:
        print(f"{locale}: {w[0]}\n  rvim {g[1:]}\n  nvim {w[1:]}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {cases} cases differ from nvim")
    print(f"PASS: {cases} cases equal nvim")


if __name__ == "__main__":
    main()

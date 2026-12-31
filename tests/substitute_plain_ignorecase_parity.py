#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""`:substitute` of a plain text by a plain text with 'ignorecase' does what nvim 0.12.6 does.

Such a command replaces bytes and does not run the regex engine. Lines in which a character folds to an ASCII
letter (U+017F, U+212A), or has a longer form than it needs, are for the engine. Random lines of ASCII, Korean,
composing characters, broken bytes and such letters are searched for random texts, with 'smartcase', the flags g, i
and I, each 'regexpengine', ranges, and buffers long enough for the search in blocks. Compared are the text, marks
and extended marks, the cursor, b:changedtick, what is told, the listeners of the buffer, and the text after undo.

usage: substitute_plain_ignorecase_parity.py <binary> [seeds]
"""

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

DRIVER = r"""
local state = tonumber(vim.env.SEED) * 7919 + 13
local function rnd(n) state = (state * 1103515245 + 12345) % 2147483648 return math.floor(state / 65536) % n + 1 end
local function pick(t) return t[rnd(#t)] end
local WORDS = { 'sk', 'Sk', 'SK', 'sK', 'task', 'TASK', 'k', 'S', 'a, b', 'A, B', 'x_1', 'X_1', ' ', '  ', '-', 'foo', 'Foo', 'sks', 'aA' }
local ODD = { '\u{17f}k', 's\u{212a}', '\u{17f}', '\u{212a}', '한글', '한', '\u{301}', 'e\u{301}', '\u{200d}', '\xff', '\xc5', '\xe2\x84', '\xc1\xb3', '\xe0\x81\xab', 'é', 'É', 'ß', 'İ', 'ı', '\t', '\\' }
local FIND = { 'sk', 'SK', 'Sk', 's', 'K', 'task', 'a, b', 'x_1', 'foo', 'aa', 'sks', '-', ' ', 'zz' }
local NEW = { 'x', '', 'SK', 'longer text', 'sk', '- ', 'aA' }
local function shown(text) return (text:gsub('[%c\128-\255]', function(c) return ('<%02x>'):format(c:byte()) end)) end
local out = assert(io.open('out', 'w'))
local ns = vim.api.nvim_create_namespace('marks')
vim.o.undolevels, vim.o.report = 100, 0
local function text() return shown(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, true), '|')) end
for case = 1, 220 do
  vim.cmd('enew!')
  local is_long, lines = case % 20 == 0, {}
  for i = 1, is_long and 2600 or 3 + rnd(12) do
    local parts = {}
    if is_long and rnd(40) > 1 then parts = { 'filler ', tostring(i) } else
      for _ = 1, rnd(7) do parts[#parts + 1] = rnd(4) == 1 and pick(ODD) or pick(WORDS) end
    end
    lines[i] = table.concat(parts)
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
  for i = 1, math.min(#lines, 12) do vim.api.nvim_buf_set_extmark(0, ns, i - 1, rnd(#lines[i] + 1) - 1, { right_gravity = rnd(2) == 1 }) end
  vim.o.ignorecase, vim.o.smartcase, vim.o.regexpengine = rnd(5) > 1, rnd(2) == 1, rnd(3) - 1
  local told = {}
  if rnd(3) == 1 then
    vim.api.nvim_buf_attach(0, false, { on_bytes = function(_, _, _, ...) if #told < 60 then told[#told + 1] = table.concat({ ... }, ',') end end })
  end
  vim.api.nvim_win_set_cursor(0, { rnd(#lines), 0 })
  local first = rnd(#lines)
  local range = pick({ '%', '%', '', first .. ',$' })
  local command = ('%ss/%s/%s/%s'):format(range, pick(FIND), pick(NEW), pick({ 'g', 'g', '', 'gi', 'i', 'gI', 'ge', 'gn' }))
  vim.o.undolevels = vim.o.undolevels -- the undo below is that of the command only
  local old = text()
  local ok, said = pcall(vim.api.nvim_exec2, command, { output = true })
  local before = vim.api.nvim_buf_get_changedtick(0)
  local report = {
    command .. (vim.o.ignorecase and ' ic' or '') .. (vim.o.smartcase and ' scs' or '') .. ' re=' .. vim.o.regexpengine, old, text(),
    ok and said.output or tostring(said), vim.inspect(vim.api.nvim_win_get_cursor(0)), before,
    vim.inspect({ vim.fn.getpos("'["), vim.fn.getpos("']") }), vim.fn.getreg('/'), table.concat(told, ' '),
    vim.inspect(vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {})),
  }
  pcall(vim.cmd, 'silent undo')
  report[#report + 1] = text()
  report[#report + 1] = vim.api.nvim_buf_get_changedtick(0)
  out:write(vim.json.encode(report), '\n')
end
out:close()
vim.cmd('qa!')
"""


def run(binary, seed):
    with tempfile.TemporaryDirectory(prefix="sub-ic-") as home:
        (Path(home) / "driver.lua").write_text(DRIVER)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "driver.lua", "-c", "cquit 9"],
            env=editor_env(binary, home, SEED=str(seed)), cwd=home, capture_output=True, timeout=170, stdin=subprocess.DEVNULL,
        )  # fmt: skip
        out = Path(home) / "out"
        assert done.returncode == 0 and out.exists(), f"{binary}, seed {seed}: exit {done.returncode}: {done.stderr[-600:]!r}"
        return [json.loads(line) for line in out.read_text().replace(home, "<home>").splitlines()]


def main() -> int:
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    seeds = range(1, 1 + int(sys.argv[2] if len(sys.argv) > 2 else 10))
    bad = total = changed = 0
    with ThreadPoolExecutor(2) as pool:
        wanted, got = pool.map(lambda s: run(nvim, s), seeds), pool.map(lambda s: run(binary, s), seeds)
        for seed, want, have in zip(seeds, wanted, got):
            for case, (a, b) in enumerate(zip(want, have, strict=True), 1):
                total += 1
                changed += a[1] != a[2]
                if a != b:
                    bad += 1
                    if bad <= 8:
                        at = next(i for i, pair in enumerate(zip(a, b)) if pair[0] != pair[1])
                        print(f"FAIL seed {seed} case {case}: {a[0]}, part {at}\n  text {a[1][:300]}\n  nvim {str(a[at])[:300]}\n  rvim {str(b[at])[:300]}")
    assert changed > total // 4, f"only {changed} of {total} commands changed the text"
    print(f"plain substitutions with 'ignorecase': {total} commands, {changed} of them change the text, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())

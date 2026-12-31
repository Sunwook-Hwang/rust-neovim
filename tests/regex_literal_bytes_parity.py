#!/usr/bin/env python3
"""A pattern finds the same text through every command, also where bytes and characters differ.

:g, search() and :substitute look for the bytes of a pattern's text before they run the regex engine.
Bytes do not decide a match for a composing character (U+0301 matches after a base character in any
order and never at the start of a line, #191) nor for U+0080 to U+00FF, which also match an invalid
byte (`\\%xff` finds a raw 0xff, #192). Each atom is tried alone, after and before other text and
anchored, with 'ignorecase', \\c, \\C and each 'regexpengine', in :g, :v, :s, :sort, search(),
searchcount(), matchstr() and substitute(); and in a buffer long enough for the block searches.

Usage: regex_literal_bytes_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
# \xHH is one raw byte, in the lines and in the patterns.
LINES = [
    r"a\xffb", r"a\xe9b", r"a\xb5b", r"a\x80b", r"\xffb", r"a\xff", r"x\xff" + "\u0301y", "aÿb",
    "aéb", "AÉB", "aŸb", "aµb", "aμb", "\u0301abc", "keep", "a\u0301b", "ab\u0301c", "\u0301",
    "e\u0301\u0327x", "e\u0327\u0301x", "a \u0301b", "AB", "kK\u212a", "s\u017fS", "ß\u1e9eSS",
    "\u1100\u1161a", "👨\u200d👩b", "🇰🇷a", "한글a", "iİIı",
]
ATOMS = [
    r"\%xff", r"\%d255", r"\%o377", r"\%u00ff", "ÿ", r"\xff", "é", "É", "Ÿ", "µ", "μ", r"\%x80",
    "\u0301", r"\%u0301", "e\u0301", "\\%C\u0301", "\u0327\u0301",
    "\u1161", "\u200d", "👨", "🇰", "글", "k", "s", "\u017f", "ß", "i",
    "a", "b", " ", r"\zsa", r"a\ze",
]
FORMS = ["{}", "a{}", "{}b", "a{}b", "^{}", "{}$", r"\ca{}", r"\Ca{}", r"a\|{}", r"{}\+", r"\Z{}"]
DRIVER = r"""
local dir = vim.env.CASES_DIR
local spec = vim.json.decode(assert(io.open(dir .. '/spec.json')):read('a'))
local out = assert(io.open(dir .. '/out', 'w'))
local function raw(text)
  return (text:gsub('\\x(%x%x)', function(hex) return string.char(tonumber(hex, 16)) end))
end
local function shown(text)
  return (text:gsub('[%c\128-\255]', function(c) return ('<%02x>'):format(c:byte()) end))
end
local function try(f, ...)
  local ok, value = pcall(f, ...)
  return ok and value or (not ok and (tostring(value):match('E%d+') or tostring(value))) or nil
end
local function main()
  local lines = vim.tbl_map(raw, spec.lines)
  for _ = 1, spec.filler do lines[#lines + 1] = 'zq 한' end
  vim.cmd('enew! | set undolevels=-1')
  for _, case in ipairs(spec.cases) do
    local pattern = raw(case[1])
    vim.o.ignorecase, vim.o.regexpengine = case[2], case[3]
    local report = {}
    local function reset() vim.api.nvim_buf_set_lines(0, 0, -1, false, lines) end
    local function buffer(name, command)
      reset()
      local failed = try(vim.cmd, 'silent ' .. command)
      local text = table.concat(vim.api.nvim_buf_get_lines(0, 0, #spec.lines, false), '|')
      report[#report + 1] = ('%s %s %s'):format(name, failed or '', shown(text))
    end
    buffer('g', 'g/' .. pattern .. '/s/^/@/')
    buffer('v', 'v/' .. pattern .. '/s/^/@/')
    buffer('s', '%s/' .. pattern .. '/<&>/g')
    buffer('sort', 'sort r /' .. pattern .. '/')
    reset()
    vim.fn.cursor(1, 1)
    local flags, found = 'cW', {}
    for _ = 1, 100 do
      local at = try(vim.fn.searchpos, pattern, flags)
      if type(at) ~= 'table' or at[1] == 0 then break end
      flags, found[#found + 1] = 'W', at[1] .. ':' .. at[2]
    end
    local count = try(vim.fn.searchcount, { pattern = pattern, maxcount = 0, timeout = 0 })
    report[#report + 1] = 'search ' .. table.concat(found, ' ')
      .. ' of ' .. (type(count) == 'table' and count.total or tostring(count))
    if spec.filler == 0 then
      for i, line in ipairs(lines) do
        report[#report + 1] = i .. ' ' .. shown(tostring(try(vim.fn.matchstr, line, pattern)))
          .. ' ' .. shown(tostring(try(vim.fn.substitute, line, pattern, '<&>', 'g')))
      end
    end
    out:write(table.concat(report, ' ; ') .. '\n')
    out:flush()
  end
end
local ok, message = pcall(main)
if not ok then io.stderr:write(tostring(message)) vim.cmd('cquit') end
vim.cmd('qa!')
"""


def run(binary: Path, cases: list[tuple[str, bool, int]], filler: int) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="literal-bytes-") as d:
        tmp = Path(d).resolve()
        spec = {"lines": LINES, "cases": cases, "filler": filler}
        (tmp / "spec.json").write_text(json.dumps(spec), encoding="utf-8")
        (tmp / "driver.lua").write_text(DRIVER, encoding="utf-8")
        done = subprocess.run(
            [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(tmp / "driver.lua")],
            env=editor_env(binary, tmp, CASES_DIR=str(tmp)), cwd=tmp, timeout=170, check=False,
            stdin=subprocess.DEVNULL, capture_output=True,
        )
        out = tmp / "out"
        reports = out.read_text(encoding="utf-8").splitlines() if out.exists() else []
    died = f"<editor ended, exit code {done.returncode}: {done.stderr[-200:]!r}>"
    return reports + [died] * (len(cases) - len(reports))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    patterns = [form.replace("{}", atom) for atom in ATOMS for form in FORMS]
    short = [(p, ic, engine) for i, p in enumerate(patterns)
             for ic, engine in ([(False, 0), (True, 1 + i % 2)] if i % 3 else [(True, 0), (False, 1 + i % 2)])]
    long = [(p, i % 4 == 3, 0) for i, p in enumerate(patterns) if i % len(FORMS) < 6]
    failures = total = 0
    for cases, filler in ((short, 0), (long, 1100)):
        got, want = run(binary, cases, filler), run(pinned_nvim(), cases, filler)
        for case, ours, theirs in zip(cases, got, want):
            total += 1
            if ours == theirs:
                continue
            failures += 1
            if failures <= 10:
                parts = zip(ours.split(" ; "), theirs.split(" ; "))
                a, b = next(((a, b) for a, b in parts if a != b), (ours, theirs))
                print(f"FAIL {case} filler={filler}\n  rvim: {a[:300]}\n  nvim: {b[:300]}")
    print(f"regex_literal_bytes_parity: {total - failures}/{total} match")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

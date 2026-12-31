#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the options of vim.text.diff(): every option with every kind of value,
and tables with several wrong options.

usage: text_diff_option_types_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

PROBE = r"""
local a, b = 'a\nb \n\nc\nif x\n  y\nend\n', 'a\nb\nc \r\nif x\n  y\nend\nif x\n  y\nend\n'
local out = {}
local function case(name, opts)
  local seen = {}
  local result = { pcall(vim.text.diff, a, b, opts) }
  out[#out + 1] = { name, vim.inspect(result) }
end
local hunks = {}
local values = {
  { 'true', true }, { 'false', false }, { '0', 0 }, { '1', 1 }, { '-1', -1 }, { '2.5', 2.5 }, { '0.0', -0.0 },
  { 'nan', 0 / 0 }, { 'huge', 1e300 }, { '2^53', 2 ^ 53 }, { "''", '' }, { "'1'", '1' }, { "'x'", 'x' },
  { 'NIL', vim.NIL }, { '{}', {} }, { '{1}', { 1 } }, { 'dict', { a = 1 } },
  { 'function', function(...) hunks[#hunks + 1] = { ... } end },
  { 'minimal', 'minimal' }, { 'myers', 'myers' }, { 'patience', 'patience' }, { 'histogram', 'histogram' },
  { 'myers NUL', 'myers\0x' }, { 'unified', 'unified' }, { 'indices', 'indices' }, { 'indices NUL', 'indices\0' },
}
for _, key in ipairs({
  'ignore_whitespace', 'ignore_whitespace_change', 'ignore_whitespace_change_at_eol', 'ignore_cr_at_eol',
  'ignore_blank_lines', 'indent_heuristic', 'linematch', 'ctxlen', 'interhunkctxlen', 'result_type',
  'algorithm', 'on_hunk', 'nosuch', '',
}) do
  for _, value in ipairs(values) do
    case(key .. '=' .. value[1], { [key] = value[2] })
    case(key .. '=' .. value[1] .. ' indices', { [key] = value[2], result_type = key ~= 'result_type' and 'indices' or value[2] })
  end
end
for _, value in ipairs(values) do
  case('positional ' .. value[1], { value[2] })
end
case('nested key', { [{}] = 1 })
case('boolean key', { [true] = 1 })
case('number key', { [2.5] = 1 })
for i, wrong in ipairs({
  -- Two values of a wrong type are left out: which one is read first is the table's order.
  { result_type = 'x', algorithm = 'x' }, { result_type = 'x', linematch = 'x' },
  { algorithm = 'x', linematch = 'x' }, { on_hunk = 1, linematch = {} },
}) do
  case('wrong ' .. i, wrong)
end
out[#out + 1] = { 'hunks', vim.inspect(hunks) }
for i, args in ipairs({ { 'a' }, { 1, 'b' }, { 'a', 1 }, { 'a', 'b', 1 }, { 'a', 'b', 'x' } }) do
  out[#out + 1] = { 'args ' .. i, vim.inspect({ pcall(vim.text.diff, unpack(args)) }) }
end
vim.fn.writefile({ vim.json.encode(out) }, vim.env.OUT)
"""


def run(binary: Path, tmp: Path, name: str) -> list:
    home = tmp / name
    home.mkdir()
    (home / "probe.lua").write_text(PROBE, encoding="utf-8")
    out = home / "out.json"
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-c", "luafile probe.lua", "-c", "qa!"],
        env=editor_env(binary, home, OUT=str(out)), cwd=home, capture_output=True, text=True, timeout=60,
    )
    if not out.is_file():
        raise SystemExit(f"{binary}: no result\n{result.stderr[-2000:]}")
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="diff-options-") as directory:
        tmp = Path(directory).resolve()
        want = run(pinned_nvim(), tmp, "nvim")
        got = run(Path(sys.argv[1]).resolve(), tmp, "rvim")
    bad = [(w, g) for w, g in zip(want, got, strict=True) if w != g]
    for (name, w), (_, g) in bad[:40]:
        print(f"{name}:\n  nvim {w!r}\n  rvim {g!r}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} cases differ")
    print(f"PASS: {len(want)} vim.text.diff() calls answer as nvim's do")


if __name__ == "__main__":
    main()

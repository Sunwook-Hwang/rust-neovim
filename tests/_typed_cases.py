"""Types keys into a buffer in rvim and in the nvim oracle and compares what each leaves behind.

A case is a dict: `lines`, `keys` (in <> notation), and optionally `cursor` ([line, column]), `opts`
(option values) and `setup` (Lua run in the fresh buffer; its mappings apply to `keys`). The
report per case is the text, the cursor, the '[ and '] marks and the last inserted text.
"""
# make-test: skip import-only helper exercised by the typed-key parity tests

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

DRIVER = r"""
local dir = vim.env.CASES_DIR
local out = assert(io.open(dir .. '/out', 'w'))
local cases = vim.json.decode(assert(io.open(dir .. '/cases.json')):read('a'))
for _, case in ipairs(cases) do
  vim.cmd('silent! %bwipe! | enew! | messages clear | set all& | set noswapfile nomore')
  for name, value in pairs(case.opts or {}) do vim.o[name] = value end
  if case.setup then assert(loadstring(case.setup))() end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, case.lines)
  vim.api.nvim_win_set_cursor(0, case.cursor or { 1, 0 })
  vim.api.nvim_feedkeys(vim.keycode(case.keys), case.setup and 'tx' or 'ntx', false)
  out:write(vim.inspect({
    lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
    pos = { vim.fn.getpos('.'), vim.fn.getpos("'["), vim.fn.getpos("']") },
    inserted = vim.fn.getreg('.'),
    out_of_range = vim.fn.execute('messages'):find('E322:') ~= nil,
  }, { newline = ' ', indent = '' }):gsub('\n', '\\n') .. '\n')
  out:flush()
end
vim.cmd('qa!')
"""


def run(binary: Path, cases: list[dict[str, Any]]) -> list[str]:
    """One report per case; an editor that dies leaves its exit code in place of the rest."""
    with tempfile.TemporaryDirectory(prefix="typed-cases-") as d:
        tmp = Path(d).resolve()
        (tmp / "cases.json").write_text(json.dumps(cases), encoding="utf-8")
        (tmp / "driver.lua").write_text(DRIVER, encoding="utf-8")
        done = subprocess.run(
            [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(tmp / "driver.lua")],
            env=editor_env(binary, tmp, CASES_DIR=str(tmp)),
            cwd=tmp, timeout=170, check=False, stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        out = tmp / "out"
        text = out.read_text(encoding="utf-8", errors="backslashreplace") if out.exists() else ""
        reports = text.split("\n")[:-1]
    return reports + [f"<editor ended, exit code {done.returncode}>"] * (len(cases) - len(reports))


def compare(name: str, binary: str, cases: list[dict[str, Any]]) -> int:
    """Runs `cases` in both editors, prints the first differences; the exit code of the test."""
    got, want = run(Path(binary).resolve(), cases), run(pinned_nvim(), cases)
    bad = [i for i in range(len(cases)) if got[i] != want[i]]
    for i in bad[:10]:
        print(f"FAIL {json.dumps(cases[i], ensure_ascii=False)}\n  rvim: {got[i]}\n  nvim: {want[i]}",
              file=sys.stderr)
    print(f"{name}: {len(cases) - len(bad)}/{len(cases)} match")
    return 1 if bad else 0

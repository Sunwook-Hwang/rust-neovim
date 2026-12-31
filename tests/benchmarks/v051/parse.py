#!/usr/bin/env python3
# make-test: skip a measurement, for the release notes and docs/notes/v051-bench.md
"""Keys and colours while Tree-sitter parses large files: the numbers of the release notes that bench.py does not have.

Usage: parse.py ROUNDS NAME=EDITOR...      (the editors take turns; medians over the rounds)

- type: a character typed into a Lua file of 60,000 lines that has its colours: median and slowest key
- one:  such a file is shown for the first time: time until it has its colours, median and slowest key (`j`, `k`) until then
- six:  the same with six files in six windows
"""

from __future__ import annotations

import os
import statistics
import sys
import tempfile
import time
from pathlib import Path

from rows import Fixtures, RunContext, _measure_insert_keys, _spawn

LINES = 60_000
SHOW = """
local files = ...
vim.g.done = 0
vim.o.lines, vim.o.columns = 60, 120
for i, file in ipairs(files) do vim.cmd((i == 1 and 'edit ' or 'below split ') .. file) end
vim.api.nvim_win_set_cursor(0, { 2, 0 })
local start = vim.uv.hrtime()
for _, win in ipairs(vim.api.nvim_list_wins()) do
  local buf = vim.api.nvim_win_get_buf(win)
  if not vim.treesitter.highlighter.active[buf] then vim.treesitter.start(buf, 'lua') end
end
local timer = vim.uv.new_timer()
timer:start(1, 2, vim.schedule_wrap(function()
  if vim.g.done > 0 then return end
  for buf, h in pairs(vim.treesitter.highlighter.active) do
    if h.parsing or not vim.treesitter.get_parser(buf):is_valid(true) then return end
  end
  vim.g.done = (vim.uv.hrtime() - start) / 1e6
  timer:stop()
end))
"""


def source(path: Path) -> Path:
    body = "".join(
        f"local function f_{i}(a, b)\n  if a == {i} then return b .. 'text {i}' end -- note\n  return {{ a, key = b }}\nend\n"
        for i in range(LINES // 4)
    )
    path.write_text(body, encoding="utf-8")
    return path


def shown(ctx: RunContext, editor: Path, home: Path, files: list[Path]) -> tuple[float, list[float]]:
    ed = _spawn(ctx, editor, home)
    try:
        ed.settle(min_s=0.2, quiet_ms=100.0)
        ed.notify("nvim_exec_lua", [SHOW, [[str(file) for file in files]]])
        keys, down = [], True
        end = time.monotonic() + 60
        while time.monotonic() < end:
            before = ed.cursor
            keys.append(ed.key_latency("j" if down else "k", lambda: ed.cursor != before, timeout=30.0))
            down = not down
            if done := ed.lua("return vim.g.done or 0"):
                return float(done), keys[1:]  # the first one waits for the files to be opened
            time.sleep(0.002)
        raise TimeoutError("the files got no colours")
    finally:
        ed.close()


def typed(ctx: RunContext, editor: Path, home: Path, file: Path) -> list[float]:
    ed = _spawn(ctx, editor, home, args=[str(file)])
    try:
        ed.wait_first_screen("local function f_0", timeout=30.0)
        ed.lua("local b = vim.api.nvim_get_current_buf() "
               "if not vim.treesitter.highlighter.active[b] then vim.treesitter.start(b, 'lua') end")
        ed.settle(min_s=1.5, quiet_ms=400.0)
        return _measure_insert_keys(ed)
    finally:
        ed.close()


def main() -> None:
    rounds, editors = int(sys.argv[1]), dict(arg.split("=", 1) for arg in sys.argv[2:])
    seen: dict[tuple[str, str], list[float]] = {}
    with tempfile.TemporaryDirectory(prefix="bench-parse-") as name:
        root = Path(name).resolve()
        files = [source(root / f"big{i}.lua") for i in range(6)]
        ctx = RunContext(Fixtures(root / "fixtures"), "clean", None, [], {})
        for turn in range(rounds):
            for at, (editor, path) in enumerate(editors.items()):
                binary = Path(os.path.expanduser(path)).resolve()

                def home(what: str) -> Path:
                    folder = root / f"{turn}-{at}-{what}"
                    folder.mkdir()
                    return folder

                def keep(what: str, value: float) -> None:
                    seen.setdefault((what, editor), []).append(value)

                keys = typed(ctx, binary, home("type"), files[0])
                keep("type key", statistics.median(keys))
                keep("type slowest key", max(keys))
                for what, count in (("one", 1), ("six", 6)):
                    colours, keys = shown(ctx, binary, home(what), files[:count])
                    keep(f"{what} colours", colours)
                    keep(f"{what} key", statistics.median(keys or [0.0]))
                    keep(f"{what} slowest key", max(keys or [0.0]))
    for what in dict.fromkeys(what for what, _ in seen):
        cells = [f"{ed} {statistics.median(v):8.2f} [{min(v):.2f}-{max(v):.2f}]" for (w, ed), v in seen.items() if w == what]
        print(f"{what:18} ms | " + " | ".join(cells))


if __name__ == "__main__":
    main()

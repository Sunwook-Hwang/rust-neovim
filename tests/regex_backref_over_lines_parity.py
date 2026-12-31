#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity: what follows a back-reference to a group with a line break (#781).

Such a back-reference goes on to a later line in the middle of a step of the NFA engine. The classes
\\k \\K \\p \\P and the length of a character are those of the text there, the rest is asked of the
character that the step began with. `\\(\\n\\)\\1\\k\\{2,}` found nothing in rvim.
No line of TEXTS is empty behind the place where a step can reach it: nvim reads what lies behind the
end of the line in its memory then, and gives column 7 of an empty line.

usage: regex_backref_over_lines_parity.py [rvim-binary]
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
GROUPS = [r"\(\n\)", r"\(a\n\)", r"\(\_.\)", r"\(\n[ab]*\)", r"\(\_s\+\)", r"\([ab]\+\n[ab]\)", r"\(\n\n\)", r"\(x\)\=\(\n\)"]
FOLLOWS = ["", r"\k\{2,}", r"\K", r"\p\+", r"\P", r"\w", r"\i\+", r"\f", ".", "a", "é", r"\n", r"\_.", r"\_[ab]", r"\<", r"\>",
           "$", "^", r"\s*\k", r"\1", r"\(\k\)\@=", r"\(\n\)\@<=\k", r"\%2c", r"\%3l", r"\%C."]
BEFORE = ["", r"\k", r"\c", r"\Z", r"\%(b\|x\)*"]
TEXTS = [
    ["xx", ".oo", "foo bar", "zed"],
    ["a", "", "", "ab", "ab", "ab x"],
    ["ba", "ba", "ba", "éa", "éa"],
    ["b", "a", "b", "a", "-b", "a-"],
    [" x", " x", " x", " 1", " 1"],
]
SCRIPT = r"""
local fn, api = vim.fn, vim.api
local patterns, texts = unpack(vim.json.decode(fn.readfile('cases')[1]))
local answers = {}
for t, text in ipairs(texts) do
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  for _, p in ipairs(patterns) do
    for engine = 0, 2 do
      vim.o.regexpengine = engine
      local seen = {}
      for lnum = 1, #text do
        fn.cursor(lnum, 1)
        for _, flags in ipairs({ 'cnW', 'cnWe' }) do
          seen[#seen + 1] = table.concat(fn.searchpos(p, flags), ',')
        end
      end
      seen[#seen + 1] = fn.matchstr(table.concat(text, '\n'), p)
      answers[#answers + 1] = { t .. ' engine ' .. engine .. ' ' .. p, table.concat(seen, ' ') }
    end
  end
end
fn.writefile({ vim.json.encode(answers) }, 'answers')
vim.cmd('qall!')
"""


def ask(binary: Path, patterns: list[str]) -> list[list[str]]:
    with tempfile.TemporaryDirectory(prefix="backref-lines-") as tmp:
        home = Path(tmp)
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        (home / "cases").write_text(json.dumps([patterns, TEXTS]), encoding="utf-8")
        run = subprocess.run([str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"],
                             env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        if not (home / "answers").exists():
            raise SystemExit(f"FAIL: {binary} ended with {run.returncode}: {run.stderr[-600:].decode(errors='replace')}")
        return json.loads((home / "answers").read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    patterns = [before + group + (r"\2" if "=" in group else r"\1") + follow
                for before in BEFORE for group in GROUPS for follow in FOLLOWS]
    want, got = ask(Path(oracle_path()), patterns), ask(binary, patterns)
    wrong = [(w, g) for w, g in zip(want, got, strict=True) if w != g]
    for w, g in wrong[:12]:
        print(f"FAIL text {w[0]}\n  nvim {w[1]}\n  rvim {g[1]}")
    print(f"regex_backref_over_lines_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())

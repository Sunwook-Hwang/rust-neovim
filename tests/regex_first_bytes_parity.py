#!/usr/bin/env python3
"""Places where a match cannot start are skipped, and the matches stay those of nvim.

The NFA engine knows which bytes a match of most patterns starts with and looks at the other columns
only for the threads that already run. Seeded patterns start with classes, collections, look-arounds,
line ends and long alternations, over texts with combining characters, characters that fold into
ASCII, NULs and invalid bytes: in one string, through search() in a buffer, and with 'synmaxcol' as
the last column a match may start in. The cost check counts retired instructions: alternatives that
start nowhere in a long line must not make the search dearer.

usage: regex_first_bytes_parity.py <editor> [--seed N] [--count N]
"""

from __future__ import annotations

import argparse
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim
from regex_counted_repeat_parity import run

CLASSES = "iIkKfFpPsSdDxXoOwWhHaAlLuU"
ATOMS = [
    *(f"\\{c}" for c in CLASSES), *(f"\\_{c}" for c in "sdwalU"),
    *(f"[[:{name}:]]" for name in ("alpha", "digit", "space", "punct", "upper", "lower", "keyword", "print", "return")),
    "k", "K", "s", "S", "\u212a", "\u017f", "a", "Z", "é", "e", "\u0301", "e\u0301", "あ", "[a-f]", "[^a-f]", "[^é]",
    "[é-ü]", "[ -~]", "[+-é]", "[^[:alpha:]]", r"\_[a-c]", r"\_[^a-c]", "[k]", "[^s]", "[e\u0301]", "[[=a=]]",
    ".", r"\_.", "$", r"\n", r"\%$", "^", r"\%^", r"\%C", r"\%d65", r"\%[ab]", r"\~", r"\<", r"\>", r"\%3c", r"\%>4v",
]
TEXTS = ["aZkK s\u017f", "\u212ak\u017fs", "e\u0301a e", "x\u0301\u0301y", "あい k", "12 ab\tCD", "", "é\u0301Aé", "--+~~", "abc\u0301def\u0301"]


def patterns(rng: random.Random, count: int) -> list[str]:
    def piece(depth: int) -> str:
        atom = rng.choice(ATOMS)
        if depth and rng.random() < 0.4:
            atom = rng.choice([r"\(", r"\%("]) + r"\|".join(branch(depth - 1) for _ in range(rng.randrange(1, 5))) + r"\)"
            if rng.random() < 0.4:
                return atom + rng.choice([r"\@=", r"\@!", r"\@<=", r"\@<!", r"\@>"])
        plain = atom in ("^", "$", r"\<", r"\>", r"\%^", r"\%$", r"\%C", r"\%[ab]", r"\%3c", r"\%>4v")
        return atom if plain or rng.random() < 0.6 else atom + rng.choice(["*", r"\+", r"\=", r"\{-1,}", r"\{2}"])

    def branch(depth: int) -> str:
        return "".join(piece(depth) for _ in range(rng.randrange(1, 4)))

    return [f"\\%#={rng.choice('0222')}{rng.choice(['', '', chr(92) + 'c', chr(92) + 'Z'])}"
            + rng.choice(["", "", r"\zs", r"a\@<="]) + branch(2) for _ in range(count)]


SYNTAX = r"""
local input = vim.json.decode(io.open(vim.env.IN):read('a'))
local out = {}
vim.api.nvim_buf_set_lines(0, 0, -1, false, input.lines)
vim.cmd 'set redrawtime=100000'
for i, pattern in ipairs(input.patterns) do
  vim.cmd('syntax clear | set synmaxcol=' .. (i % 7 + 1))
  local ok, err = pcall(vim.cmd, 'syntax match A "' .. vim.fn.escape(pattern, '"') .. '"')
  local got = { ok and '' or err }
  for l = 1, ok and #input.lines or 0 do
    for c = 1, #input.lines[l] do
      local done, id = pcall(vim.fn.synID, l, c, 1)
      got[#got + 1] = id
      if not done then break end
    end
  end
  out[#out + 1] = got
end
io.open(vim.env.OUT, 'w'):write(vim.json.encode { out = out, cost = {} })
vim.cmd 'qa!'
"""
COST = r"""
let s:text = repeat('some words and-more ', 400)
let s:pattern = '\%#=2\%(' .. join(map(range($EXTRA), '"\\d\\w*" .. v:val'), '\|') .. '\)'
for i in range($ROUNDS)
  call match(s:text, s:pattern)
endfor
qa!
"""


def syntax(binary: Path, data: dict, work: Path) -> list:
    import regex_counted_repeat_parity as harness
    lua, harness.LUA = harness.LUA, SYNTAX
    try:
        return run(binary, data, work)["out"]
    finally:
        harness.LUA = lua


def instructions(binary: Path, work: Path, extra: int, rounds: int) -> int:
    script = work / "cost.vim"
    script.write_text(COST)
    done = subprocess.run(
        ["/usr/bin/time", "-l", binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", script],
        env=editor_env(binary, work, EXTRA=str(extra), ROUNDS=str(rounds)), stdin=subprocess.DEVNULL,
        capture_output=True, text=True, timeout=120)
    return int(re.search(r"(\d+)\s+instructions retired", done.stderr)[1])


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--seed", type=int, default=31)
    parser.add_argument("--count", type=int, default=1500)
    args = parser.parse_args()
    binary, oracle = args.binary.resolve(), pinned_nvim()
    rng = random.Random(args.seed)
    texts = TEXTS + ["".join(rng.choice("aabkKsSéあ\u0301\u212a -+1\t") for _ in range(rng.randrange(12))) for _ in range(8)]
    names, searches, syntaxes = (patterns(rng, n) for n in (args.count, args.count // 3, args.count // 5))
    data = {"cases": [{"pattern": p, "texts": texts} for p in names], "searches": searches,
            "lines": texts, "atoms": []}
    report = ""
    with tempfile.TemporaryDirectory(prefix="regex-first-") as name:
        work = Path(name).resolve()
        if oracle.is_file():
            got, want = (run(e, data, work)["out"] + syntax(e, {"patterns": syntaxes, "lines": texts}, work)
                         for e in (binary, oracle))
            wrong = [f"{n!r}\n  nvim {w}\n  got  {g}"
                     for n, w, g in zip(names + searches + syntaxes, want, got, strict=True) if w != g]
            if wrong:
                raise SystemExit(f"FAIL {len(wrong)} of {len(want)}\n" + "\n".join(wrong[:8]))
        # nvim itself pays for every alternative.
        if sys.platform == "darwin" and binary != oracle:
            few, many = (instructions(binary, work, n, 201) - instructions(binary, work, n, 1) for n in (1, 40))
            report = f", 40 alternatives cost {many / few:.2f}x of 1"
            if many > 3 * few + 2e7:
                raise SystemExit(f"FAIL alternatives that start nowhere make a search dearer{report}")
    print(f"PASS regex_first_bytes_parity ({len(names)} patterns, {len(searches)} searches, {len(syntaxes)} syntax{report})")


if __name__ == "__main__":
    main()

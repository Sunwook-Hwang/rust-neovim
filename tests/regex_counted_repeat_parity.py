#!/usr/bin/env python3
"""Counted repeats (`\\{n,m}`) match as in nvim, at a cost that depends on the text, not on n (#552).

The indent script for JavaScript searches '^.\\{3000,}' for every line. The matrix runs large counts
in both engines over texts around the count, with the errors for bad counts. A seeded set of
patterns with repeats, look-arounds and back references runs each compiled pattern over many texts:
an execution must not see what the last one left behind. The cost check compares the processor time
of two counts over the same short texts, so the load of the machine does not matter.
"""

from __future__ import annotations

import argparse
import json
import random
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local input = vim.json.decode(io.open(vim.env.IN):read('a'))
local out = {}
for _, case in ipairs(input.cases) do
  local ok, re = pcall(vim.regex, case.pattern)
  local got = { ok and 'ok' or re }
  for _, text in ipairs(ok and case.texts or {}) do
    if type(text) == 'table' then text = text[1]:rep(text[2]) end
    local done, from, to = pcall(re.match_str, re, text)
    got[#got + 1] = done and (from and from .. '-' .. to or 'none') or from
  end
  out[#out + 1] = got
end
-- Lines of a buffer: several lines and columns, through search().
vim.api.nvim_buf_set_lines(0, 0, -1, false, input.lines)
for _, pattern in ipairs(input.searches) do
  local got, at = {}, { 0, 0 }
  vim.fn.cursor(1, 1)
  for _ = 1, 12 do
    local ok, pos = pcall(vim.fn.searchpos, pattern, 'W')
    got[#got + 1] = ok and pos or { pos }
    if not ok or pos[1] == 0 then break end
  end
  out[#out + 1] = got
end
local function cpu()
  local usage = vim.uv.getrusage()
  return (usage.utime.sec + usage.stime.sec) * 1e6 + usage.utime.usec + usage.stime.usec
end
local cost = {}
for _, atom in ipairs(input.atoms) do
  local best = {}
  for _ = 1, 5 do
    for i, count in ipairs { 200, 3000 } do
      local re = vim.regex(('\\%%#=2^%s\\{%d,}'):format(atom, count))
      local from = cpu()
      for _ = 1, 4000 do re:match_str('short line') end
      best[i] = math.min(best[i] or math.huge, cpu() - from)
    end
  end
  cost[#cost + 1] = best
end
io.open(vim.env.OUT, 'w'):write(vim.json.encode { out = out, cost = cost })
vim.cmd 'qa!'
"""
ATOMS = {".": "a", r"\w": "a", "[a-z]": "a", r"\(ab\)": "ab", r"\%(a\|b\)": "a", "あ": "あ", r"\_.": "a"}


def matrix() -> list[dict]:
    cases = []
    for engine in (0, 1, 2):
        for atom, unit in ATOMS.items():
            for count in (1, 10, 200, 1000, 3000):
                texts = [["", 0], *([unit, n] for n in (1, count - 1, count, count + 1, 2 * count)), ["-", 5]]
                for limits in (f"{count},", f"{count}", f",{count}", f"{count},{count + 3}", f"-{count},", f"-,{count}"):
                    if count >= 1000 and "," == limits[0]:
                        continue
                    pattern = f"\\%#={engine}^{atom}\\{{{limits}}}"
                    cases.append({"pattern": pattern, "texts": texts[: 7 if count < 1000 else 5]})
                if count <= 200:
                    cases.append({"pattern": f"\\%#={engine}x\\={atom}\\{{{count},}}y\\=$", "texts": texts})
        for bad in ("32767,", "32768", "99999999999", "5,2", "-5,2", "a", "3", "0", "0,0", ",", "", "-", "1,2,3"):
            cases.append({"pattern": f"\\%#={engine}a\\{{{bad}}}", "texts": [["a", 0], ["a", 4]]})
            cases.append({"pattern": f"\\%#={engine}a\\{{{bad}", "texts": [["a", 4]]})
        for twice in (r"a\{2}\{3}", r"\(a\{2}\)\{3}", r"\(a\{2,}\)\{3,}b", r"\(\)\{5}", r"\(a*\)\{4}", r"\(a\|ab\)\{3}c"):
            cases.append({"pattern": f"\\%#={engine}{twice}", "texts": [["a", 6], ["a", 7], "aababc", "aaaaaaaab", ""]})
    return cases


def fuzz(seed: int, count: int) -> tuple[list[dict], list[str]]:
    """Random patterns with random texts; the same grammar for search() over the buffer."""
    rng = random.Random(seed)

    def piece(depth: int) -> str:
        atom = rng.choice(["a", "b", ".", r"\w", "[ab]", "[^a]", r"\<", r"\>", "あ", r"\s", "c"])
        if depth and rng.random() < 0.45:
            kind = rng.choice([r"\(", r"\(", r"\%("])
            atom = f"{kind}{branch(depth - 1)}{rng.choice(['', chr(92) + '|' + branch(depth - 1)])}\\)"
            if rng.random() < 0.4:
                return atom + rng.choice([r"\@=", r"\@!", r"\@<=", r"\@<!", r"\@3<=", r"\@>"])
        low = rng.randrange(4)
        repeat = [r"\{%d,}" % low, r"\{%d,%d}" % (low, low + rng.randrange(4)), r"\{-%d,}" % low, r"\{%d}" % low, "*", r"\+", r"\="]
        return atom + (rng.choice(repeat) if rng.random() < 0.5 and atom not in (r"\<", r"\>") else "")

    def branch(depth: int) -> str:
        return "".join(piece(depth) for _ in range(rng.randrange(1, 4)))

    def pattern() -> str:
        text = branch(2)
        if rng.random() < 0.2:
            text += rng.choice([r"\1", r"\zs" + piece(1), r"\ze" + piece(1), "$", r"\n" + piece(1)])
        return f"\\%#={rng.randrange(3)}{rng.choice(['', '', '^', chr(92) + 'c'])}{text}"

    texts = ["".join(rng.choice("aaabbcあ -A") for _ in range(rng.randrange(14))) for _ in range(16)]
    return [{"pattern": pattern(), "texts": texts} for _ in range(count)], [pattern() for _ in range(count // 3)]


def run(binary: Path, data: dict, work: Path) -> dict:
    (work / "in").write_text(json.dumps(data), encoding="utf-8")
    (work / "t.lua").write_text(LUA, encoding="utf-8")
    out = work / "out"
    out.unlink(missing_ok=True)
    env = editor_env(binary, work, IN=str(work / "in"), OUT=str(out))
    command = [str(binary), "--clean", "-n", "--headless", "-S", str(work / "t.lua")]
    done = subprocess.run(command, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300)
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-600:]}")
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--seed", type=int, default=552)
    parser.add_argument("--count", type=int, default=900)
    args = parser.parse_args()
    binary, oracle = args.binary.resolve(), pinned_nvim()
    cases, searches = fuzz(args.seed, args.count)
    cases = matrix() + cases
    lines = [text for text in cases[-1]["texts"] for _ in range(2)]
    data = {"cases": cases, "searches": searches, "lines": lines, "atoms": [".", r"\w", "[a-z]", r"\(ab\)", "あ"]}
    with tempfile.TemporaryDirectory(prefix="regex-count-") as name:
        work = Path(name).resolve()
        got = run(binary, data, work)
        if oracle.is_file():
            want = run(oracle, data, work)["out"]
            names = [case["pattern"] for case in cases] + searches
            wrong = [f"{n!r}\n  nvim {w}\n  got  {g}" for n, w, g in zip(names, want, got["out"], strict=True) if w != g]
            if wrong:
                raise SystemExit(f"FAIL {len(wrong)} of {len(names)}\n" + "\n".join(wrong[:12]))
    slow = [f"{atom}: {small} -> {large} us" for atom, (small, large) in zip(data["atoms"], got["cost"]) if large > 10 * small + 3000]
    if slow:
        raise SystemExit("FAIL cost of a short text grows with the count (200 -> 3000): " + "; ".join(slow))
    print(f"PASS regex_counted_repeat_parity ({len(cases)} patterns, {len(searches)} searches, cost {got['cost']})")


if __name__ == "__main__":
    main()

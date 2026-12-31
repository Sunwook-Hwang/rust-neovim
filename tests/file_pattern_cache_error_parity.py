#!/usr/bin/env python3
"""#102: 'wildignore' patterns keep nvim 0.12.6 error timing under the RS-217 compiled-pattern cache.

A malformed part must raise its error on every call, not only when the cache is filled, and must not
raise once an earlier part has matched (match_file_list stops at the first match).
Usage: file_pattern_cache_error_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local out = {}
local function step(wig)
  vim.o.wildignore = wig
  local ok, value = pcall(vim.fn.glob, 'a.txt', 0, 1)
  if ok then value = #value else value = tostring(value):match('E%d+:.*') end
  out[#out + 1] = { wig, ok, value }
end
for _, wig in ipairs({
  '{', '{', '{',                      -- error every time, not only on the cache fill
  '*.txt,{', '*.txt,{',               -- earlier match: the bad part is never reached
  '*.lua,{', '*.lua,{',               -- no earlier match: error every time
  '*.lua,{,*.txt',                    -- the bad part stops the scan before *.txt
  '}', '}',                           -- E219 every time
  'a.*', '', '*.txt',                 -- valid lists still work
  'x1', 'x2', 'x3', 'x4', '{',        -- evicted from the cache and refilled
  '*.lua,[', '*.lua,[', '*.lua,\\(', '*.lua,\\(',
}) do step(wig) end
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = [
    ["{", False, "E220: Missing }."], ["{", False, "E220: Missing }."], ["{", False, "E220: Missing }."],
    ["*.txt,{", True, 0], ["*.txt,{", True, 0],
    ["*.lua,{", False, "E220: Missing }."], ["*.lua,{", False, "E220: Missing }."],
    ["*.lua,{,*.txt", False, "E220: Missing }."],
    ["}", False, "E219: Missing {."], ["}", False, "E219: Missing {."],
    ["a.*", True, 0], ["", True, 1], ["*.txt", True, 0],
    ["x1", True, 1], ["x2", True, 1], ["x3", True, 1], ["x4", True, 1], ["{", False, "E220: Missing }."],
    ["*.lua,[", True, 1], ["*.lua,[", True, 1],
    ["*.lua,\\(", False, "E54: Unmatched \\("], ["*.lua,\\(", False, "E54: Unmatched \\("],
]


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="filepat-") as tmp:
        Path(tmp, "a.txt").write_text("one\n")
        Path(tmp, "case.lua").write_text(CASE)
        r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"],
                           env=editor_env(binary), cwd=tmp, capture_output=True, text=True, timeout=20, stdin=subprocess.DEVNULL)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:200]!r} err={r.stderr[:200]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    ok = isinstance(got, list) and got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim wildignore error timing: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = got == want
        print(f"[{'OK' if same else 'FAIL'}] equal to nvim oracle" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())

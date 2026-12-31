#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.fs path functions, rvim vs official Neovim.

Trailing-slash dirname/basename, empty-string
dirname/normalize. Every case runs vim.fs.<fn> on both editors; the cases cover dirname,
basename, joinpath, normalize (also with expand_env = false), parents, abspath, relpath and
ext, with inputs that include a trailing slash, "", "/", "//", "///", backslashes and drive
letters, ".", "..", "~", "$VAR" and non-ASCII names. An error must be an error on both sides.
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import json
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PATHS = [
    "", "/", "//", "///", "a", "a/", "a//", "a/b", "a/b/", "a//b", "a/b//",
    "/a", "/a/", "/a/b", "/a/b/", "/a/b//", "//a", "//a/b", "///a",
    ".", "..", "./", "./a", "../a", "a/./b", "a/../b", "/../a", "/a/./b/../c",
    "a/b/../..", "a/b/../../..", "../../a", ".hidden", "a/.b",
    "C:\\a\\b", "C:/a/b", "C:", "a\\b\\", "\\\\srv\\share",
    "~", "~/x", "~foo", "$HOME/x", "$RVIM_FS_PARITY_UNSET/x", "a$/b",
    "a b/c", "\u65e5\u672c/\u8a9e/", "x.tar.gz", "/a/b.c/",
]
JOINS = [
    ["a", "b"], ["a/", "b"], ["a", "/b"], ["/", "a"], ["", "a"], ["a", ""], ["a//", "//b"],
    ["a\\", "b"], ["/a", "b", "c/"], ["a"], ["", ""], ["//", "a"], [".", "..", "a"],
]
RELS = [
    ["/a", "/a/b"], ["/a/", "/a/b/c"], ["/a", "/a"], ["/a", "/b"], ["/", "/a"],
    ["a", "a/b"], ["/a/b", "/a"], ["/a/b/", "/a/b/../b/c"], ["/a", "/ab"],
]
PATH_FUNCS = ["dirname", "basename", "normalize", "parents", "abspath", "ext"]

PROBE = r"""
local cases = vim.json.decode(vim.fn.readfile(vim.env.FS_PATH_CASES)[1])
local function norm(ok, v)
  if not ok then return 'ERR' end
  if v == nil or v == vim.NIL then return false end
  return v
end
local results = {}
for _, c in ipairs(cases) do
  local fn, args, opts = c[1], c[2], c[3]
  local ok, v
  if fn == 'parents' then
    ok, v = pcall(function()
      local out = {}
      for dir in vim.fs.parents(args[1]) do out[#out + 1] = dir end
      return out
    end)
  elseif opts then
    ok, v = pcall(vim.fs[fn], args[1], opts)
  else
    ok, v = pcall(vim.fs[fn], unpack(args))
  end
  results[#results + 1] = { fn = fn, args = args, opts = opts and true or false, value = norm(ok, v) }
end
vim.fn.writefile({ vim.json.encode(results) }, vim.env.PARITY_RESULT)
"""


def main() -> int:
    cases: list = []
    for fn in PATH_FUNCS:
        cases += [[fn, [p]] for p in PATHS]
    cases += [["normalize", [p], {"expand_env": False}] for p in PATHS if "$" in p or "~" in p]
    cases += [["joinpath", parts] for parts in JOINS]
    cases += [["relpath", pair] for pair in RELS]
    with tempfile.TemporaryDirectory(prefix="rvim-fs-parity-") as tmp:
        tmp = str(Path(tmp).resolve())
        cases_file = Path(tmp, "cases.json")
        cases_file.write_text(json.dumps(cases))
        # Same HOME and cwd for both editors so "~" and abspath expand identically.
        env = {"HOME": tmp, "FS_PATH_CASES": str(cases_file)}

        def check(got: list) -> list[str]:
            return [] if len(got) == len(cases) else [f"{len(got)} results for {len(cases)} cases"]

        return compare(Path(__file__).stem, PROBE, cwd=Path(tmp), env=env, check=check, timeout=60)


if __name__ == "__main__":
    raise SystemExit(main())

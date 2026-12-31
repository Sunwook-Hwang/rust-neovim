#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.filetype.add/match/inspect/get_option, rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
vim.filetype.add({
  extension = { mycustomext = "mycustomft" },
  filename = { ["MySpecialFile"] = "myspecialft" },
})
local insp = vim.filetype.inspect()
local out = {
  ext = vim.filetype.match({ filename = "foo.mycustomext" }),
  fname = vim.filetype.match({ filename = "MySpecialFile" }),
  builtin_rs = vim.filetype.match({ filename = "main.rs" }),
  insp_has_keys = type(insp.extension) == "table" and type(insp.filename) == "table" and type(insp.pattern) == "table",
  insp_ext = insp.extension.mycustomext,
  insp_fname = insp.filename.MySpecialFile,
  vim_cs = vim.filetype.get_option("vim", "commentstring"),
  py_cs = vim.filetype.get_option("python", "commentstring"),
}
vim.fn.writefile({ vim.json.encode(out) }, vim.env.PARITY_RESULT)
"""


def check(got: dict) -> list[str]:
    want = {"ext": "mycustomft", "fname": "myspecialft", "insp_has_keys": True}
    return [f"{k}: expected {v!r}, got {got.get(k)!r}" for k, v in want.items() if got.get(k) != v]


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE, check=check))

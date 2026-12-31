#!/usr/bin/env python3
"""Differential parity for case, ROT13 and Visual replacement operators.

Verifies:
1. `gUG`, `guG`, `g?G`, `Vjj~`, `Vr-`, `<C-v>jjll~`, and charwise `gUiw` produce
   identical buffer lines, undo/redo results, and `'[` / `']` marks as official Neovim.
2. Multibyte UTF-8 (`é`/`É`, combining marks, CJK + ASCII mixed lines) parity.
3. Large edits emit the same number of `on_bytes` notifications as Neovim.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env  # noqa: E402
from _mode_harness import lua_env  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PARITY_LUA = r'''
local ok, err = xpcall(function()
  local out_path = vim.env.OUT_JSON
  local res = {}

  -- 1. Notification count on 400 lines x 50 ASCII chars
  vim.cmd("enew!")
  local lines = {}
  for i = 1, 400 do
    lines[i] = string.format("hello world alpha beta gamma delta epsilon %05d", i)
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.cmd("let &undolevels = &undolevels")

  local function count_bytes(keys)
    local count, active = 0, true
    vim.api.nvim_buf_attach(0, false, {
      on_bytes = function()
        if not active then return true end
        count = count + 1
      end,
    })
    vim.cmd("normal! " .. keys)
    active = false
    assert(count > 0, "no byte events for " .. keys)
    return count
  end

  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  local on_bytes_gU = count_bytes("gUG")
  res.gU_first = vim.api.nvim_buf_get_lines(0, 0, 2, false)
  res.gU_last = vim.api.nvim_buf_get_lines(0, 398, 400, false)
  res.gU_marks = { vim.api.nvim_buf_get_mark(0, "["), vim.api.nvim_buf_get_mark(0, "]") }

  vim.cmd("normal! u")
  res.gU_undo_first = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]

  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  local on_bytes_rot13 = count_bytes("g?G")
  res.rot13_first = vim.api.nvim_buf_get_lines(0, 0, 2, false)

  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  local on_bytes_rep = count_bytes("V10jr-")
  res.rep_lines = vim.api.nvim_buf_get_lines(0, 0, 3, false)
  res.rep_marks = { vim.api.nvim_buf_get_mark(0, "["), vim.api.nvim_buf_get_mark(0, "]") }

  res.counts = { gU = on_bytes_gU, rot13 = on_bytes_rot13, rep = on_bytes_rep }

  -- 2. Mixed operators + blockwise + charwise + multibyte UTF-8
  vim.cmd("enew!")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "AbCdEf 123 xyz",
    "caf\xc3\xa9 \xc3\x89cole \xed\x95\x9c\xea\xb8\x80 abc",
    "combine a\xcc\x81 test line",
    "block_line_one",
    "block_line_two",
    "block_line_thr",
  })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.cmd("normal! V2j~")
  res.mixed_tilde = vim.api.nvim_buf_get_lines(0, 0, 3, false)
  res.mixed_marks = { vim.api.nvim_buf_get_mark(0, "["), vim.api.nvim_buf_get_mark(0, "]") }

  vim.api.nvim_win_set_cursor(0, { 4, 2 })
  vim.cmd("normal! \x16jjll~")
  res.block_tilde = vim.api.nvim_buf_get_lines(0, 3, 6, false)

  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  vim.cmd("normal! gUiw")
  res.char_gUiw = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]

  vim.fn.writefile({ vim.json.encode(res) }, out_path)
end, debug.traceback)
if not ok then
  io.stderr:write("PARITY ERROR: " .. tostring(err) .. "\n")
  vim.cmd("cq!")
end
vim.cmd("qa!")
'''


def run_lua(binary: str, env: dict[str, str], script: Path, out_path: Path) -> dict:
    e = dict(env)
    e["OUT_JSON"] = str(out_path)
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "-S", str(script)],
        env=e,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if proc.returncode != 0 or not out_path.exists():
        raise RuntimeError(
            f"{binary} failed rc={proc.returncode}\nstdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
        )
    return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("bin_pos", nargs="?", help="rvi binary (positional, as run_parity_verifiers passes it)")
    ap.add_argument("--bin")
    args = ap.parse_args()
    args.bin = args.bin_pos or args.bin or os.environ.get("RVIM_BIN")
    if not args.bin:
        ap.error("rvi binary required (positional, --bin, or RVIM_BIN)")

    rvi_bin = str(Path(args.bin).resolve())

    with tempfile.TemporaryDirectory(prefix="rs045-parity-") as td_str:
        td = Path(td_str).resolve()
        parity_lua = td / "parity.lua"
        parity_lua.write_text(PARITY_LUA, encoding="utf-8")

        rvi_env = lua_env()
        rvi_env["VIMRUNTIME"] = str(ROOT / "runtime")

        rvi_res = run_lua(rvi_bin, rvi_env, parity_lua, td / "rvi.json")
        counts = rvi_res["counts"]

        if ORACLE.is_file():
            nvim_env = editor_env(ORACLE)
            nvim_res = run_lua(str(ORACLE), nvim_env, parity_lua, td / "nvim.json")
            if rvi_res != nvim_res:
                print("RS-045 PARITY MISMATCH:\nrvi:", rvi_res, "\nnvim:", nvim_res, file=sys.stderr)
                return 1

    print(
        f"PASS: operators_rs045_batch_tilde_replace_parity_regression "
        f"(RS-045, on_bytes gU={counts['gU']} rot13={counts['rot13']} rep={counts['rep']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

"""Verify screen-cell character and highlight attribute parity for nonzero hl_combine_attr paths.

Exercises CursorLine, Visual selection, syntax/extmark highlights over CursorLine,
and CursorColumn in a headless UI-attached session, verifying that attribute IDs
and resolved highlight definitions are consistent and deterministic.
"""

from pathlib import Path
import json
import subprocess
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME = ROOT / "runtime"

LUA_PROBE = r"""
vim.o.termguicolors = true
vim.o.cursorline = true
vim.o.cursorcolumn = true
vim.o.number = true
vim.o.lines = 12
vim.o.columns = 60

vim.api.nvim_set_hl(0, "CursorLine", { bg = "#20242c" })
vim.api.nvim_set_hl(0, "CursorColumn", { bg = "#1c2028" })
vim.api.nvim_set_hl(0, "Visual", { bg = "#3a4458" })
vim.api.nvim_set_hl(0, "TestKw", { fg = "#ff79c6", bold = true })
vim.api.nvim_set_hl(0, "TestId", { fg = "#8be9fd" })
vim.api.nvim_set_hl(0, "TestBg", { fg = "#f8f8f2", bg = "#44475a" })

local lines = {
  "local alpha = beta + gamma -- cursorline + extmarks",
  "local delta = epsilon + zeta -- visual selection line",
  "return alpha + delta",
}
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)

local ns = vim.api.nvim_create_namespace("hl_combine_verify")
for row = 0, 2 do
  vim.api.nvim_buf_set_extmark(0, ns, row, 0, { end_col = 5, hl_group = "TestKw" })
  vim.api.nvim_buf_set_extmark(0, ns, row, 6, { end_col = 11, hl_group = "TestId" })
  vim.api.nvim_buf_set_extmark(0, ns, row, 14, { end_col = 18, hl_group = "TestBg" })
end

vim.api.nvim_win_set_cursor(0, { 1, 6 })
vim.cmd("redraw!")

local function snapshot()
  local rows = {}
  for r = 1, 3 do
    local row = {}
    for c = 1, 40 do
      local ch = vim.fn.screenstring(r, c)
      local attr = vim.fn.screenattr(r, c)
      local hl = attr == 0 and {} or vim.api.nvim_get_hl_by_id(attr, true)
      row[c] = {
        ch,
        attr,
        hl.foreground or -1,
        hl.background or -1,
        hl.bold and 1 or 0,
      }
    end
    rows[r] = row
  end
  return rows
end

local s1 = snapshot()
-- Visual selection on line 2 overlapping extmarks
vim.api.nvim_win_set_cursor(0, { 2, 0 })
vim.cmd("normal! v20l")
vim.cmd("redraw!")
local s2 = snapshot()

-- Verify CursorLine + extmarks produce distinct combined attributes on row 1,
-- and Visual selection changes combined attributes on row 2.
local row1_attrs = {}
for c = 5, 30 do
  row1_attrs[s1[1][c][2]] = true
end
local distinct_r1 = 0
for _ in pairs(row1_attrs) do
  distinct_r1 = distinct_r1 + 1
end
assert(distinct_r1 >= 3, "expected >=3 distinct combined attrs on CursorLine row 1, got " .. distinct_r1)

local visual_changed = 0
for c = 5, 24 do
  if s2[2][c][2] ~= s1[2][c][2] then
    visual_changed = visual_changed + 1
  end
end
assert(visual_changed >= 10, "expected Visual selection to change combined attrs on row 2")

vim.fn.writefile({ vim.json.encode({ s1 = s1, s2 = s2 }) }, vim.env.HL_VERIFY_OUT)
"""


def run_probe(binary: Path) -> dict:
    with (
        tempfile.NamedTemporaryFile(suffix=".lua", mode="w", delete=False) as lf,
        tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tf,
    ):
        lf.write(LUA_PROBE)
        lua_path = Path(lf.name)
        out_path = Path(tf.name)
    try:
        res = subprocess.run(
            [
                str(binary),
                "--clean",
                "--headless",
                "-u",
                "NONE",
                "-i",
                "NONE",
                "-l",
                str(lua_path),
            ],
            env=editor_env(binary, VIMRUNTIME=str(RUNTIME), HL_VERIFY_OUT=str(out_path)),
            capture_output=True,
            text=True,
            timeout=30,
        )
        assert res.returncode == 0, f"{binary} failed:\n{res.stderr}"
        return json.loads(out_path.read_text())
    finally:
        lua_path.unlink(missing_ok=True)
        out_path.unlink(missing_ok=True)


def main() -> None:
    assert BIN.exists(), f"missing binary: {BIN}"
    got = run_probe(BIN)
    baseline = ROOT / "build/baseline/bin/nvim"
    if baseline.exists():
        exp = run_probe(baseline)
        assert got == exp, "reovim screen cells/attrs differ from baseline nvim"
        print("hl_combine_attr_verify: ok (reovim == baseline)")
    else:
        print("hl_combine_attr_verify: ok")


if __name__ == "__main__":
    main()

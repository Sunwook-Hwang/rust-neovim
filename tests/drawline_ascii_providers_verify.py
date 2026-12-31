"""Verify drawline ASCII run fast path, W2#30 providers gate, and Arabic ASCII gate parity vs C baseline."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME = ROOT / "runtime"

LUA_PROBE = r"""
local out = {}

local function capture_screen(rows, cols)
  local grid = {}
  for r = 1, rows do
    local chars = {}
    local attrs = {}
    for c = 1, cols do
      chars[c] = vim.fn.screenstring(r, c)
      attrs[c] = vim.fn.screenattr(r, c)
    end
    grid[r] = { table.concat(chars), attrs }
  end
  return grid
end

vim.cmd("syntax off")
vim.o.lines = 14
vim.o.columns = 44
vim.o.number = false
vim.o.relativenumber = false
vim.o.signcolumn = "no"
vim.o.cursorline = false
vim.o.laststatus = 0
vim.o.ruler = false
vim.o.showcmd = false
vim.o.wrap = true

local buf = vim.api.nvim_get_current_buf()
local test_lines = {
  "plain ascii line with spaces 0123456789!",
  "combining: e\204\129 and a\204\136 next to ascii",
  "multibyte: 한글🚀 and ascii tail",
  "arabic: مرحبا بالعالم 123",
  "\tindented\twith\ttabs",
  string.rep("WrapLongAscii_", 5) .. "END",
  "static extmark target line here",
  "",
  "last plain line",
}
vim.api.nvim_buf_set_lines(buf, 0, -1, false, test_lines)

-- 1. Plain syntax-off redraw with 0 providers (exercises ASCII run + providers=false + arabic gate)
vim.api.nvim_win_set_cursor(0, { 1, 0 })
vim.cmd("redraw!")
out.plain_screen = capture_screen(12, 44)

-- 2. Static extmark with 0 active providers (verifies provider_end=i32::MAX doesn't clip extmarks)
local ns_static = vim.api.nvim_create_namespace("static_hl")
vim.api.nvim_buf_set_extmark(buf, ns_static, 6, 7, {
  end_col = 14,
  hl_group = "WarningMsg",
  virt_text = { { " [V]", "Title" } },
})
vim.cmd("redraw!")
out.static_extmark_screen = capture_screen(12, 44)

-- 3. Toggle cursorline, colorcolumn, list (must bypass ASCII run cleanly)
vim.o.cursorline = true
vim.o.colorcolumn = "10"
vim.o.list = true
vim.cmd("redraw!")
out.features_on_screen = capture_screen(12, 44)
vim.o.cursorline = false
vim.o.colorcolumn = ""
vim.o.list = false

-- 4. Decoration provider invocation order, arguments, count, and redraw parity
local log = {}
local ns1 = vim.api.nvim_create_namespace("prov_line")
local ns2 = vim.api.nvim_create_namespace("prov_range")
local ns3 = vim.api.nvim_create_namespace("prov_disabled")

vim.api.nvim_set_decoration_provider(ns1, {
  on_start = function()
    log[#log + 1] = { "p1_start" }
  end,
  on_win = function(_, _, b, top, bot)
    log[#log + 1] = { "p1_win", b == buf, top, bot }
    return true
  end,
  on_line = function(_, _, b, row)
    log[#log + 1] = { "p1_line", b == buf, row }
    if row == 0 then
      vim.api.nvim_buf_set_extmark(b, ns1, row, 0, {
        end_col = 5,
        hl_group = "ErrorMsg",
        ephemeral = true,
      })
    end
  end,
  on_end = function()
    log[#log + 1] = { "p1_end" }
  end,
})

vim.api.nvim_set_decoration_provider(ns2, {
  on_start = function()
    log[#log + 1] = { "p2_start" }
  end,
  on_win = function(_, _, b, top, bot)
    log[#log + 1] = { "p2_win", b == buf, top, bot }
    return true
  end,
  on_range = function(_, _, b, sr, sc, er, ec)
    log[#log + 1] = { "p2_range", b == buf, sr, sc, er, ec }
  end,
  on_end = function()
    log[#log + 1] = { "p2_end" }
  end,
})

vim.api.nvim_set_decoration_provider(ns3, {
  on_win = function()
    log[#log + 1] = { "p3_win_false" }
    return false
  end,
  on_line = function()
    log[#log + 1] = { "p3_line_SHOULD_NOT_FIRE" }
  end,
})

vim.cmd("redraw!")
out.provider_log = log
out.provider_screen = capture_screen(12, 44)

-- 5. Detach all providers -> must fire 0 callbacks and keep static extmark intact
vim.api.nvim_set_decoration_provider(ns1, {})
vim.api.nvim_set_decoration_provider(ns2, {})
vim.api.nvim_set_decoration_provider(ns3, {})
local before_detach_count = #log
vim.cmd("redraw!")
out.after_detach_new_events = #log - before_detach_count
out.after_detach_screen = capture_screen(12, 44)

-- 6. Explicit wrap-boundary (width-1, width, width+1, 2*width+5), linebreak, showbreak, breakindent
local wrap_lines = {
  string.rep("A", 43),                                       -- exact width - 1
  string.rep("B", 44),                                       -- exact width
  string.rep("C", 45),                                       -- width + 1 overflow
  "    indented words that should wrap cleanly across boundaries here and continue",
  "    alpha beta gamma delta epsilon zeta eta theta iota kappa lambda",
}
vim.api.nvim_buf_clear_namespace(buf, ns_static, 0, -1)
vim.api.nvim_buf_set_lines(buf, 0, -1, false, wrap_lines)
vim.api.nvim_win_set_cursor(0, { 1, 0 })

-- 6a. Plain wrap boundary overflow (0 providers, syntax off -> hits ASCII run fast path)
vim.o.wrap = true
vim.o.linebreak = false
vim.o.showbreak = ""
vim.o.breakindent = false
vim.cmd("redraw!")
out.wrap_boundary_screen = capture_screen(12, 44)

-- 6b. linebreak=true
vim.o.linebreak = true
vim.cmd("redraw!")
out.linebreak_screen = capture_screen(12, 44)

-- 6c. showbreak="++ " + breakindent=true (with linebreak=false to test ASCII run on continuation rows)
vim.o.linebreak = false
vim.o.showbreak = "++ "
vim.o.breakindent = true
vim.cmd("redraw!")
out.showbreak_breakindent_screen = capture_screen(12, 44)

-- 6d. linebreak + showbreak + breakindent all enabled together
vim.o.linebreak = true
vim.cmd("redraw!")
out.linebreak_showbreak_breakindent_screen = capture_screen(12, 44)

-- 6e. nowrap + listchars=extends:> overflow at exact width-1 / width / width+1
vim.o.wrap = false
vim.o.linebreak = false
vim.o.showbreak = ""
vim.o.breakindent = false
vim.o.listchars = "extends:>"
vim.cmd("redraw!")
out.nowrap_extends_screen = capture_screen(12, 44)

-- 7. Mid-row Normal bg mutation via on_range provider with cursorline + extmark (Low #10)
vim.o.wrap = true
vim.o.cursorline = true
vim.o.termguicolors = true
vim.api.nvim_set_hl(0, "Normal", { fg = "#ffffff", bg = "#101010" })
vim.api.nvim_set_hl(0, "CursorLine", { bg = "#303030" })
vim.api.nvim_set_hl(0, "MidRowMark", { fg = "#ff8800", bg = "#101010" })
local long_line = string.rep("abcdefghij", 18)
vim.api.nvim_buf_set_lines(buf, 0, -1, false, { long_line })
vim.api.nvim_win_set_cursor(0, { 1, 0 })
local ns_mid = vim.api.nvim_create_namespace("mid_row_hl")
vim.api.nvim_buf_set_extmark(buf, ns_mid, 0, 0, {
  end_col = #long_line,
  hl_group = "MidRowMark",
})
local range_calls = 0
vim.api.nvim_set_decoration_provider(ns_mid, {
  on_win = function()
    return true
  end,
  on_range = function(_, _, _, _, sc)
    range_calls = range_calls + 1
    if sc > 0 then
      vim.api.nvim_set_hl(0, "Normal", { fg = "#ffffff", bg = "#223344" })
    end
  end,
})
vim.cmd("redraw!")
out.mid_row_normal_bg_screen = capture_screen(6, 44)
vim.api.nvim_set_decoration_provider(ns_mid, {})

vim.fn.writefile({ vim.json.encode(out) }, vim.env.DRAWLINE_VERIFY_OUT)
"""


def run_probe(nvim_bin: Path, runtime: Path | None) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        probe_path = tmp / "probe.lua"
        out_path = tmp / "out.json"
        probe_path.write_text(LUA_PROBE, encoding="utf-8")
        env = editor_env(nvim_bin)
        env["DRAWLINE_VERIFY_OUT"] = str(out_path)
        if runtime is not None and runtime.exists():
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run(
            [
                str(nvim_bin),
                "--clean",
                "-u",
                "NONE",
                "--headless",
                "-c",
                f"luafile {probe_path}",
                "-c",
                "qa!",
            ],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{nvim_bin} failed (rc={proc.returncode}):\nstdout: {proc.stdout}\nstderr: {proc.stderr}"
            )
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=BIN)
    parser.add_argument("--baseline", type=Path, default=None)
    args = parser.parse_args()

    got = run_probe(args.bin, RUNTIME)
    assert got["after_detach_new_events"] == 0, got["after_detach_new_events"]
    assert any(ev[0] == "p1_line" for ev in got["provider_log"])
    assert any(ev[0] == "p2_range" for ev in got["provider_log"])
    assert not any(ev[0] == "p3_line_SHOULD_NOT_FIRE" for ev in got["provider_log"])

    if args.baseline is not None:
        exp = run_probe(args.baseline, RUNTIME)
        for key in sorted(exp.keys()):
            assert got.get(key) == exp[key], (
                f"parity mismatch on {key}:\n  got={got.get(key)}\n  exp={exp[key]}"
            )
        print("drawline_ascii_providers_verify: OK (differential parity with baseline)")
    else:
        print("drawline_ascii_providers_verify: OK")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for Bug #43:
1. TSQuery:disable_capture() / disable_pattern() invalidating TS_HL_CACHE (single-line & multiline).
2. #eq? / #not-eq? / #any-eq? @a @b with missing or multi-node @b (highlight & injection) + sibling predicates.
3. #offset! in injection queries: OOB positive/negative rows, negative col, unordered skip, and valid offset.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def find_parser_rtp() -> Path | None:
    candidates = [
        ROOT / "build/deps-0.12.6/usr/lib/nvim",
        ROOT / "build/reovim/lib/nvim",
        ROOT / "build/reovim-verify/lib/nvim",
        ORACLE.parent.parent / "lib/nvim",
    ]
    for c in candidates:
        if (c / "parser").is_dir():
            return c
    return None


PROBE = r"""
local api = vim.api
local fn = vim.fn
local ts = vim.treesitter

vim.o.columns = 100
vim.o.lines = 40
vim.o.swapfile = false
vim.g._ts_force_sync_parsing = true

-- Capture UI messages silently so headless redraw errors don't hang or pollute stdout.
vim.ui_attach(api.nvim_create_namespace("b43_ui"), { ext_messages = true }, function() end)

local out = {}

-- 1a. TSQuery:disable_capture() must invalidate TS_HL_CACHE
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local a = 1" })
  ts.query.set("lua", "highlights", [[ (identifier) @variable (number) @number ]])
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, "lua")
  vim.cmd("redraw!")
  local var_before = fn.screenattr(1, 7) ~= 0
  local num_before = fn.screenattr(1, 11) ~= 0
  ts.query.get("lua", "highlights").query:disable_capture("variable")
  api.nvim__redraw({ buf = buf, valid = false, flush = true })
  local var_after = fn.screenattr(1, 7) ~= 0
  local num_after = fn.screenattr(1, 11) ~= 0
  out.disable_capture = { var_before, num_before, var_after, num_after }
  ts.stop(buf)
  api.nvim_buf_delete(buf, { force = true })
end

-- 1b. TSQuery:disable_pattern() must invalidate TS_HL_CACHE
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local a = 1" })
  ts.query.set("lua", "highlights", [[ ; disable_pattern
    (identifier) @variable (number) @number ]])
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, "lua")
  vim.cmd("redraw!")
  local var_before = fn.screenattr(1, 7) ~= 0
  local num_before = fn.screenattr(1, 11) ~= 0
  ts.query.get("lua", "highlights").query:disable_pattern(1)
  api.nvim__redraw({ buf = buf, valid = false, flush = true })
  local var_after = fn.screenattr(1, 7) ~= 0
  local num_after = fn.screenattr(1, 11) ~= 0
  out.disable_pattern = { var_before, num_before, var_after, num_after }
  ts.stop(buf)
  api.nvim_buf_delete(buf, { force = true })
end

-- 1c. Multiline capture disabled via disable_capture() invalidates multiline cache
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local s = [[", "hello", "]]", "local x = 42" })
  ts.query.set("lua", "highlights", [[ (string) @string (number) @number ]])
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, "lua")
  vim.cmd("redraw!")
  local str_before = fn.screenattr(2, 1) ~= 0
  local num_before = fn.screenattr(4, 11) ~= 0
  ts.query.get("lua", "highlights").query:disable_capture("string")
  api.nvim__redraw({ buf = buf, valid = false, flush = true })
  local str_after = fn.screenattr(2, 1) ~= 0
  local num_after = fn.screenattr(4, 11) ~= 0
  out.disable_multiline = { str_before, num_before, str_after, num_after }
  ts.stop(buf)
  api.nvim_buf_delete(buf, { force = true })
end

-- 2a. #eq?, #not-eq?, #any-eq? with missing RHS capture must abort highlight redraw
for _, pred in ipairs({ "eq?", "not-eq?", "any-eq?", "not-any-eq?" }) do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local a = 1" })
  ts.query.set("lua", "highlights", string.format([[
    ((variable_list (identifier) @string (identifier)? @b) (#%s @string @b))
    (number) @number
  ]], pred))
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, "lua")
  vim.cmd("redraw!")
  out["missing_rhs_" .. pred] = fn.screenattr(1, 11) ~= 0
  ts.stop(buf)
  api.nvim_buf_delete(buf, { force = true })
end

-- 2b. #eq? with multi-node RHS capture must abort highlight redraw
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local a = 1", "local b = 2", "local c = 3" })
  ts.query.set("lua", "highlights", [[
    ((chunk (variable_declaration) @string (variable_declaration)+ @b) (#eq? @string @b))
    (number) @number
  ]])
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, "lua")
  vim.cmd("redraw!")
  out.multi_rhs_eq = fn.screenattr(3, 11) ~= 0
  ts.stop(buf)
  api.nvim_buf_delete(buf, { force = true })
end

-- 2c. #eq? @a @b when @a is missing (LHS empty) succeeds without error; single-node equal/unequal works
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local a, a = 1, 2", "local x, y = 3, 4" })
  ts.query.set("lua", "highlights", [[
    ((variable_list . (identifier) @string . (identifier) @b) (#eq? @string @b))
    (number) @number
  ]])
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, "lua")
  vim.cmd("redraw!")
  out.eq_capture_valid = {
    fn.screenattr(1, 7) ~= 0,
    fn.screenattr(1, 14) ~= 0,
    fn.screenattr(2, 7) ~= 0,
    fn.screenattr(2, 14) ~= 0,
  }
  ts.stop(buf)
  api.nvim_buf_delete(buf, { force = true })
end

-- 2d. Sibling predicates (#not-eq?, #lua-match?, #any-of?, #contains?, #match?) parity
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local FOO, bar, baz = 1, 2, 3" })
  ts.query.set("lua", "highlights", [[
    ((identifier) @constant (#lua-match? @constant "^[A-Z]+$"))
    ((identifier) @string (#any-of? @string "bar"))
    ((identifier) @keyword (#contains? @keyword "az"))
    ((identifier) @type (#match? @type "^bar$"))
    ((number) @number (#not-eq? @number "2"))
  ]])
  api.nvim_win_set_buf(0, buf)
  ts.start(buf, "lua")
  vim.cmd("redraw!")
  out.sibling_preds = {
    fn.synIDattr(fn.screenattr(1, 7), "name"),
    fn.synIDattr(fn.screenattr(1, 12), "name"),
    fn.synIDattr(fn.screenattr(1, 17), "name"),
    fn.screenattr(1, 23) ~= 0,
    fn.screenattr(1, 26) ~= 0,
    fn.screenattr(1, 29) ~= 0,
  }
  ts.stop(buf)
  api.nvim_buf_delete(buf, { force = true })
end

-- 2e. #eq? missing RHS in injection query must raise error
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local a = [[hello]]" })
  ts.query.set("lua", "injections", [[
    ((variable_list (identifier) @a (identifier)? @b) (#eq? @a @b) (#set! injection.language "lua"))
  ]])
  local ok, err = pcall(function() return ts.get_parser(buf, "lua"):parse(true) end)
  out.inj_missing_rhs_eq = { ok, ok and "OK" or (tostring(err):match("assertion failed") ~= nil) }
  api.nvim_buf_delete(buf, { force = true })
end

-- 3a. OOB positive #offset! in injection query raises 'Index out of bounds'
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local s = [[hello]]" })
  ts.query.set("lua", "injections", [[
    ((string_content) @injection.content
      (#set! injection.language "lua")
      (#offset! @injection.content 0 0 99 0))
  ]])
  local ok, err = pcall(function() return ts.get_parser(buf, "lua"):parse(true) end)
  out.inj_oob_pos_row = { ok, ok and "OK" or (tostring(err):match("Index out of bounds") ~= nil) }
  api.nvim_buf_delete(buf, { force = true })
end

-- 3b. OOB negative row #offset! in injection query raises 'Index out of bounds'
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local s = [[hello]]" })
  ts.query.set("lua", "injections", [[
    ((string_content) @injection.content
      (#set! injection.language "lua")
      (#offset! @injection.content -5 0 0 0))
  ]])
  local ok, err = pcall(function() return ts.get_parser(buf, "lua"):parse(true) end)
  out.inj_oob_neg_row = { ok, ok and "OK" or (tostring(err):match("Index out of bounds") ~= nil) }
  api.nvim_buf_delete(buf, { force = true })
end

-- 3c. Negative col #offset! in injection query matches nvim 0.12.6 error
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local s = [[hello]]" })
  ts.query.set("lua", "injections", [[
    ((string_content) @injection.content
      (#set! injection.language "lua")
      (#offset! @injection.content 0 -99 0 0))
  ]])
  local ok, err = pcall(function() return ts.get_parser(buf, "lua"):parse(true) end)
  out.inj_neg_col = { ok, ok and "OK" or (tostring(err):match("Range value out of bounds") ~= nil) }
  api.nvim_buf_delete(buf, { force = true })
end

-- 3d. Unordered #offset! (start > end) skips offset and succeeds with original range
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local s = [[local x = 1]]" })
  ts.query.set("lua", "injections", [[
    ((string_content) @injection.content
      (#set! injection.language "lua")
      (#offset! @injection.content 0 99 0 0))
  ]])
  local parser = ts.get_parser(buf, "lua")
  local ok = pcall(function() parser:parse(true) end)
  local children = parser:children()
  local child_ranges = children.lua and children.lua:included_regions() or {}
  out.inj_unordered_skip = { ok, child_ranges }
  api.nvim_buf_delete(buf, { force = true })
end

-- 3e. Valid in-bounds #offset! trims injection range accurately
do
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, { "local s = [[ local x = 1 ]]" })
  ts.query.set("lua", "injections", [[
    ((string_content) @injection.content
      (#set! injection.language "lua")
      (#offset! @injection.content 0 1 0 -1))
  ]])
  local parser = ts.get_parser(buf, "lua")
  local ok = pcall(function() parser:parse(true) end)
  local children = parser:children()
  local child_ranges = children.lua and children.lua:included_regions() or {}
  out.inj_valid_offset = { ok, child_ranges }
  api.nvim_buf_delete(buf, { force = true })
end

io.stderr:write("RESULT_JSON=" .. vim.json.encode(out) .. "\n")
"""


def run_probe(binary: Path, runtime: Path | None, parser_rtp: Path | None) -> dict:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    rtp_line = f"vim.opt.rtp:prepend({json.dumps(str(parser_rtp))})\n" if parser_rtp else ""
    with tempfile.TemporaryDirectory(prefix="ts-hl-b43-") as td:
        script = Path(td) / "probe.lua"
        script.write_text(
            rtp_line
            + "local _ok, _err = xpcall(function()\n"
            + PROBE
            + "\nend, debug.traceback)\n"
            + "if not _ok then io.stderr:write('LUA_ERR: ' .. tostring(_err) .. '\\n'); vim.cmd('cq!') end\n"
            + "vim.cmd('qa!')\n",
            encoding="utf-8",
        )
        proc = subprocess.run(
            [str(binary), "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(script)],
            capture_output=True,
            stdin=subprocess.DEVNULL,
            text=True,
            env=env,
            timeout=30,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{binary} failed (rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
            )
        for line in (proc.stderr + "\n" + proc.stdout).splitlines():
            if line.startswith("RESULT_JSON="):
                return json.loads(line[len("RESULT_JSON=") :])
        raise RuntimeError(
            f"{binary} produced no RESULT_JSON:\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )


def main() -> int:
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <rvim-binary>", file=sys.stderr)
        return 2
    cand = Path(sys.argv[1]).resolve()
    if not cand.exists():
        print(f"Candidate binary not found: {cand}", file=sys.stderr)
        return 2
    if not ORACLE.exists():
        print(f"Oracle nvim 0.12.6 not found: {ORACLE}", file=sys.stderr)
        return 2

    parser_rtp = find_parser_rtp()
    base_res = run_probe(ORACLE, None, parser_rtp)
    cand_res = run_probe(cand, ROOT / "runtime", parser_rtp)

    mismatches = []
    for k in sorted(set(base_res) | set(cand_res)):
        if base_res.get(k) != cand_res.get(k):
            mismatches.append((k, base_res.get(k), cand_res.get(k)))

    if mismatches:
        print("FAIL: Bug #43 treesitter_hl parity mismatches vs nvim 0.12.6:", file=sys.stderr)
        for k, bv, cv in mismatches:
            print(f"  {k}:\n    nvim 0.12.6: {bv!r}\n    rvim       : {cv!r}", file=sys.stderr)
        return 1

    # Sanity assertions so oracle+cand cannot both vacuously pass
    assert base_res["disable_capture"] == [True, True, False, True], base_res["disable_capture"]
    assert base_res["disable_pattern"] == [True, True, False, True], base_res["disable_pattern"]
    assert base_res["disable_multiline"] == [True, True, False, True], base_res["disable_multiline"]
    assert base_res["missing_rhs_eq?"] is False
    assert base_res["multi_rhs_eq"] is False
    assert base_res["inj_oob_pos_row"] == [False, True], base_res["inj_oob_pos_row"]
    assert base_res["inj_oob_neg_row"] == [False, True], base_res["inj_oob_neg_row"]
    assert base_res["inj_neg_col"] == [False, True], base_res["inj_neg_col"]
    assert base_res["inj_unordered_skip"][0] is True
    assert base_res["inj_valid_offset"][0] is True

    print(f"PASS: treesitter_hl_parity_bug43 ({len(base_res)} checks matched nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

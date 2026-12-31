#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for vim.diagnostic Bugs #41 and #42.

Covers:
- Bug #41a: false/nil col, end_lnum, end_col normalization (direct + metatable __index).
- Bug #41b: diag_count_sources with non-string truthy/falsy sources (source = 'if_many').
- Bug #42: query filters in get() and count():
  - opts.severity = true / false / float 1.5 / { min = false } / { min = 'WARN', max = false }
    / { min = false, max = 'WARN' } / { false } / { true } / { 1.5 }
  - opts.namespace = 'bad' / true / false / float 1.5
  - opts.lnum = 2.5 (single-line & multi-line) / false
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


def run_lua(binary: Path, runtime: Path | None, lua: str) -> dict:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    with tempfile.TemporaryDirectory(prefix="diag-b41-42-") as td:
        script = Path(td) / "probe.lua"
        script.write_text(
            "local _ok, _err = xpcall(function()\n"
            + lua
            + "\nend, debug.traceback)\n"
            + "if not _ok then io.stderr:write('LUA_ERR: ' .. tostring(_err) .. '\\n'); vim.cmd('cq!') end\n"
            + "vim.cmd('qa!')\n",
            encoding="utf-8",
        )
        proc = subprocess.run(
            [
                str(binary),
                "--clean",
                "--headless",
                "-u",
                "NONE",
                "-i",
                "NONE",
                "-S",
                str(script),
            ],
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


PROBE = r"""
local api = vim.api
vim.o.swapfile = false
vim.g._diag_sync_apply = true

local out = {}

-- Bug #41a: false col / end_lnum / end_col normalization
do
  local ns = api.nvim_create_namespace("b41_norm")
  local b = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(b, 0, -1, false, { "l0", "l1", "l2", "l3" })

  local d1 = { lnum = 1, col = false, end_lnum = false, end_col = false, message = "m1" }
  local d2 = { lnum = 1, col = 4, end_lnum = false, end_col = false, message = "m2" }
  local d3 = { lnum = 1, col = false, end_lnum = 3, end_col = 5, message = "m3" }
  local d4 = setmetatable({ lnum = 2, message = "m4" }, {
    __index = { col = false, end_lnum = false, end_col = false },
  })

  local ok_set, err_set = pcall(vim.diagnostic.set, ns, b, { d1, d2, d3, d4 })
  out.b41_set_ok = ok_set
  if ok_set then
    local got = vim.diagnostic.get(b, { namespace = ns })
    out.b41_norm_get = vim.tbl_map(function(d)
      return { d.lnum, d.col, d.end_lnum, d.end_col }
    end, got)
    out.b41_norm_mut = {
      { d1.lnum, d1.col, d1.end_lnum, d1.end_col },
      { d2.lnum, d2.col, d2.end_lnum, d2.end_col },
    }
  else
    out.b41_set_err = tostring(err_set)
  end
end

-- Bug #41b: diag_count_sources with non-string truthy & falsy sources
do
  local function float_lines_for_sources(srcs)
    local b = api.nvim_create_buf(false, true)
    api.nvim_buf_set_lines(b, 0, -1, false, { "hello" })
    for i, src in ipairs(srcs) do
      local ns = api.nvim_create_namespace("b41_src_" .. i .. "_" .. tostring(b))
      vim.diagnostic.set(ns, b, { { lnum = 0, source = src, message = "m" .. i } })
    end
    local fb = vim.diagnostic.open_float({ bufnr = b, scope = "b", source = "if_many" })
    local lines = fb and api.nvim_buf_get_lines(fb, 0, -1, false) or {}
    table.sort(lines)
    return lines
  end

  out.b41_if_many_str_num = float_lines_for_sources({ "a", 123 })
  out.b41_if_many_dup_num = float_lines_for_sources({ 123, 123 })
  out.b41_if_many_str_vs_num = float_lines_for_sources({ "123", 123 })
  out.b41_if_many_false_and_str = float_lines_for_sources({ false, "a" })
  out.b41_if_many_true_and_str = float_lines_for_sources({ true, "a" })
  out.b41_if_many_empty_and_zero = float_lines_for_sources({ "", 0 })
end

-- Bug #42: query filters in get() and count()
do
  local ns = api.nvim_create_namespace("b42_main")
  local b = api.nvim_create_buf(false, true)
  vim.diagnostic.set(ns, b, {
    { lnum = 2, end_lnum = 2, severity = 1, message = "e" },
    { lnum = 2, end_lnum = 3, severity = 2, message = "w" },
    { lnum = 4, end_lnum = 4, severity = 3, message = "i" },
  })

  out.b42_sev_true_get = #vim.diagnostic.get(b, { severity = true })
  out.b42_sev_true_cnt = vim.diagnostic.count(b, { severity = true })
  out.b42_sev_false_get = #vim.diagnostic.get(b, { severity = false })

  local ok_min_f, r_min_f = pcall(vim.diagnostic.get, b, { severity = { min = false } })
  out.b42_min_false = { ok_min_f, ok_min_f and #r_min_f or "ERR" }

  local ok_max_f, r_max_f = pcall(vim.diagnostic.get, b, { severity = { min = "WARN", max = false } })
  out.b42_max_false = { ok_max_f, ok_max_f and #r_max_f or "ERR" }

  local ok_min_f_max_w, r_min_f_max_w = pcall(vim.diagnostic.get, b, { severity = { min = false, max = "WARN" } })
  out.b42_min_false_max_warn = { ok_min_f_max_w, ok_min_f_max_w and #r_min_f_max_w or "ERR" }

  local ok_list_f, _ = pcall(vim.diagnostic.get, b, { severity = { false } })
  out.b42_list_false_ok = ok_list_f

  local ok_bad_ns_str, _ = pcall(vim.diagnostic.get, b, { namespace = "bad" })
  local ok_bad_ns_bool, _ = pcall(vim.diagnostic.get, b, { namespace = true })
  local ok_ns_false, r_ns_false = pcall(vim.diagnostic.get, b, { namespace = false })
  local ok_ns_float, r_ns_float = pcall(vim.diagnostic.get, b, { namespace = ns + 0.5 })
  out.b42_ns = {
    bad_str = ok_bad_ns_str,
    bad_bool = ok_bad_ns_bool,
    ns_false = { ok_ns_false, ok_ns_false and #r_ns_false or "ERR" },
    ns_float = { ok_ns_float, ok_ns_float and #r_ns_float or "ERR" },
  }

  out.b42_float_lnum_2_5 = #vim.diagnostic.get(b, { lnum = 2.5 })
  out.b42_float_lnum_2_5_cnt = vim.diagnostic.count(b, { lnum = 2.5 })
  out.b42_lnum_false = #vim.diagnostic.get(b, { lnum = false })
  out.b42_sev_1_5_against_int = #vim.diagnostic.get(b, { severity = 1.5 })

  -- Float severity 1.5 & boolean severity true stored in diagnostics
  local b2 = api.nvim_create_buf(false, true)
  vim.diagnostic.set(ns, b2, { { lnum = 0, severity = 1.5, message = "x" } })
  out.b42_sev_1_5 = {
    exact = #vim.diagnostic.get(b2, { severity = 1.5 }),
    exact_1 = #vim.diagnostic.get(b2, { severity = 1 }),
    range_hit = #vim.diagnostic.get(b2, { severity = { min = 2, max = 1 } }),
    range_miss = #vim.diagnostic.get(b2, { severity = { min = 1.4, max = 1 } }),
    list_hit = #vim.diagnostic.get(b2, { severity = { 1.5 } }),
    cnt_range = vim.diagnostic.count(b2, { severity = { min = 2, max = 1 } })[1.5] or 0,
  }

  local b3 = api.nvim_create_buf(false, true)
  vim.diagnostic.set(ns, b3, { { lnum = 0, severity = true, message = "t" } })
  out.b42_sev_bool_true = {
    exact_true = #vim.diagnostic.get(b3, { severity = true }),
    exact_1 = #vim.diagnostic.get(b3, { severity = 1 }),
    list_true = #vim.diagnostic.get(b3, { severity = { true } }),
    cnt_true = vim.diagnostic.count(b3, { severity = true })[true] or 0,
  }
end

io.stderr:write("RESULT_JSON=" .. vim.json.encode(out) .. "\n")
"""


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: diagnostic_parity_bugs_41_42.py <rvi-binary>", file=sys.stderr)
        return 2
    cand = Path(sys.argv[1]).resolve()
    if not cand.exists():
        print(f"candidate binary not found: {cand}", file=sys.stderr)
        return 2
    if not ORACLE.exists():
        print(f"oracle nvim 0.12.6 not found: {ORACLE}", file=sys.stderr)
        return 2

    want = run_lua(ORACLE, None, PROBE)
    got = run_lua(cand, ROOT / "runtime", PROBE)

    mismatches = []
    for k in sorted(set(want.keys()) | set(got.keys())):
        if want.get(k) != got.get(k):
            mismatches.append((k, want.get(k), got.get(k)))

    if mismatches:
        print("FAIL: diagnostic parity mismatches for Bugs #41/#42:", file=sys.stderr)
        for k, w, g in mismatches:
            print(f"  {k}:\n    nvim 0.12.6: {w!r}\n    rvim:        {g!r}", file=sys.stderr)
        return 1

    print(f"PASS: diagnostic_parity_bugs_41_42 ({len(want)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

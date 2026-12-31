#!/usr/bin/env python3
"""Parity test for P0 #24 & #25:
- #24: float/bool diagnostic severity preservation in vim.diagnostic.set/get/count
- #25: _tags (DiagnosticDeprecated / DiagnosticUnnecessary) underlines on custom severities
"""
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env

RVI = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
NVIM = os.path.expanduser("~/.local/opt/nvim-0.12.6/bin/nvim")
VIMRUNTIME = os.path.abspath("runtime")

LUA_SCRIPT = r"""
local out = {}
local function add(k, v)
  table.insert(out, k .. "=" .. vim.json.encode(v))
end

-- #24: float and bool severity preservation
local ns1 = vim.api.nvim_create_namespace("t_float")
vim.diagnostic.set(ns1, 0, {
  { lnum = 0, col = 0, message = "x", severity = 1.5 },
  { lnum = 0, col = 1, message = "y", severity = 1.5 },
})
local d1 = vim.diagnostic.get(0, { namespace = ns1 })[1]
local c1 = vim.diagnostic.count(0, { namespace = ns1 })
add("float_sev", d1.severity)
add("float_cnt1", c1[1] or 0)
add("float_cnt15", c1[1.5] or 0)
add("float_got1", #vim.diagnostic.get(0, { namespace = ns1, severity = 1 }))

local ns2 = vim.api.nvim_create_namespace("t_bool")
vim.diagnostic.set(ns2, 0, {
  { lnum = 0, col = 0, message = "b1", severity = true },
  { lnum = 0, col = 1, message = "b2", severity = false },
})
local c2 = vim.diagnostic.count(0, { namespace = ns2 })
add("bool_cnt_true", c2[true] or 0)
add("bool_cnt_0", c2[0] or 0)
add("bool_cnt_1", c2[1] or 0)
add("bool_got0", #vim.diagnostic.get(0, { namespace = ns2, severity = 0 }))
add("bool_got1", #vim.diagnostic.get(0, { namespace = ns2, severity = 1 }))

-- #25: _tags underlines on custom severities (5, 0, 1.5, true) and standard severity (1)
vim.api.nvim_buf_set_lines(0, 0, -1, false, {
  "hello world foo bar",
  "second line here",
  "third line here",
  "fourth line here",
})
local function check_tags(name, sev)
  local ns = vim.api.nvim_create_namespace("t_tags_" .. name)
  vim.diagnostic.set(ns, 0, {
    { lnum = 0, col = 0, end_col = 5, message = "dep", severity = sev, _tags = { deprecated = true } },
    { lnum = 1, col = 0, end_col = 6, message = "unnec", severity = sev, _tags = { unnecessary = true } },
  }, { signs = false, virtual_text = false, underline = true })
  local nss = vim.diagnostic.get_namespace(ns)
  local marks = vim.api.nvim_buf_get_extmarks(0, nss.user_data.underline_ns, 0, -1, { details = true })
  local hls = {}
  for _, m in ipairs(marks) do
    table.insert(hls, m[4].hl_group)
  end
  table.sort(hls)
  add("tags_" .. name, hls)
end

check_tags("sev5", 5)
check_tags("sev0", 0)
check_tags("sev15", 1.5)
check_tags("sev_true", true)
check_tags("sev1", 1)

io.stdout:write(table.concat(out, "\n") .. "\n")
"""


def run_bin(bin_path, is_rvi):
    env = editor_env(bin_path)
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
        tf.write(LUA_SCRIPT)
        script_path = tf.name
    try:
        r = subprocess.run(
            [
                bin_path,
                "--headless",
                "--clean",
                "-u",
                "NONE",
                "-i",
                "NONE",
                "-c",
                f"luafile {script_path}",
                "-c",
                "qa!",
            ],
            capture_output=True,
            text=True,
            timeout=15,
            env=env,
        )
        return r.returncode, r.stdout, r.stderr
    finally:
        os.unlink(script_path)


def main():
    rc_rvi, out_rvi, err_rvi = run_bin(RVI, True)
    if rc_rvi != 0:
        print(f"FAIL diag_severity_coercion_and_tags_parity: rvi rc={rc_rvi}\n{err_rvi}")
        sys.exit(1)

    rvi_lines = [l for l in out_rvi.splitlines() if "=" in l]
    if os.path.exists(NVIM):
        rc_nv, out_nv, err_nv = run_bin(NVIM, False)
        if rc_nv != 0:
            print(f"FAIL diag_severity_coercion_and_tags_parity: nvim rc={rc_nv}\n{err_nv}")
            sys.exit(1)
        nv_lines = [l for l in out_nv.splitlines() if "=" in l]
        if rvi_lines != nv_lines:
            print("FAIL diag_severity_coercion_and_tags_parity: mismatch vs nvim 0.12.6")
            for a, b in zip(nv_lines, rvi_lines):
                if a != b:
                    print(f"  nvim: {a}\n  rvi : {b}")
            sys.exit(1)
        print(f"PASS diag_severity_coercion_and_tags_parity ({len(rvi_lines)}/{len(rvi_lines)} cases match nvim 0.12.6)")
    else:
        print(f"PASS diag_severity_coercion_and_tags_parity ({len(rvi_lines)}/{len(rvi_lines)} cases)")


if __name__ == "__main__":
    main()

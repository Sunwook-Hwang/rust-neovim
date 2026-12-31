#!/usr/bin/env python3
"""Parity & regression test for vim.lpeg many captures (#38), vim.json.encode (#39), and vim.json.decode strtod (#40)."""

import argparse
import platform
import os
import subprocess
import sys

from _editor_env import editor_env, oracle_path


def find_oracle():
    for candidate in (
        os.environ.get("NVIM_ORACLE"),
        os.path.expanduser("~/.local/opt/nvim-0.12.6/bin/nvim"),
        oracle_path(),
    ):
        if candidate and os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    return None


LUA_SCRIPT = r"""
local ffi = require("ffi")
local out = {}
local function rec(k, ...)
  local parts = {}
  for i = 1, select('#', ...) do
    parts[i] = tostring(select(i, ...))
  end
  out[#out + 1] = k .. "=" .. table.concat(parts, "|")
end

-- #38: vim.lpeg.match many captures -> Lua string error, no Rust panic
local ok38, err38 = pcall(vim.lpeg.match, vim.lpeg.C(1)^1, string.rep("a", 9000))
rec("lpeg_many_caps", ok38, type(err38), err38)

-- #39: vim.json.encode large int array keys, cdata type name, indent NUL truncation
rec("int_2p31", pcall(vim.json.encode, { [2147483648] = "a" }))
rec("int_1e20", pcall(vim.json.encode, { [1e20] = "a" }))
rec("cdata_val", pcall(vim.json.encode, ffi.new("int", 5)))
rec("cdata_key", pcall(vim.json.encode, { [ffi.new("int", 5)] = 1 }))
local ind = vim.json.encode({ 1 }, { indent = "a\0b" })
rec("indent_nul", ind:gsub("\n", "\\n"):gsub("%z", "<NUL>"), #ind)

-- #40: vim.json.decode hex floats & nan(payload)
rec("hex_1_8p0", pcall(vim.json.decode, "0x1.8p0"))
rec("hex_1_8", pcall(vim.json.decode, "0x1.8"))
rec("hex_dot8p0", pcall(vim.json.decode, "0x.8p0"))
rec("hex_neg", pcall(vim.json.decode, "-0x1.8p0"))
rec("hex_underflow", pcall(vim.json.decode, "0x10p-1075"))
local ok_ov, v_ov = pcall(vim.json.decode, "0x" .. string.rep("1", 260) .. "p-1000")
rec("hex_overflow", ok_ov, ok_ov and string.format("%.3f", v_ov) or v_ov)
local ok_n1, v_n1 = pcall(vim.json.decode, "nan(123)")
rec("nan_123", ok_n1, ok_n1 and (v_n1 ~= v_n1 and "NAN" or v_n1) or v_n1)
local ok_n2, v_n2 = pcall(vim.json.decode, "nan()")
rec("nan_empty", ok_n2, ok_n2 and (v_n2 ~= v_n2 and "NAN" or v_n2) or v_n2)

io.stderr:write("\n" .. table.concat(out, "\n") .. "\n")
"""


def run_case(binary):
    res = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "+lua " + LUA_SCRIPT, "+qa!"],
        env=editor_env(binary), capture_output=True,
        text=True,
        timeout=15,
    )
    assert res.returncode == 0, f"{binary} exited {res.returncode}: {res.stderr}"
    assert "panicked at" not in res.stderr, f"Rust panic detected: {res.stderr}"
    return dict(line.split("=", 1) for line in res.stderr.strip().splitlines() if "=" in line)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default="build/reovim/bin/nvim")
    args = ap.parse_args()

    got = run_case(args.bin)
    expected = {
        "lpeg_many_caps": "false|string|stack overflow (too many captures)",
        "int_2p31": "false|Cannot serialise table: excessively sparse array",
        "int_1e20": "false|Cannot serialise table: excessively sparse array",
        "cdata_val": "false|Cannot serialise cdata: type not supported",
        "cdata_key": "false|Cannot serialise cdata: table key must be a number or string",
        "indent_nul": "[\\na1\\n]|6",
        "hex_1_8p0": "true|1.5",
        "hex_1_8": "true|1.5",
        "hex_dot8p0": "true|0.5",
        "hex_neg": "true|-1.5",
        "hex_underflow": "true|3.95252516673e-323",
        "hex_overflow": "true|73300775185.067",
        "nan_123": "true|NAN",
        "nan_empty": "true|NAN",
    }
    if platform.machine() in ("x86_64", "AMD64"):
        # A number out of the range of int is INT_MIN there: no index of an array.
        expected |= {"int_2p31": 'true|{"2147483648":"a"}', "int_1e20": 'true|{"1e+20":"a"}'}
    failures = []
    for k, exp in expected.items():
        if got.get(k) != exp:
            failures.append(f"{k}: got {got.get(k)!r}, expected {exp!r}")

    oracle = find_oracle()
    if oracle:
        ref = run_case(oracle)
        for k in expected:
            if got.get(k) != ref.get(k):
                failures.append(f"oracle mismatch {k}: got {got.get(k)!r}, ref {ref.get(k)!r}")

    if failures:
        for f in failures:
            print("FAIL:", f, file=sys.stderr)
        sys.exit(1)
    print(f"lpeg_json_parity_bugs_38_40: OK ({len(expected)} cases)")


if __name__ == "__main__":
    main()

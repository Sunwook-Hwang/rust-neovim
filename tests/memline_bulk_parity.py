#!/usr/bin/env python3
"""Parity tests for RS-088 (ml_delete_range), RS-097 (linewise put), and RS-130 (:copen bulk fill)."""

import json
import os
import subprocess
import sys

from _editor_env import editor_env, oracle_path


def run_lua(bin_path: str, lua_code: str) -> dict:
    cmd = [
        bin_path,
        "--clean",
        "--headless",
        "-u",
        "NONE",
        "-i",
        "NONE",
        "-c",
        f"lua {lua_code}",
        "+qa!",
    ]
    res = subprocess.run(cmd, env=editor_env(bin_path), capture_output=True, text=True, timeout=30)
    if res.returncode != 0:
        raise RuntimeError(
            f"{bin_path} exited {res.returncode}\nstdout: {res.stdout}\nstderr: {res.stderr}"
        )
    for line in (res.stdout + "\n" + res.stderr).splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"Missing JSON output from {bin_path}: {res.stdout!r} {res.stderr!r}")


def probe(bin_path: str) -> dict:
    lua = r"""
        local out = {}

        -- 1) RS-088: range delete across partial and full DataBlocks + line2byte/byte2line parity
        local lines = {}
        for i = 1, 12000 do
            lines[i] = string.format("line_%05d_payload_abcdef_%d", i, i * 7)
        end
        vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
        local b_before = vim.fn.line2byte(12000)
        -- Delete a large middle range spanning dozens of DataBlocks (partial first + full middle + partial last)
        vim.cmd("150,11850delete")
        out.after_mid_del_count = vim.api.nvim_buf_line_count(0)
        out.after_mid_del_head = vim.api.nvim_buf_get_lines(0, 145, 155, false)
        out.after_mid_del_l2b_1 = vim.fn.line2byte(1)
        out.after_mid_del_l2b_150 = vim.fn.line2byte(150)
        out.after_mid_del_l2b_end = vim.fn.line2byte(vim.api.nvim_buf_line_count(0))
        out.after_mid_del_b2l = vim.fn.byte2line(out.after_mid_del_l2b_150)

        -- Delete to EOF (dG) and delete all (:%d)
        vim.api.nvim_win_set_cursor(0, {100, 0})
        vim.cmd("normal! dG")
        out.after_dG_count = vim.api.nvim_buf_line_count(0)
        out.after_dG_last = vim.api.nvim_buf_get_lines(0, -2, -1, false)
        vim.cmd("%delete")
        out.after_all_del = vim.api.nvim_buf_get_lines(0, 0, -1, false)

        -- 2) RS-097: linewise yank + put (multi-block) + count
        local plines = {}
        for i = 1, 2000 do
            plines[i] = string.format("paste_%04d_content", i)
        end
        vim.api.nvim_buf_set_lines(0, 0, -1, false, plines)
        vim.cmd("1,2000yank a")
        vim.cmd("%delete")
        vim.api.nvim_buf_set_lines(0, 0, -1, false, {"header", "footer"})
        vim.api.nvim_win_set_cursor(0, {1, 0})
        vim.cmd('normal! "ap')
        out.put_count = vim.api.nvim_buf_line_count(0)
        out.put_sample = {
            vim.api.nvim_buf_get_lines(0, 0, 3, false),
            vim.api.nvim_buf_get_lines(0, 1999, 2002, false),
        }
        out.put_l2b_end = vim.fn.line2byte(out.put_count)

        -- 3) RS-130: quickfix :copen with 3000 items, then replace with 500 items
        local qf1 = {}
        for i = 1, 3000 do
            qf1[i] = { filename = "src/mod_" .. (i % 20) .. ".rs", lnum = i, col = 1, text = "err " .. i }
        end
        vim.fn.setqflist(qf1, "r")
        vim.cmd("copen")
        out.qf1_count = vim.api.nvim_buf_line_count(0)
        out.qf1_sample = {
            vim.api.nvim_buf_get_lines(0, 0, 2, false),
            vim.api.nvim_buf_get_lines(0, 2998, 3000, false),
        }
        local qf2 = {}
        for i = 1, 500 do
            qf2[i] = { filename = "src/new.rs", lnum = i, col = 2, text = "warn " .. i }
        end
        vim.fn.setqflist(qf2, "r")
        out.qf2_count = vim.api.nvim_buf_line_count(0)
        out.qf2_sample = {
            vim.api.nvim_buf_get_lines(0, 0, 2, false),
            vim.api.nvim_buf_get_lines(0, 498, 500, false),
        }
        out.b_before = b_before
        io.write("JSON:" .. vim.json.encode(out) .. "\n")
    """
    return run_lua(bin_path, lua)


def main():
    args = [a for a in sys.argv[1:] if a != "--bin"]
    if not args:
        print(f"Usage: {sys.argv[0]} [--bin] <rvi-binary> [nvim-binary]", file=sys.stderr)
        sys.exit(2)
    rvi_bin = args[0]
    nvim_bin = args[1] if len(args) >= 2 else oracle_path()
    if not nvim_bin or not os.path.exists(nvim_bin):
        print("SKIP: official nvim not found", file=sys.stderr)
        sys.exit(1)

    rvi_res = probe(rvi_bin)
    nvim_res = probe(nvim_bin)
    assert rvi_res == nvim_res, f"RS-088/097/130 mismatch:\n  rvi:  {rvi_res}\n  nvim: {nvim_res}"
    print("  PASS memline_bulk_parity (RS-088 range delete + RS-097 linewise put + RS-130 :copen)")
    print("ALL MEMLINE BULK PARITY TESTS PASSED")


if __name__ == "__main__":
    main()

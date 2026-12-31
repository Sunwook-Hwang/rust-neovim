#!/usr/bin/env python3
"""Parity and cache-invalidation tests for RS-141 (getvcol ASCII fast path + 256-byte checkpoint cache)."""

import json
import os
import subprocess
import sys

from _editor_env import editor_env, oracle_path


def run_lua(bin_path: str, lua_code: str) -> str:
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
    return res.stdout + res.stderr


def run_probe(bin_path: str) -> list:
    lua = r"""
        local results = {}
        local function record(tag)
            local p = vim.api.nvim_win_get_cursor(0)
            results[#results + 1] = {tag, p[1], p[2], vim.fn.virtcol('.'), vim.fn.virtcol('$')}
        end

        -- 1) 40,000-byte ASCII + tabs + CJK + combining marks line (spans ~156 checkpoints)
        local chunk = "abcdef0123456789\txyz한글e\u{0301} "
        local long_line = string.rep(chunk, 1400)
        vim.api.nvim_buf_set_lines(0, 0, -1, false, {
            "short ascii line",
            "\t\tindented\twith\ttabs",
            "한글 wide e\u{0301} combining",
            long_line,
        })

        for _, ts in ipairs({8, 4}) do
            vim.bo.tabstop = ts
            for _, col in ipairs({0, 10, 255, 256, 257, 511, 512, 1024, 5000, 15000, 35000, #long_line - 1}) do
                vim.api.nvim_win_set_cursor(0, {4, col})
                record("long_ts" .. ts .. "_" .. col)
            end
            -- Step backward and forward across checkpoint boundaries
            for _, col in ipairs({35000, 34990, 20000, 1000, 256, 255, 0}) do
                vim.api.nvim_win_set_cursor(0, {4, col})
                record("step_ts" .. ts .. "_" .. col)
            end
        end

        -- 2) Edit the long line to verify changedtick invalidates the checkpoint cache
        vim.bo.tabstop = 8
        vim.api.nvim_win_set_cursor(0, {4, 10000})
        record("before_edit")
        vim.api.nvim_buf_set_text(0, 3, 10, 3, 10, {"\t\tINSERTED_한글_"})
        vim.api.nvim_win_set_cursor(0, {4, 10000})
        record("after_edit_10000")
        vim.api.nvim_win_set_cursor(0, {4, 25000})
        record("after_edit_25000")

        -- 3) Test list mode toggle & wrap toggle
        vim.wo.list = true
        vim.api.nvim_win_set_cursor(0, {2, 5})
        record("list_on")
        vim.wo.list = false
        vim.api.nvim_win_set_cursor(0, {2, 5})
        record("list_off")

        -- 4) 'list' and 'linebreak' on the long line
        for _, opt in ipairs({"list", "linebreak"}) do
            vim.wo[opt] = true
            for _, col in ipairs({300, 5000, 25000}) do
                vim.api.nvim_win_set_cursor(0, {4, col})
                record(opt .. "_long_" .. col)
            end
            vim.wo[opt] = false
        end

        -- 5) virtcol inside on_bytes, where changedtick still lags the new text
        vim.api.nvim_win_set_cursor(0, {4, 10000})
        record("before_on_bytes")
        vim.api.nvim_buf_attach(0, false, {
            on_bytes = function()
                local v = vim.fn.virtcol({4, 10001})
                results[#results + 1] = {"on_bytes", 4, 10000, v, v}
                return true
            end,
        })
        vim.api.nvim_buf_set_text(0, 3, 0, 3, 0, {"\t\t\t"})

        -- 6) a new buffer with the same changedtick and different text
        local function scratch(text)
            local b = vim.api.nvim_create_buf(false, true)
            vim.api.nvim_buf_set_lines(b, 0, -1, false, {text})
            vim.api.nvim_win_set_buf(0, b)
            vim.api.nvim_win_set_cursor(0, {1, 5000})
            record("scratch_" .. vim.b.changedtick)
            return b
        end
        local b1 = scratch(string.rep("abcdefgh", 1000))
        vim.api.nvim_buf_delete(b1, {force = true})
        scratch(string.rep("a\tb", 3000))

        -- 7) display=uhex toggle must invalidate checkpoint cache
        local uhex_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, uhex_buf)
        local uhex_line = string.rep("a", 10) .. "\001\002\127" .. string.rep("b", 520)
        vim.api.nvim_buf_set_lines(uhex_buf, 0, -1, false, {uhex_line})
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("uhex_off_1")
        vim.o.display = "uhex"
        record("uhex_on")
        vim.o.display = ""
        record("uhex_off_2")

        -- 8) Option-toggle matrix for VcolCacheKey completeness
        -- 8a) isprint toggle (changes g_chartab for 0x80..0xff)
        local isp_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, isp_buf)
        vim.api.nvim_buf_set_lines(isp_buf, 0, -1, false, {
            string.rep("a", 10) .. "\u{00a0}\u{00a1}\u{00a2}" .. string.rep("b", 520),
        })
        local saved_isprint = vim.o.isprint
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("isprint_default")
        vim.o.isprint = "@,162-255"
        record("isprint_narrow")
        vim.o.isprint = saved_isprint
        record("isprint_restored")

        -- 8b) ambiwidth toggle
        local amb_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, amb_buf)
        vim.api.nvim_buf_set_lines(amb_buf, 0, -1, false, {
            string.rep("a", 10) .. "\u{2026}\u{2500}\u{2502}" .. string.rep("b", 520),
        })
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("ambiwidth_single")
        vim.o.ambiwidth = "double"
        record("ambiwidth_double")
        vim.o.ambiwidth = "single"
        record("ambiwidth_single_2")

        -- 8c) setcellwidths() toggle
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("cellwidths_default")
        vim.fn.setcellwidths({{0x2500, 0x2502, 2}})
        record("cellwidths_custom")
        vim.fn.setcellwidths({})
        record("cellwidths_reset")

        -- 8d) emoji toggle
        local emo_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, emo_buf)
        vim.api.nvim_buf_set_lines(emo_buf, 0, -1, false, {
            string.rep("a", 10) .. "\u{2764}\u{fe0f}\u{1f600}" .. string.rep("b", 520),
        })
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("emoji_on")
        vim.o.emoji = false
        record("emoji_off")
        vim.o.emoji = true
        record("emoji_on_2")

        -- 8e) arabicshape & termbidi toggle (Arabic lam-alef ligature clustering)
        local ar_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, ar_buf)
        vim.api.nvim_buf_set_lines(ar_buf, 0, -1, false, {
            string.rep("a", 10) .. "\u{0644}\u{0627}\u{0644}\u{0627}" .. string.rep("b", 520),
        })
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("arshape_on")
        vim.o.arabicshape = false
        record("arshape_off")
        vim.o.arabicshape = true
        record("arshape_on_2")
        vim.o.termbidi = true
        record("termbidi_on")
        vim.o.termbidi = false
        record("termbidi_off")

        -- 8f) list + listchars tab: toggle and vartabstop toggle
        local tab_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, tab_buf)
        vim.api.nvim_buf_set_lines(tab_buf, 0, -1, false, {
            string.rep("a", 10) .. "\t\t\t" .. string.rep("b", 520),
        })
        local saved_lcs = vim.o.listchars
        vim.wo.list = true
        vim.o.listchars = "tab:> "
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("list_lcs_tab")
        vim.o.listchars = "eol:$"
        record("list_lcs_notab")
        vim.o.listchars = saved_lcs
        vim.wo.list = false
        record("list_off_tab")
        vim.bo.vartabstop = "4,12"
        record("vts_on")
        vim.bo.vartabstop = ""
        record("vts_off")

        -- 8g) wrap + number + cpo+=n (col_offsets change with wide chars)
        local wrap_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, wrap_buf)
        vim.api.nvim_buf_set_lines(wrap_buf, 0, -1, false, {
            string.rep("a한", 200) .. string.rep("b", 120),
        })
        vim.wo.wrap = true
        vim.wo.number = false
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("wrap_nonum")
        vim.wo.number = true
        record("wrap_num")
        vim.o.cpoptions = vim.o.cpoptions .. "n"
        record("wrap_num_cpo_n")
        vim.o.cpoptions = vim.o.cpoptions:gsub("n", "")
        vim.wo.number = false

        -- 9) on_bytes same-length in-place replacement (DataBlock pointer reused + changedtick lagged)
        local inp_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, inp_buf)
        vim.api.nvim_buf_set_lines(inp_buf, 0, -1, false, {
            string.rep("a", 120) .. "\t\t\t" .. string.rep("b", 400),
        })
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("inplace_before")
        local ob_idx = 0
        vim.api.nvim_buf_attach(inp_buf, false, {
            on_bytes = function()
                ob_idx = ob_idx + 1
                local v = vim.fn.virtcol(".")
                local v2 = vim.fn.virtcol({1, 401})
                results[#results + 1] = {"on_bytes_inplace_" .. ob_idx, 1, 400, v, v2}
            end,
        })
        -- '\t\t\t' -> 'xxx' (same 3-byte length)
        vim.api.nvim_buf_set_text(inp_buf, 0, 120, 0, 123, {"xxx"})
        record("inplace_after_xxx")
        -- 'xxx' -> '\t\t\t' (reverse same 3-byte length)
        vim.api.nvim_buf_set_text(inp_buf, 0, 120, 0, 123, {"\t\t\t"})
        record("inplace_after_tabs")

        -- 10) Same-length in-place :substitute (exercises reovim_ml_replace_same_len_in_place)
        local sub_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, sub_buf)
        vim.api.nvim_buf_set_lines(sub_buf, 0, -1, false, {
            string.rep("a", 120) .. "\t\t\t" .. string.rep("b", 400),
        })
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("sub_inplace_before")
        vim.cmd("1s/\\t\\t\\t/xxx/")
        vim.api.nvim_win_set_cursor(0, {1, 400})
        record("sub_inplace_after")

        -- 11) every column of a line with ASCII runs of 0 to 17 bytes between the characters that end a run
        local run_buf = vim.api.nvim_create_buf(false, true)
        vim.api.nvim_win_set_buf(0, run_buf)
        local ends = {"한", "e\u{0301}", "\t", "\001", "\127", "\255", "\234\176", "한글", "\u{1100}\u{1161}", "\u{1f1f0}\u{1f1f7}"}
        local parts = {}
        for len = 0, 17 do
            for _, stop in ipairs(ends) do parts[#parts + 1] = ("run of ascii text"):sub(1, len) .. stop end
        end
        local runs = table.concat(parts)
        vim.api.nvim_buf_set_lines(run_buf, 0, -1, false, {runs, runs:sub(1, 200)})
        for _, set in ipairs({"list", "nolist", "nowrap", "wrap vartabstop=4,12", "vartabstop="}) do
            vim.cmd("setlocal " .. set)
            for lnum = 1, 2 do
                local size = lnum == 1 and #runs or 200
                local up, down = {}, {}
                for col = 1, size + 1 do up[col] = vim.fn.virtcol({lnum, col}, 1) end
                for col = size + 1, 1, -1 do down[col] = vim.fn.virtcol({lnum, col}) end
                results[#results + 1] = {"runs " .. set, lnum, size, up, down}
            end
        end

        io.write("JSON:" .. vim.json.encode(results) .. "\n")
    """
    out = run_lua(bin_path, lua)
    for line in out.splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"Missing JSON output from {bin_path}: {out!r}")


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

    rvi_res = run_probe(rvi_bin)
    nvim_res = run_probe(nvim_bin)
    assert len(rvi_res) == len(nvim_res), f"len mismatch: {len(rvi_res)} vs {len(nvim_res)}"
    for a, b in zip(rvi_res, nvim_res):
        assert a == b, f"RS-141 virtcol mismatch: rvi={a} vs nvim={b}"
    print(f"  PASS getvcol_parity ({len(rvi_res)} probes matched official nvim)")
    print("ALL GETVCOL PARITY TESTS PASSED")


if __name__ == "__main__":
    main()

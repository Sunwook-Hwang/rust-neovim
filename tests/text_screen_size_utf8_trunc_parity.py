#!/usr/bin/env python3
"""Parity test for P0 #21: truncated/invalid UTF-8 lead bytes at limit in
reovim_text_screen_size (vim_strnsize) and reovim_path_shorten_dir (pathshorten)."""
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env

RVI = sys.argv[1] if len(sys.argv) > 1 else "target/release/rvi"
NVIM = os.path.expanduser("~/.local/opt/nvim-0.12.6/bin/nvim")
VIMRUNTIME = os.path.abspath("runtime")

LUA_SCRIPT = r"""
local results = {}
local function add(name, val)
  table.insert(results, name .. "=" .. tostring(val))
end

-- 1. comments alignment invoking reovim_text_screen_size with truncated UTF-8 at limit
local comment_cases = {
  {"comments_s_e_c3_align", "s1:/*,mb:\195,ex:*/", "/* hello"},
  {"comments_sr_c3", "sr:\195,mb:\195,ex:\195", "\195hello"},
  {"comments_s_e_e282_align", "s1:/*,mb:\226\130,ex:*/", "/* hello"},
  {"comments_sr_f09f98", "sr:\240\159\152,mb:\240\159\152,ex:\240\159\152", "\240\159\152hello"},
}
for _, tc in ipairs(comment_cases) do
  vim.cmd("enew!")
  vim.bo.comments = tc[2]
  vim.bo.formatoptions = "o"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {tc[3]})
  vim.api.nvim_win_set_cursor(0, {1, 0})
  vim.cmd("normal! o")
  add(tc[1], vim.json.encode(vim.api.nvim_buf_get_lines(0, 0, -1, false)))
end

-- 2. strdisplaywidth on truncated 2/3/4-byte UTF-8 sequences
local width_cases = {
  {"w_c3", "\195"},
  {"w_e2", "\226"},
  {"w_e282", "\226\130"},
  {"w_f09f98", "\240\159\152"},
  {"w_c3_x", "\195x"},
  {"w_e282_x", "\226\130x"},
  {"w_a_c3", "a\195"},
  {"w_a_e282", "a\226\130"},
}
for _, tc in ipairs(width_cases) do
  add(tc[1], vim.fn.strdisplaywidth(tc[2]))
end

-- 3. pathshorten on paths with truncated UTF-8 lead bytes
local path_cases = {
  {"ps_c3_dir", "/\195/foo"},
  {"ps_e282_dir", "/a/\226\130/bar"},
  {"ps_trailing_c3", "/a/\195"},
}
for _, tc in ipairs(path_cases) do
  add(tc[1], vim.fn.pathshorten(tc[2]))
end

io.stdout:write(table.concat(results, "\n") .. "\n")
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
            timeout=15,
            env=env,
        )
        return r.returncode, r.stdout.decode("latin1"), r.stderr.decode("latin1")
    finally:
        os.unlink(script_path)


def main():
    rc_rvi, out_rvi, err_rvi = run_bin(RVI, True)
    if rc_rvi != 0:
        print(f"FAIL text_screen_size_utf8_trunc_parity: rvi exited rc={rc_rvi}\n{err_rvi}")
        sys.exit(1)

    rvi_lines = [line for line in out_rvi.splitlines() if "=" in line]
    if os.path.exists(NVIM):
        rc_nv, out_nv, err_nv = run_bin(NVIM, False)
        if rc_nv != 0:
            print(f"FAIL text_screen_size_utf8_trunc_parity: nvim exited rc={rc_nv}\n{err_nv}")
            sys.exit(1)
        nv_lines = [line for line in out_nv.splitlines() if "=" in line]
        if rvi_lines != nv_lines:
            print("FAIL text_screen_size_utf8_trunc_parity: mismatch vs nvim 0.12.6")
            for a, b in zip(nv_lines, rvi_lines):
                if a != b:
                    print(f"  nvim: {a!r}\n  rvi : {b!r}")
            sys.exit(1)
        print(f"PASS text_screen_size_utf8_trunc_parity ({len(rvi_lines)}/{len(rvi_lines)} cases match nvim 0.12.6)")
    else:
        expected = {
            "w_c3=4",
            "w_e2=4",
            "w_e282=8",
            "w_f09f98=12",
            "w_c3_x=5",
            "w_e282_x=9",
            "w_a_c3=5",
            "w_a_e282=9",
        }
        got = set(rvi_lines)
        missing = expected - got
        if missing:
            print(f"FAIL text_screen_size_utf8_trunc_parity: missing {sorted(missing)}")
            sys.exit(1)
        print(f"PASS text_screen_size_utf8_trunc_parity ({len(rvi_lines)}/{len(rvi_lines)} cases)")


if __name__ == "__main__":
    main()

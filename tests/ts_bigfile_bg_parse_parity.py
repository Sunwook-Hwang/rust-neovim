#!/usr/bin/env python3
"""Parity and race-safety tests for background Tree-sitter parsing on large files."""

import json, os, subprocess, sys, tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
BIN_ENV: dict[str, dict[str, str]] = {}


def merged_runtime(tmp: str, bin_path: str) -> str:
    """VIMRUNTIME for rvi: repo runtime + the build's parsers."""
    rt = Path(tmp) / "runtime"
    rt.mkdir()
    for c in (ROOT / "runtime").iterdir():
        (rt / c.name).symlink_to(c)
    for pdir in (Path(bin_path).resolve().parent.parent / "lib/nvim/parser", ROOT / "build/reovim/lib/nvim/parser"):
        if pdir.is_dir() and not (rt / "parser").exists():
            (rt / "parser").symlink_to(pdir)
    return str(rt)


def run_lua(bin_path: str, lua_expr: str) -> str:
    cmd = [bin_path, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"lua {lua_expr}", "+qa!"]
    res = subprocess.run(cmd, capture_output=True, text=True, timeout=90, env=BIN_ENV.get(bin_path))
    if res.returncode != 0:
        raise RuntimeError(f"{bin_path} exited {res.returncode}\nstdout: {res.stdout}\nstderr: {res.stderr}")
    return res.stdout + res.stderr


# Both scripts give the parse the time that it needs: past 'redrawtime' it ends without colors in both editors.
def inspect_captures(bin_path: str, path: str) -> dict:
    lua = (
        "vim.o.redrawtime = 60000 "
        f"vim.cmd('edit ' .. {json.dumps(path)}) "
        "local ok = pcall(vim.treesitter.start, 0, 'lua') "
        "if not ok then io.write('SKIP:no-lua-parser\\n') return end "
        "vim.cmd('redraw') "
        "vim.wait(30000, function() return #vim.treesitter.get_captures_at_pos(0, 0, 0) > 0 end, 10) "
        "local c_top = vim.treesitter.get_captures_at_pos(0, 0, 0) "
        "local c_bot = vim.treesitter.get_captures_at_pos(0, 59999, 0) "
        "local function names(cs) local t={} for _,c in ipairs(cs) do t[#t+1]=c.capture end table.sort(t) return t end "
        "io.write('JSON:' .. vim.json.encode({ top = names(c_top), bot = names(c_bot) }) .. '\\n')"
    )
    out = run_lua(bin_path, lua)
    if "SKIP:no-lua-parser" in out:
        return {"skip": True}
    for line in out.splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"No JSON output from {bin_path}: {out!r}")


def main():
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <rvi-binary> [nvim-binary]", file=sys.stderr)
        sys.exit(2)
    rvi_bin = sys.argv[1]
    nvim_bin = sys.argv[2] if len(sys.argv) >= 3 else oracle_path()
    with tempfile.TemporaryDirectory(prefix="rvi-ts-bg-") as tmp:
        if not os.environ.get("VIMRUNTIME"):
            BIN_ENV[rvi_bin] = editor_env(rvi_bin, VIMRUNTIME=merged_runtime(tmp, rvi_bin))
        big = os.path.join(tmp, "big60k.lua")
        with open(big, "wb") as f:
            for i in range(60000):
                f.write(f"local function fn_{i}(a, b) return a + b + {i} end\n".encode())

        # 1. Immediate quit while bg parse may be in flight must exit 0 cleanly.
        run_lua(rvi_bin, f"vim.cmd('edit ' .. {json.dumps(big)}) pcall(vim.treesitter.start, 0, 'lua')")
        print("  PASS immediate_quit_no_abort")

        # 2. Edit immediately after opening (invalidates in-flight bg parse tick) then verify captures.
        lua_edit = (
            "vim.o.redrawtime = 60000 "
            f"vim.cmd('edit ' .. {json.dumps(big)}) "
            "if not pcall(vim.treesitter.start, 0, 'lua') then io.write('SKIP\\n') return end "
            "vim.cmd('redraw') "
            "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'-- comment line 1'}) "
            "vim.cmd('redraw') "
            "vim.wait(30000, function() "
            "  for _, c in ipairs(vim.treesitter.get_captures_at_pos(0, 0, 0)) do "
            "    if c.capture == 'comment' then return true end "
            "  end return false end, 10) "
            "local found = false "
            "for _, c in ipairs(vim.treesitter.get_captures_at_pos(0, 0, 0)) do "
            "  if c.capture == 'comment' then found = true end "
            "end "
            "assert(found, 'expected @comment capture on edited line 1') "
            "io.write('EDIT_OK\\n')"
        )
        out = run_lua(rvi_bin, lua_edit)
        if "SKIP" not in out:
            assert "EDIT_OK" in out, f"Edit race test failed: {out!r}"
            print("  PASS edit_during_bg_parse")

        # 3. Capture parity vs official nvim on row 0 and row 59999.
        got = inspect_captures(rvi_bin, big)
        if not got.get("skip"):
            assert "keyword" in got["top"] or any("keyword" in x for x in got["top"]), f"bad top captures: {got}"
            assert "keyword" in got["bot"] or any("keyword" in x for x in got["bot"]), f"bad bot captures: {got}"
            if nvim_bin:
                exp = inspect_captures(nvim_bin, big)
                if not exp.get("skip"):
                    assert got == exp, f"Capture mismatch:\n  rvi:  {got}\n  nvim: {exp}"
            print(f"  PASS big60k_captures_parity (top={got['top']}, bot={got['bot']})")
        else:
            print("  SKIP big60k_captures_parity (no lua parser in runtime)")
    print("ALL TS BG PARSE PARITY TESTS PASSED")


if __name__ == "__main__":
    main()

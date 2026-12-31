#!/usr/bin/env python3
"""RS-254: edits typed while the first background Tree-sitter parse runs must not start a
new whole-buffer parse per edit.

Opens a 60k-line Lua file, starts Tree-sitter, then makes 30 edits with a redraw after each
while the first parse is still in flight. The process CPU time (user+sys, all threads) for
that run must stay close to the same run with no edits, and the captures after the edits
must match official nvim.
"""

import json, os, subprocess, sys, tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
EDITS = 30
BIN_ENV: dict[str, dict[str, str]] = {}


def merged_runtime(tmp: str, bin_path: str) -> str:
    rt = Path(tmp) / "runtime"
    rt.mkdir()
    for c in (ROOT / "runtime").iterdir():
        (rt / c.name).symlink_to(c)
    for pdir in (Path(bin_path).resolve().parent.parent / "lib/nvim/parser", ROOT / "build/reovim/lib/nvim/parser"):
        if pdir.is_dir() and not (rt / "parser").exists():
            (rt / "parser").symlink_to(pdir)
    return str(rt)


def run(bin_path: str, path: str, edits: int) -> dict:
    lua = (
        f"vim.cmd('edit ' .. {json.dumps(path)}) "
        "if not pcall(vim.treesitter.start, 0, 'lua') then io.write('SKIP\\n') return end "
        "local function cpu() local r = vim.uv.getrusage() "
        "  return r.utime.sec + r.utime.usec / 1e6 + r.stime.sec + r.stime.usec / 1e6 end "
        "local t0 = cpu() "
        "vim.cmd('redraw') "
        f"for i = 1, {edits} do "
        "  vim.api.nvim_buf_set_text(0, (i - 1) * 1000, 0, (i - 1) * 1000, 0, {'-- c' .. i .. ' '}) "
        "  vim.cmd('redraw') "
        "end "
        "local function has(row, want) "
        "  for _, c in ipairs(vim.treesitter.get_captures_at_pos(0, row, 0)) do "
        "    if c.capture == want then return true end end return false end "
        f"local last = math.max({edits} - 1, 0) * 1000 "
        f"local want = {edits} > 0 and 'comment' or 'keyword' "
        "vim.wait(20000, function() vim.cmd('redraw') return has(last, want) and has(59999, 'keyword') end, 20) "
        "local function names(row) local t = {} "
        "  for _, c in ipairs(vim.treesitter.get_captures_at_pos(0, row, 0)) do t[#t + 1] = c.capture end "
        "  table.sort(t) return t end "
        "io.write('JSON:' .. vim.json.encode({ cpu = cpu() - t0, "
        "  rows = { names(0), names(last), names(last + 1), names(59999) } }) .. '\\n')"
    )
    cmd = [bin_path, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"lua {lua}", "+qa!"]
    res = subprocess.run(cmd, capture_output=True, text=True, timeout=120, env=BIN_ENV.get(bin_path))
    out = res.stdout + res.stderr
    if "SKIP" in out:
        return {"skip": True}
    for line in out.splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"{bin_path} exited {res.returncode}, no JSON: {out!r}")


def main():
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <rvi-binary> [nvim-binary]", file=sys.stderr)
        sys.exit(2)
    rvi_bin = sys.argv[1]
    nvim_bin = sys.argv[2] if len(sys.argv) >= 3 else oracle_path()
    with tempfile.TemporaryDirectory(prefix="rvi-ts-coalesce-") as tmp:
        if not os.environ.get("VIMRUNTIME"):
            BIN_ENV[rvi_bin] = editor_env(rvi_bin, VIMRUNTIME=merged_runtime(tmp, rvi_bin))
        big = os.path.join(tmp, "big60k.lua")
        with open(big, "wb") as f:
            for i in range(60000):
                f.write(f"local function fn_{i}(a, b) return a + b + {i} end\n".encode())

        base = run(rvi_bin, big, 0)
        if base.get("skip"):
            print("  SKIP ts_bg_parse_coalesce (no lua parser in runtime)")
            return
        edited = run(rvi_bin, big, EDITS)
        # One extra incremental reparse is allowed; a full parse per edit is not.
        limit = base["cpu"] * 2 + 0.3
        print(f"  cpu: 0 edits {base['cpu']:.2f}s, {EDITS} edits {edited['cpu']:.2f}s (limit {limit:.2f}s)")
        assert edited["cpu"] <= limit, (
            f"{EDITS} edits during the first background parse cost {edited['cpu']:.2f}s CPU "
            f"vs {base['cpu']:.2f}s with none: each edit restarts a full parse"
        )
        print("  PASS no_full_parse_per_edit")
        if nvim_bin:
            exp = run(nvim_bin, big, EDITS)
            if not exp.get("skip"):
                assert edited["rows"] == exp["rows"], f"captures differ:\n  rvi:  {edited['rows']}\n  nvim: {exp['rows']}"
                print("  PASS captures_match_nvim_after_edits")
    print("ALL TS BG PARSE COALESCE TESTS PASSED")


if __name__ == "__main__":
    main()

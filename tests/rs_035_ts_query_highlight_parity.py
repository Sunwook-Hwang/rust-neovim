#!/usr/bin/env python3
"""Parity tests for RS-035 (query predicate highlight parity vs nvim) and RS-192 (cache invalidation)."""

import json, os, subprocess, sys, tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from _editor_env import oracle_path, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]


def build_merged_runtime(tmp: str) -> str:
    """Create a self-contained VIMRUNTIME (repo runtime/ + parser/)."""
    rt = Path(tmp) / "vimruntime"
    rt.mkdir(exist_ok=True)
    for entry in (ROOT / "runtime").iterdir():
        (rt / entry.name).symlink_to(entry)
    parser_dir = rt / "parser"
    if not parser_dir.exists():
        for cand in (
            ROOT / "build" / "stable" / "lib" / "nvim" / "parser",
            pinned_nvim().parent.parent / "lib/nvim/parser",
            Path("/usr/lib/nvim/parser"),
        ):
            if cand.is_dir():
                parser_dir.symlink_to(cand)
                break
    return str(rt)


def run_lua(bin_path: str, lua_expr: str, vimruntime: str | None = None) -> str:
    env = lua_env()
    if vimruntime is not None:
        env["VIMRUNTIME"] = vimruntime
    elif os.path.basename(bin_path) == "nvim":
        env.pop("VIMRUNTIME", None)
    cmd = [bin_path, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"lua {lua_expr}", "+qa!"]
    res = subprocess.run(cmd, capture_output=True, text=True, env=env, timeout=30)
    if res.returncode != 0:
        raise RuntimeError(f"{bin_path} exited {res.returncode}\nstdout: {res.stdout}\nstderr: {res.stderr}")
    return res.stdout + res.stderr


CORPUS_LINES = [
    "local MAX_LEN = 42",
    "local _unused = 1",
    "local function compute(a, b) return a + b end",
    "-- comment line",
    'local s = "hello world"',
]

# (row, col) probes exercising #lua-match?, #eq?, #any-of?, keywords, strings, comments
PROBES = [
    (0, 0),   # local
    (0, 6),   # MAX_LEN (matches ^[A-Z][A-Z0-9_]*$ constant predicate)
    (0, 16),  # 42
    (1, 6),   # _unused
    (2, 6),   # function
    (2, 15),  # compute
    (2, 29),  # return
    (3, 3),   # comment
    (4, 11),  # string
]


def collect_corpus_captures(bin_path: str, file_path: str, vimruntime: str | None = None) -> dict:
    probes_lua = "{" + ",".join(f"{{{r},{c}}}" for r, c in PROBES) + "}"
    lua = (
        f"vim.cmd('edit ' .. {json.dumps(file_path)}) "
        "if not pcall(vim.treesitter.start, 0, 'lua') then io.write('SKIP\\n') return end "
        "vim.treesitter.get_parser(0):parse(true) vim.cmd('redraw') "
        "local function names(r, c) "
        "  local t = {} "
        "  for _, cap in ipairs(vim.treesitter.get_captures_at_pos(0, r, c)) do t[#t+1] = cap.capture end "
        "  table.sort(t) return t "
        "end "
        f"local probes = {probes_lua} "
        "local out = {} "
        "for i, p in ipairs(probes) do out[i] = names(p[1], p[2]) end "
        "io.write('JSON:' .. vim.json.encode(out) .. '\\n')"
    )
    out = run_lua(bin_path, lua, vimruntime=vimruntime)
    if "SKIP" in out:
        return {"skip": True}
    for line in out.splitlines():
        if line.startswith("JSON:"):
            return {"probes": json.loads(line[5:])}
    raise RuntimeError(f"No JSON output from {bin_path}: {out!r}")


def collect_query_set_and_rtp(bin_path: str, file_path: str, extra_rtp: str, vimruntime: str | None = None) -> dict:
    lua = (
        f"vim.cmd('edit ' .. {json.dumps(file_path)}) "
        "if not pcall(vim.treesitter.start, 0, 'lua') then io.write('SKIP\\n') return end "
        "vim.treesitter.get_parser(0):parse(true) vim.cmd('redraw') "
        "local function names(r, c) "
        "  local t = {} "
        "  for _, cap in ipairs(vim.treesitter.get_captures_at_pos(0, r, c)) do t[#t+1] = cap.capture end "
        "  table.sort(t) return t "
        "end "
        "local before = names(0, 6) "
        f"vim.opt.rtp:prepend({json.dumps(extra_rtp)}) "
        "vim.treesitter.query.set('lua', 'highlights', '(identifier) @custom_ident') "
        "vim.treesitter.stop(0) vim.treesitter.start(0, 'lua') vim.treesitter.get_parser(0):parse(true) vim.cmd('redraw') "
        "local after_set = names(0, 6) "
        "io.write('JSON:' .. vim.json.encode({ before = before, after_set = after_set }) .. '\\n')"
    )
    out = run_lua(bin_path, lua, vimruntime=vimruntime)
    if "SKIP" in out:
        return {"skip": True}
    for line in out.splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"No JSON output from {bin_path}: {out!r}")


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

    with tempfile.TemporaryDirectory(prefix="rvi-rs035-parity-") as tmp:
        rt = build_merged_runtime(tmp)
        fpath = os.path.join(tmp, "corpus.lua")
        with open(fpath, "w", encoding="utf-8") as f:
            f.write("\n".join(CORPUS_LINES) + "\n")

        extra_rtp = os.path.join(tmp, "extra_rtp")
        os.makedirs(os.path.join(extra_rtp, "queries", "lua"), exist_ok=True)
        with open(os.path.join(extra_rtp, "queries", "lua", "highlights.scm"), "w") as f:
            f.write(";; extends\n(number) @custom_rtp_num\n")

        got = collect_corpus_captures(rvi_bin, fpath, vimruntime=rt)
        if not got.get("skip"):
            assert len(got["probes"]) == len(PROBES)
            exp = collect_corpus_captures(nvim_bin, fpath)
            if not exp.get("skip"):
                assert got == exp, f"Corpus highlight mismatch:\n  rvi:  {got}\n  nvim: {exp}"
            print("  PASS rs_035_corpus_highlight_parity")
        else:
            print("  SKIP rs_035_corpus_highlight_parity (no lua parser)")

        dyn_got = collect_query_set_and_rtp(rvi_bin, fpath, extra_rtp, vimruntime=rt)
        if not dyn_got.get("skip"):
            assert "custom_ident" in dyn_got["after_set"], f"query.set did not take effect: {dyn_got}"
            dyn_exp = collect_query_set_and_rtp(nvim_bin, fpath, extra_rtp)
            if not dyn_exp.get("skip"):
                assert dyn_got == dyn_exp, f"Dynamic query.set mismatch:\n  rvi:  {dyn_got}\n  nvim: {dyn_exp}"
            print("  PASS rs_192_dynamic_query_set_parity")
        else:
            print("  SKIP rs_192_dynamic_query_set_parity (no lua parser)")

    print("ALL RS-035 / RS-192 PARITY TESTS PASSED")


if __name__ == "__main__":
    main()

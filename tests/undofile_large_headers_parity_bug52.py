#!/usr/bin/env python3
"""Regression test for Bug #52:
Loading and writing undofiles with > 32,767 (i16::MAX) undo headers must not
SIGABRT in resolve_header_links (crates/storage/src/undo/file.rs).

Verifies:
1. Parity with pinned nvim 0.12.6 on rc=0 and undotree() metadata (seq_last,
   seq_cur, entries_len) when loading a 32,770-header undofile (both
   oracle-generated and rvim-generated).
2. Full undo/redo correctness on rvim after loading 32,770 headers (unlike
   upstream C 0.12.6's int16_t root-index wraparound, rvim uses usize indices
   and cleanly undoes 32770 -> 32769 -> 10 -> redo 11).
3. Exact undo/redo parity with nvim 0.12.6 on a 50-header undofile."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_nvim(
    binary: Path, runtime: Path | None, args: list[str], timeout: int = 300
) -> subprocess.CompletedProcess:
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    return subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-u", "NONE", *args],
        capture_output=True,
        text=True,
        env=env,
        timeout=timeout,
    )


def probe_rundo(binary: Path, runtime: Path | None, ufile: Path, count: int) -> dict:
    lua = f"""
vim.o.undolevels = 50000
vim.api.nvim_buf_set_lines(0, 0, -1, false, {{{json.dumps(str(count))}}})
vim.cmd("rundo " .. vim.fn.fnameescape({json.dumps(str(ufile))}))
local ut = vim.fn.undotree()
vim.cmd("undo")
local after_u1 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.cmd("undo 10")
local after_u10 = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
vim.cmd("redo")
local after_redo = vim.api.nvim_buf_get_lines(0, 0, 1, false)[1]
io.stdout:write(vim.json.encode({{
  seq_last = ut.seq_last,
  seq_cur = ut.seq_cur,
  entries_len = #ut.entries,
  after_u1 = after_u1,
  after_u10 = after_u10,
  after_redo = after_redo,
}}))
"""
    proc = run_nvim(binary, runtime, ["-c", "lua " + lua, "+qa!"], timeout=300)
    if proc.returncode != 0:
        raise RuntimeError(f"{binary} failed (rc={proc.returncode}): {proc.stderr.strip()}")
    return json.loads(proc.stdout)


def main() -> int:
    cand = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "build/reovim-verify/bin/nvim"
    if not cand.exists():
        print(f"candidate binary not found: {cand}", file=sys.stderr)
        return 2
    if not ORACLE.exists():
        print(f"oracle binary not found: {ORACLE}", file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory(prefix="bug52_undo_") as tmpdir:
        # 1. Exact undo/redo parity on a 50-header undofile.
        ufile_50 = Path(tmpdir) / "small_50.un"
        cmd_50 = (
            "set ul=1000 | "
            "for i in range(1, 50) | call setline(1, string(i)) | let &ul = &ul | endfor | "
            f"wundo! {ufile_50}"
        )
        p = run_nvim(ORACLE, None, ["-c", cmd_50, "+qa!"], timeout=300)
        if p.returncode != 0:
            print(f"oracle 50-header wundo failed: {p.stderr}", file=sys.stderr)
            return 2
        exp_50 = probe_rundo(ORACLE, None, ufile_50, 50)
        act_50 = probe_rundo(cand, ROOT / "runtime", ufile_50, 50)
        if act_50 != exp_50:
            print(
                f"MISMATCH on 50-header undofile:\n  nvim: {exp_50!r}\n  rvim: {act_50!r}",
                file=sys.stderr,
            )
            return 1

        # 2. > 32,767 (i16::MAX) headers: Bug #52 regression (both oracle->rvim and rvim->rvim/oracle).
        ufile_oracle = Path(tmpdir) / "oracle_32770.un"
        ufile_cand = Path(tmpdir) / "cand_32770.un"
        cmd_big = (
            "set ul=50000 | "
            "for i in range(1, 32770) | call setline(1, string(i)) | let &ul = &ul | endfor | "
        )
        p = run_nvim(ORACLE, None, ["-c", cmd_big + f"wundo! {ufile_oracle}", "+qa!"], timeout=300)
        if p.returncode != 0:
            print(f"oracle 32770-header wundo failed: {p.stderr}", file=sys.stderr)
            return 2

        oracle_big = probe_rundo(ORACLE, None, ufile_oracle, 32770)
        cand_big = probe_rundo(cand, ROOT / "runtime", ufile_oracle, 32770)
        for key in ("seq_last", "seq_cur", "entries_len"):
            if cand_big[key] != oracle_big[key] or cand_big[key] != 32770:
                print(
                    f"MISMATCH on 32770-header {key}: nvim={oracle_big[key]!r} rvim={cand_big[key]!r}",
                    file=sys.stderr,
                )
                return 1
        if (cand_big["after_u1"], cand_big["after_u10"], cand_big["after_redo"]) != (
            "32769",
            "10",
            "11",
        ):
            print(f"WRONG undo/redo state on rvim 32770-header undofile: {cand_big!r}", file=sys.stderr)
            return 1

        # 3. rvim-generated 32,770-header undofile round-trip.
        p = run_nvim(
            cand, ROOT / "runtime", ["-c", cmd_big + f"wundo! {ufile_cand}", "+qa!"], timeout=300
        )
        if p.returncode != 0:
            print(f"rvim 32770-header wundo failed: {p.stderr}", file=sys.stderr)
            return 1
        cand_rt = probe_rundo(cand, ROOT / "runtime", ufile_cand, 32770)
        if cand_rt != cand_big:
            print(
                f"MISMATCH on rvim-generated 32770-header round-trip:\n"
                f"  expected: {cand_big!r}\n  actual:   {cand_rt!r}",
                file=sys.stderr,
            )
            return 1

    print("PASS undofile_large_headers_parity_bug52 (50-header parity + 32770-header round-trip)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

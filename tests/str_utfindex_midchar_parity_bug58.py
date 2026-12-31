#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for Bug #58:
`vim.str_utfindex` (and sibling `str_byteindex`, `str_utf_pos`, `str_utf_start`,
`str_utf_end`) must match upstream Neovim 0.12.6 across mid-character byte offsets
for 2/3/4-byte UTF-8 (including Hangul and supplementary-plane emoji), embedded
NULs, OOB indices, and invalid/truncated UTF-8 sequences.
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

PROBE = r"""
local out = {}
local cases = {
  empty = "",
  ascii = "abc",
  latin = "éa",
  hangul = "한a",
  emoji = "🚀a",
  mixed = "aé한🚀z",
  nul = "a\0한🚀b",
  invalid_lead = "\240\159",
  invalid_cont = "\128\129a",
  two_emoji = "🚀🚀",
}
for name, s in pairs(cases) do
  local ui = {}
  for idx = -1, #s + 1 do
    local ok16, v16 = pcall(vim.str_utfindex, s, "utf-16", idx)
    local ok32, v32 = pcall(vim.str_utfindex, s, "utf-32", idx)
    local ok8, v8 = pcall(vim.str_utfindex, s, "utf-8", idx)
    ui[tostring(idx)] = { ok16, v16, ok32, v32, ok8, v8 }
  end
  local ok_def, v_def = pcall(vim.str_utfindex, s, "utf-16")
  ui["default"] = { ok_def, v_def }

  local bi = {}
  for idx = -1, #s + 2 do
    local ok16, v16 = pcall(vim.str_byteindex, s, "utf-16", idx)
    local ok32, v32 = pcall(vim.str_byteindex, s, "utf-32", idx)
    bi[tostring(idx)] = { ok16, v16, ok32, v32 }
  end

  local pos = vim.str_utf_pos(s)

  local bounds = {}
  for idx = 0, #s + 1 do
    local oks, vs = pcall(vim.str_utf_start, s, idx)
    local oke, ve = pcall(vim.str_utf_end, s, idx)
    bounds[tostring(idx)] = { oks, vs, oke, ve }
  end

  out[name] = { ui = ui, bi = bi, pos = pos, bounds = bounds }
end

local f = assert(io.open(vim.env.OUT_JSON, "w"))
f:write(vim.json.encode(out))
f:close()
"""


def run_probe(binary: Path, is_rvim: bool) -> dict:
    with tempfile.TemporaryDirectory() as td:
        out_json = Path(td) / "out.json"
        script = Path(td) / "probe.lua"
        script.write_text(PROBE)
        env = editor_env(binary)
        env["OUT_JSON"] = str(out_json)
        if is_rvim:
            env["VIMRUNTIME"] = str(ROOT / "runtime")
        cmd = [str(binary), "--headless", "--clean", "-l", str(script)]
        res = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=15)
        if res.returncode != 0:
            raise RuntimeError(
                f"{binary} failed rc={res.returncode}\nstdout:\n{res.stdout}\nstderr:\n{res.stderr}"
            )
        return json.loads(out_json.read_text())


def main() -> int:
    cand = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "build/reovim-verify/bin/nvim"
    if not cand.is_absolute():
        cand = ROOT / cand
    if not cand.exists():
        print(f"ERROR: candidate binary not found: {cand}", file=sys.stderr)
        return 2
    rvim_out = run_probe(cand, is_rvim=True)

    # Always assert core Bug #58 mid-character expectations even if oracle is absent.
    for idx in ("1", "2", "3"):
        got = rvim_out["emoji"]["ui"][idx]
        if got[:4] != [True, 2, True, 1]:
            print(
                f"FAIL: Bug #58 reproduced on emoji idx={idx}: expected [True, 2, True, 1], got {got[:4]}",
                file=sys.stderr,
            )
            return 1
    for idx in ("1", "2"):
        got = rvim_out["hangul"]["ui"][idx]
        if got[:4] != [True, 1, True, 1]:
            print(
                f"FAIL: Bug #58 reproduced on hangul idx={idx}: expected [True, 1, True, 1], got {got[:4]}",
                file=sys.stderr,
            )
            return 1

    if ORACLE.exists():
        oracle_out = run_probe(ORACLE, is_rvim=False)
        mismatches = []
        for case in sorted(oracle_out.keys()):
            for fn in ("ui", "bi", "pos", "bounds"):
                a = oracle_out[case][fn]
                b = rvim_out[case][fn]
                if a != b:
                    mismatches.append((f"{case}.{fn}", a, b))
        if mismatches:
            for key, exp, got in mismatches:
                print(f"MISMATCH {key}:\n  oracle: {exp}\n  rvim:   {got}", file=sys.stderr)
            return 1
        print(
            f"PASS str_utfindex_midchar_parity_bug58 ({len(oracle_out)} cases x 4 UTF fns exact parity vs nvim 0.12.6)"
        )
    else:
        print("PASS str_utfindex_midchar_parity_bug58 (standalone; oracle not present)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for full-namespace plain extmark_clear fast path."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn

local buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(buf)
local lines = {{}}
for i = 1, 20 do lines[i] = 'line_' .. i .. ' alpha beta gamma' end
api.nvim_buf_set_lines(buf, 0, -1, false, lines)

local ns1 = api.nvim_create_namespace('clear_fast_ns1')
local ns2 = api.nvim_create_namespace('clear_fast_ns2')

-- 1. Single plain paired-extmark namespace: full clear (0, -1) + ID reset parity
for i = 0, 19 do
  api.nvim_buf_set_extmark(buf, ns1, i, 2, {{ end_row = i, end_col = 8, invalidate = true }})
end
local count_before = #api.nvim_buf_get_extmarks(buf, ns1, 0, -1, {{}})
api.nvim_buf_clear_namespace(buf, ns1, 0, -1)
local count_after = #api.nvim_buf_get_extmarks(buf, ns1, 0, -1, {{}})
local id_after_full = api.nvim_buf_set_extmark(buf, ns1, 0, 0, {{ end_col = 4 }})

-- 2. Partial-range clear (0, 5) must NOT clear marks on lines >= 5
for i = 1, 10 do
  api.nvim_buf_set_extmark(buf, ns1, i, 0, {{ end_col = 4 }})
end
api.nvim_buf_clear_namespace(buf, ns1, 0, 5)
local partial_left = #api.nvim_buf_get_extmarks(buf, ns1, 0, -1, {{}})

-- 3. Multi-namespace: clearing ns1 must preserve ns2 completely
api.nvim_buf_set_extmark(buf, ns2, 2, 1, {{ end_col = 5, hl_group = 'Identifier' }})
api.nvim_buf_set_extmark(buf, ns2, 7, 1, {{ virt_text = {{{{ 'vt', 'Comment' }}}} }})
api.nvim_buf_clear_namespace(buf, ns1, 0, -1)
local ns1_after_multi = #api.nvim_buf_get_extmarks(buf, ns1, 0, -1, {{}})
local ns2_after_multi = #api.nvim_buf_get_extmarks(buf, ns2, 0, -1, {{}})

-- 4. Decorated single namespace (hl_group + virt_text + sign_text): full clear must fall back cleanly
api.nvim_buf_set_extmark(buf, ns2, 4, 0, {{ sign_text = 'E', sign_hl_group = 'Error' }})
vim.cmd('redraw!')
api.nvim_buf_clear_namespace(buf, ns2, 0, -1)
vim.cmd('redraw!')
local ns2_after_decor_clear = #api.nvim_buf_get_extmarks(buf, ns2, 0, -1, {{}})

-- 5. ns = -1 (clear all namespaces)
api.nvim_buf_set_extmark(buf, ns1, 1, 0, {{ end_col = 3 }})
api.nvim_buf_set_extmark(buf, ns2, 2, 0, {{ end_col = 3 }})
api.nvim_buf_clear_namespace(buf, -1, 0, -1)
local all_after = #api.nvim_buf_get_extmarks(buf, -1, 0, -1, {{}})

local out = {{
  count_before = count_before,
  count_after = count_after,
  id_after_full = id_after_full,
  partial_left = partial_left,
  ns1_after_multi = ns1_after_multi,
  ns2_after_multi = ns2_after_multi,
  ns2_after_decor_clear = ns2_after_decor_clear,
  all_after = all_after,
}}
fn.writefile({{vim.json.encode(out)}}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = {k: v for k, v in os.environ.items() if k not in ("NVIM", "VIMRUNTIME")}
    env.update({
        "XDG_STATE_HOME": str(tmp / f"{tag}_state"),
        "XDG_DATA_HOME": str(tmp / f"{tag}_data"),
        "XDG_CACHE_HOME": str(tmp / f"{tag}_cache"),
        "TERM": "xterm-256color",
    })
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="extmark-clear-fast-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvim")
        assert got["count_before"] == 20 and got["count_after"] == 0, got
        assert got["partial_left"] == 6 and got["ns1_after_multi"] == 0 and got["ns2_after_multi"] == 2, got
        assert got["ns2_after_decor_clear"] == 0 and got["all_after"] == 0, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"extmark_clear_fast parity mismatch:\ngot={got}\nwant={want}"
            print("PASS extmark_clear_fast_parity (exact match with nvim 0.12.6)")
        else:
            print("PASS extmark_clear_fast_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Parity & regression test for #113: W2#16 autocmd prescan must preserve upstream
apply_autocmds_group side effects when no handler matches (nested FileType did_filetype()
and :setfiletype behavior, empty-group and other-buffer-local prescan paths).
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn

-- Case 1: nested FileType targeting an empty augroup (has_candidate == false)
vim.bo.filetype = 'text'
local other = api.nvim_create_augroup('PrescanFTOther', {{ clear = true }})
local empty = api.nvim_create_augroup('PrescanFTEmpty', {{ clear = true }})
api.nvim_create_autocmd('FileType', {{ group = other, pattern = 'DifferentFT', callback = function() end }})
local case1 = nil
api.nvim_create_autocmd('User', {{
  pattern = 'PrescanCase1',
  once = true,
  nested = true,
  callback = function()
    local before = fn.did_filetype()
    api.nvim_exec_autocmds('FileType', {{ group = empty, pattern = 'NoMatch', modeline = false }})
    local after = fn.did_filetype()
    vim.cmd('setfiletype overridden1')
    case1 = {{ before, after, vim.bo.filetype }}
  end,
}})
api.nvim_exec_autocmds('User', {{ pattern = 'PrescanCase1', modeline = false }})

-- Case 2: nested FileType where group only has a buffer-local handler on another buffer
local b_other = api.nvim_create_buf(false, true)
local buflocal_grp = api.nvim_create_augroup('PrescanFTBufLocal', {{ clear = true }})
api.nvim_create_autocmd('FileType', {{ group = buflocal_grp, buffer = b_other, callback = function() end }})
vim.bo.filetype = 'markdown'
local case2 = nil
api.nvim_create_autocmd('User', {{
  pattern = 'PrescanCase2',
  once = true,
  nested = true,
  callback = function()
    local before = fn.did_filetype()
    api.nvim_exec_autocmds('FileType', {{ group = buflocal_grp, modeline = false }})
    local after = fn.did_filetype()
    vim.cmd('setfiletype overridden2')
    case2 = {{ before, after, vim.bo.filetype }}
  end,
}})
api.nvim_exec_autocmds('User', {{ pattern = 'PrescanCase2', modeline = false }})
api.nvim_buf_delete(b_other, {{ force = true }})

-- Case 3: nested FileType when current buffer has empty filetype (Neovim #41711 parity)
vim.bo.filetype = ''
local case3 = nil
api.nvim_create_autocmd('User', {{
  pattern = 'PrescanCase3',
  once = true,
  nested = true,
  callback = function()
    local before = fn.did_filetype()
    api.nvim_exec_autocmds('FileType', {{ group = empty, pattern = 'NoMatch', modeline = false }})
    local after = fn.did_filetype()
    vim.cmd('setfiletype applied3')
    case3 = {{ before, after, vim.bo.filetype }}
  end,
}})
api.nvim_exec_autocmds('User', {{ pattern = 'PrescanCase3', modeline = false }})

-- Case 4: top-level FileType with no candidate leaves did_filetype() == 0
vim.bo.filetype = 'lua'
api.nvim_exec_autocmds('FileType', {{ group = empty, pattern = 'NoMatch', modeline = false }})
local case4_did_ft = fn.did_filetype()

local out = {{
  case1 = case1,
  case2 = case2,
  case3 = case3,
  case4_did_ft = case4_did_ft,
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
        timeout=60,
    )
    assert proc.returncode == 0 and out_json.is_file(), (
        f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    )
    return json.loads(out_json.read_text(encoding="utf-8"))


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="au-prescan-113-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["case1"] == [0, 1, "text"], got
        assert got["case2"] == [0, 1, "markdown"], got
        assert got["case4_did_ft"] == 0, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"autocmd_prescan_filetype_parity mismatch:\ngot={got}\nwant={want}"
    print("PASS autocmd_prescan_filetype_parity (nested empty-group + buflocal + empty-ft + top-level == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

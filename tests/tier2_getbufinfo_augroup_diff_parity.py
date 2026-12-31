#!/usr/bin/env python3
"""Parity & error-case test for Tier-2 fast paths vs nvim 0.12.6:
- vim.fn.getbufinfo / sign_getplaced (O(log N) marktree sign filter)
- nvim_create_augroup (single-pass augroup clear + direct-to-Lua wrapper)
- vim.text.diff (pre-sized indices table + fast opts + NULL guard + #93 negative ctxlen)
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

local function err_msg(f)
  local ok, err = pcall(f)
  if ok then return 'OK' end
  return tostring(err):gsub('^.-:%d+: ', '')
end

-- 1. vim.fn.getbufinfo / sign_getplaced with 200 extmarks + 1 sign
local sign_buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(sign_buf, 0, -1, false, {{'s1', 's2', 's3', 's4'}})
local ext_ns = api.nvim_create_namespace('tier2_extmarks')
for i = 0, 199 do
  api.nvim_buf_set_extmark(sign_buf, ext_ns, i % 4, 0, {{ hl_group = 'Comment' }})
end
fn.sign_define('Tier2Sign', {{ text = '>>' }})
fn.sign_place(7, 'Tier2SignGrp', 'Tier2Sign', sign_buf, {{ lnum = 2 }})
local bi = fn.getbufinfo(sign_buf)
local bi_missing = fn.getbufinfo(999999)
local placed_all = fn.sign_getplaced(sign_buf, {{ group = '*' }})
local placed_l2 = fn.sign_getplaced(sign_buf, {{ group = '*', lnum = 2 }})
local placed_l3 = fn.sign_getplaced(sign_buf, {{ group = '*', lnum = 3 }})
local bi_errs = {{
  too_many = err_msg(function() fn.getbufinfo(sign_buf, 1) end),
  bad_sign_arg = err_msg(function() fn.sign_getplaced(sign_buf, 'nope') end),
}}
api.nvim_buf_delete(sign_buf, {{ force = true }})

-- 1b. Invalidated sign in a separate marktree leaf (fixer-cx #1472 repro)
local inv_buf = api.nvim_create_buf(false, true)
local inv_ns = api.nvim_create_namespace('tier2_invalid_sign')
api.nvim_buf_set_lines(inv_buf, 0, -1, false, fn['repeat']({{ 'xxxx' }}, 300))
local inv_live = api.nvim_buf_set_extmark(inv_buf, inv_ns, 0, 0, {{ sign_text = 'Y' }})
for row = 1, 299 do
  api.nvim_buf_set_extmark(inv_buf, inv_ns, row, 1, {{}})
end
local inv_dead = api.nvim_buf_set_extmark(inv_buf, inv_ns, 231, 0, {{ sign_text = 'X', invalidate = true }})
api.nvim_buf_set_lines(inv_buf, 231, 232, false, {{}})
local inv_is_invalid = api.nvim_buf_get_extmark_by_id(inv_buf, inv_ns, inv_dead, {{ details = true }})[3].invalid
local function sign_ids(signs)
  return vim.tbl_map(function(s) return s.id end, signs or {{}})
end
local inv_getbufinfo = sign_ids(fn.getbufinfo(inv_buf)[1].signs)
local inv_sign_getplaced = sign_ids(fn.sign_getplaced(inv_buf, {{ group = '*' }})[1].signs)
local inv_row_filter = sign_ids(fn.sign_getplaced(inv_buf, {{ group = '*', lnum = 232 }})[1].signs)
api.nvim_buf_delete(inv_buf, {{ force = true }})

-- 2. nvim_create_augroup (clear=true / clear=false + wrong-type/arity/key errors)
local ag_id1 = api.nvim_create_augroup('Tier2Aug', {{ clear = true }})
api.nvim_create_autocmd('BufEnter', {{ group = ag_id1, pattern = '*.lua', command = 'echo 1' }})
api.nvim_create_autocmd('BufLeave', {{ group = ag_id1, pattern = '*.rs', command = 'echo 2' }})
local ag_before = #api.nvim_get_autocmds({{ group = ag_id1 }})
local ag_id2 = api.nvim_create_augroup('Tier2Aug', {{ clear = false }})
local ag_after_noclear = #api.nvim_get_autocmds({{ group = ag_id1 }})
local ag_id3 = api.nvim_create_augroup('Tier2Aug', {{ clear = true }})
local ag_after_clear = #api.nvim_get_autocmds({{ group = ag_id1 }})
local ag_errs = {{
  bad_name = err_msg(function() api.nvim_create_augroup(123, {{}}) end),
  bad_name_tbl = err_msg(function() api.nvim_create_augroup({{}}, {{}}) end),
  empty_name = err_msg(function() api.nvim_create_augroup('', {{}}) end),
  bad_opts = err_msg(function() api.nvim_create_augroup('Tier2Aug', 'nope') end),
  bad_opts_int = err_msg(function() api.nvim_create_augroup('Tier2Aug', 42) end),
  bad_key = err_msg(function() api.nvim_create_augroup('Tier2Aug', {{ bogus = true }}) end),
  bad_clear = err_msg(function() api.nvim_create_augroup('Tier2Aug', {{ clear = 'yes' }}) end),
  missing_arg = err_msg(function() api.nvim_create_augroup('Tier2Aug') end),
  extra_arg = err_msg(function() api.nvim_create_augroup('Tier2Aug', {{}}, 1) end),
}}

-- 3. vim.text.diff (unified, indices, ctxlen incl. negative #93, + error cases)
local diff_a = 'a\\nb\\nc\\nd\\n'
local diff_b = 'a\\nB\\nc\\nd\\ne\\n'
local diff_unified = vim.text.diff(diff_a, diff_b)
local diff_unified_empty = vim.text.diff(diff_a, diff_b, {{}})
local diff_unified_opt = vim.text.diff(diff_a, diff_b, {{ result_type = 'unified' }})
local diff_indices = vim.text.diff(diff_a, diff_b, {{ result_type = 'indices' }})
local diff_ctx = vim.text.diff(diff_a, diff_b, {{ ctxlen = 1 }})
local diff_ctx_neg = vim.text.diff(
  'same\\nkeep\\nshort line\\nlonger line\\n',
  'same\\nkeep\\nshort longer line\\nshort line\\n',
  {{ ctxlen = -1 }}
)
local diff_same = vim.text.diff(diff_a, diff_a, {{ result_type = 'indices' }})
local diff_errs = {{
  missing_args = err_msg(function() vim.text.diff(diff_a) end),
  bad_a = err_msg(function() vim.text.diff(123, diff_b) end),
  bad_b = err_msg(function() vim.text.diff(diff_a, 123) end),
  bad_opts = err_msg(function() vim.text.diff(diff_a, diff_b, 'nope') end),
  bad_result_type = err_msg(function() vim.text.diff(diff_a, diff_b, {{ result_type = 'bogus' }}) end),
  bad_result_type_int = err_msg(function() vim.text.diff(diff_a, diff_b, {{ result_type = 1 }}) end),
  bad_opt_key = err_msg(function() vim.text.diff(diff_a, diff_b, {{ bogus_key = 1 }}) end),
}}

local out = {{
  bi_signs_n = #(bi[1].signs or {{}}),
  bi_sign_name = bi[1].signs and bi[1].signs[1] and bi[1].signs[1].name or nil,
  bi_sign_lnum = bi[1].signs and bi[1].signs[1] and bi[1].signs[1].lnum or nil,
  bi_missing_n = #bi_missing,
  bi_errs = bi_errs,
  placed_all_n = #(placed_all[1].signs or {{}}),
  placed_l2_n = #(placed_l2[1].signs or {{}}),
  placed_l3_n = #(placed_l3[1].signs or {{}}),
  inv_live = inv_live,
  inv_dead = inv_dead,
  inv_is_invalid = inv_is_invalid,
  inv_getbufinfo = inv_getbufinfo,
  inv_sign_getplaced = inv_sign_getplaced,
  inv_row_filter = inv_row_filter,
  ag_same_id = (ag_id1 == ag_id2) and (ag_id2 == ag_id3),
  ag_before = ag_before,
  ag_after_noclear = ag_after_noclear,
  ag_after_clear = ag_after_clear,
  ag_errs = ag_errs,
  diff_unified = diff_unified,
  diff_unified_eq = (diff_unified == diff_unified_empty) and (diff_unified == diff_unified_opt),
  diff_indices = diff_indices,
  diff_ctx = diff_ctx,
  diff_ctx_neg = diff_ctx_neg,
  diff_same = diff_same,
  diff_errs = diff_errs,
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
    with tempfile.TemporaryDirectory(prefix="tier2-parity-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvi")
        assert got["bi_signs_n"] == 1 and got["bi_sign_name"] == "Tier2Sign", got
        assert got["inv_is_invalid"] is True, got
        assert got["inv_getbufinfo"] == [got["inv_live"], got["inv_dead"]], got
        assert got["inv_sign_getplaced"] == [got["inv_live"], got["inv_dead"]], got
        assert got["inv_row_filter"] == [got["inv_dead"]], got
        assert got["ag_same_id"] and got["ag_before"] == 2 and got["ag_after_clear"] == 0, got
        assert got["diff_unified_eq"] is True, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"tier2 parity mismatch:\ngot={got}\nwant={want}"
    print("PASS tier2_getbufinfo_augroup_diff_parity (getbufinfo + create_augroup + vim.text.diff == nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

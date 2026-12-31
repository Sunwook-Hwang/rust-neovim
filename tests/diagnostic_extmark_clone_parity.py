#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for bulk diagnostic location extmarks, mark movement, and get() clone isolation."""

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
api.nvim_buf_set_lines(buf, 0, -1, false, {{
  'alpha beta gamma',
  'delta epsilon',
  '',
  'zeta eta theta',
  'iota kappa lambda',
}})

local ns = api.nvim_create_namespace('ws2_pr2_diag')
local ud_mt = {{ __index = {{ inherited = 77 }} }}
local ud_with_mt = setmetatable({{ own = 'keep' }}, ud_mt)

local diags = {{
  -- normal single-line
  {{
    lnum = 0, col = 6, end_lnum = 0, end_col = 10,
    severity = vim.diagnostic.severity.ERROR,
    message = 'm1',
    user_data = {{ lsp = {{ code = 42, tags = {{ 'a', 'b' }} }}, nul = vim.NIL, meta = ud_with_mt }},
  }},
  -- zero-width col == end_col (expands end_col by 1)
  {{
    lnum = 1, col = 5, end_lnum = 1, end_col = 5,
    severity = vim.diagnostic.severity.WARN,
    message = 'm2',
  }},
  -- empty line
  {{
    lnum = 2, col = 0, end_lnum = 2, end_col = 0,
    severity = vim.diagnostic.severity.INFO,
    message = 'm3',
  }},
  -- multiline with end_col == 0 (adjusts to end of previous line)
  {{
    lnum = 3, col = 5, end_lnum = 4, end_col = 0,
    severity = vim.diagnostic.severity.HINT,
    message = 'm4',
  }},
  -- out-of-range clamping
  {{
    lnum = 99, col = 999, end_lnum = 99, end_col = 999,
    severity = vim.diagnostic.severity.ERROR,
    message = 'm5',
  }},
}}

vim.diagnostic.set(ns, buf, diags, {{ virtual_text = false, signs = false, underline = false }})

local loc_ns = vim.diagnostic.get_namespace(ns).user_data.location_ns
local function dump_marks()
  local raw = api.nvim_buf_get_extmarks(buf, loc_ns, 0, -1, {{ details = true }})
  local out = {{}}
  for i, m in ipairs(raw) do
    out[i] = {{
      row = m[2],
      col = m[3],
      end_row = m[4].end_row,
      end_col = m[4].end_col,
      invalid = m[4].invalid or false,
    }}
  end
  return out
end

local marks_initial = dump_marks()

-- Verify get() return-value isolation & nested user_data + metatable + vim.NIL
local g1 = vim.diagnostic.get(buf, {{ namespace = ns }})
local mt_before = g1[1].user_data.meta.inherited
local nil_before = g1[1].user_data.nul == vim.NIL
g1[1].message = 'MUTATED_MSG'
g1[1].lnum = 1234
g1[1].user_data.lsp.code = -999
g1[1].user_data.lsp.tags[1] = 'MUTATED_TAG'
g1[1].user_data.meta.own = 'MUTATED_OWN'

local g2 = vim.diagnostic.get(buf, {{ namespace = ns }})
local g2_snap = {{
  message = g2[1].message,
  lnum = g2[1].lnum,
  code = g2[1].user_data.lsp.code,
  tag1 = g2[1].user_data.lsp.tags[1],
  own = g2[1].user_data.meta.own,
  inherited = g2[1].user_data.meta.inherited,
  nul_is_nil = g2[1].user_data.nul == vim.NIL,
  count = #g2,
}}

-- Verify marks movement on buffer edits: insert above, edit inline, delete a diagnostic line
api.nvim_buf_set_lines(buf, 0, 0, false, {{ 'inserted_1', 'inserted_2' }})
api.nvim_buf_set_text(buf, 2, 0, 2, 0, {{ 'PREFIX_' }})
api.nvim_buf_set_lines(buf, 3, 4, false, {{}}) -- deletes original line 1 ('delta epsilon')
local marks_after_edit = dump_marks()

-- Verify vim.diagnostic.get_next_pos uses moved extmarks
api.nvim_win_set_cursor(0, {{ 1, 0 }})
local next_pos_1 = vim.diagnostic.get_next_pos({{ namespace = ns }})
api.nvim_win_set_cursor(0, {{ next_pos_1[1] + 1, next_pos_1[2] }})
local next_pos_2 = vim.diagnostic.get_next_pos({{ namespace = ns }})

-- Verify vim.deepcopy parity (noref=true, noref=false shared & cyclic)
local shared = {{ x = 1 }}
local dc_in = {{ a = shared, b = shared }}
local dc_ref = vim.deepcopy(dc_in, false)
local dc_noref = vim.deepcopy(dc_in, true)
local cyc = {{ v = 10 }}
cyc.self = cyc
local dc_cyc = vim.deepcopy(cyc, false)

-- Verify P1 regressions:
-- (a) multiline end_col == nil with col > row_len uses clamped col (matching upstream Lua)
local buf2 = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buf2, 0, -1, false, {{ '12345', '01234567890123456789' }})
local ns2 = api.nvim_create_namespace('ws2_pr2_clamp')
local ml_diag = {{ lnum = 0, col = 999, end_lnum = 1, end_col = nil }}
if vim.rvim and vim.rvim.set_diag_extmarks then
  assert(vim.rvim.set_diag_extmarks(buf2, ns2, {{ ml_diag }}))
else
  local ls = api.nvim_buf_get_lines(buf2, 0, -1, true)
  local row = 0
  local col = math.max(0, math.min(ml_diag.col, #ls[1] - 1))
  local end_col = math.max(0, math.min(ml_diag.end_col or col, #ls[2]))
  api.nvim_buf_set_extmark(buf2, ns2, row, col, {{ end_row = 1, end_col = end_col, invalidate = true }})
end
local ml_marks = api.nvim_buf_get_extmarks(buf2, ns2, 0, -1, {{ details = true }})
local ml_end_col = ml_marks[1] and ml_marks[1][4].end_col or -1

-- (b) monkey-patching vim.api.nvim_buf_set_extmark falls back so wrapper observes all calls
local wrap_calls = 0
local saved_set_extmark = api.nvim_buf_set_extmark
api.nvim_buf_set_extmark = function(...)
  wrap_calls = wrap_calls + 1
  return saved_set_extmark(...)
end
vim.diagnostic.set(ns2, buf2, {{
  {{ lnum = 0, col = 0, end_lnum = 0, end_col = 2, message = 'w1' }},
  {{ lnum = 1, col = 1, end_lnum = 1, end_col = 3, message = 'w2' }},
}}, {{ virtual_text = false, signs = false, underline = false }})
api.nvim_buf_set_extmark = saved_set_extmark

-- (c) two-pass validation: invalid 2nd diag does not consume extmark IDs before failing
local ns3 = api.nvim_create_namespace('ws2_pr2_atomic')
local id_before = api.nvim_buf_set_extmark(buf2, ns3, 0, 0, {{}})
api.nvim_buf_clear_namespace(buf2, ns3, 0, -1)
local atomic_ok = true
if vim.rvim and vim.rvim.set_diag_extmarks then
  atomic_ok = vim.rvim.set_diag_extmarks(buf2, ns3, {{
    {{ lnum = 0, col = 0, end_lnum = 0, end_col = 2 }},
    {{ lnum = 1, col = 2, end_lnum = 0, end_col = 1 }},
  }})
else
  atomic_ok = false
end
local id_after = api.nvim_buf_set_extmark(buf2, ns3, 0, 0, {{}})
local atomic_id_delta = id_after - id_before
local ok_bad = pcall(vim.diagnostic.set, ns3, buf2, {{
  {{ lnum = 0, col = 0, end_lnum = 0, end_col = 2, message = 'ok1' }},
  {{ lnum = 1, col = 2, end_lnum = 0, end_col = 1, message = 'bad_range' }},
}}, {{ virtual_text = false, signs = false, underline = false }})

local out = {{
  marks_initial = marks_initial,
  mt_before = mt_before,
  nil_before = nil_before,
  g2_snap = g2_snap,
  marks_after_edit = marks_after_edit,
  next_pos_1 = next_pos_1,
  next_pos_2 = next_pos_2,
  dc_ref_same = (dc_ref.a == dc_ref.b) and (dc_ref.a ~= shared),
  dc_noref_diff = (dc_noref.a ~= dc_noref.b) and (dc_noref.a ~= shared),
  dc_cyc_ok = (dc_cyc.self == dc_cyc) and (dc_cyc ~= cyc) and (dc_cyc.v == 10),
  ml_end_col = ml_end_col,
  wrap_calls = wrap_calls,
  atomic_ok = atomic_ok,
  ok_bad = ok_bad,
  atomic_id_delta = atomic_id_delta,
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
    with tempfile.TemporaryDirectory(prefix="diag-extmark-clone-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvim")
        assert got["g2_snap"]["message"] == "m1", got
        assert got["g2_snap"]["code"] == 42, got
        assert got["g2_snap"]["tag1"] == "a", got
        assert got["g2_snap"]["own"] == "keep", got
        assert got["g2_snap"]["inherited"] == 77, got
        assert got["g2_snap"]["nul_is_nil"] is True, got
        assert got["dc_ref_same"] is True and got["dc_noref_diff"] is True and got["dc_cyc_ok"] is True, got
        assert got["ml_end_col"] == 4 and got["wrap_calls"] == 2 and got["atomic_ok"] is False and got["atomic_id_delta"] == 0, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"diagnostic_extmark_clone parity mismatch:\ngot={got}\nwant={want}"
            print("PASS diagnostic_extmark_clone_parity (exact match with nvim 0.12.6)")
        else:
            print("PASS diagnostic_extmark_clone_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

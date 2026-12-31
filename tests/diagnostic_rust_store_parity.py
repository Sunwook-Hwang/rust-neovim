#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for WS2 native Rust diagnostic store."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_probe(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    out_json = tmp / f"{tag}.json"
    script = tmp / f"{tag}.lua"
    script.write_text(
        f"""
local api = vim.api

local buf1 = api.nvim_create_buf(false, true)
local buf2 = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(buf1)
api.nvim_buf_set_lines(buf1, 0, -1, false, {{
  'alpha beta gamma',
  'delta epsilon',
  'zeta eta theta',
  'iota kappa lambda',
  'mu nu xi',
}})
api.nvim_buf_set_lines(buf2, 0, -1, false, {{
  'other buf line 0',
  'other buf line 1',
}})

local ns1 = api.nvim_create_namespace('ws2_store_ns1')
local ns2 = api.nvim_create_namespace('ws2_store_ns2')

local events = {{}}
local aug = api.nvim_create_augroup('ws2_store_events', {{ clear = true }})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug,
  callback = function(ev)
    local ds = ev.data and ev.data.diagnostics or {{}}
    table.insert(events, {{
      buf = ev.buf,
      count = #ds,
      first_msg = ds[1] and ds[1].message or '',
    }})
  end,
}})

-- Custom user handler
local handler_calls = {{}}
vim.diagnostic.handlers.ws2_custom = {{
  show = function(namespace, bufnr, diagnostics, opts)
    local msgs = {{}}
    for i, d in ipairs(diagnostics) do
      msgs[i] = d.message .. '@' .. d.severity
    end
    table.insert(handler_calls, {{ op = 'show', ns = namespace, buf = bufnr, msgs = msgs }})
  end,
  hide = function(namespace, bufnr)
    table.insert(handler_calls, {{ op = 'hide', ns = namespace, buf = bufnr }})
  end,
}}

local ud_mt = {{ __index = {{ inherited = 99 }} }}
local ud_obj = setmetatable({{ own = 'orig' }}, ud_mt)
local fn_marker = function(x) return x + 1 end

local diags_ns1 = {{
  {{
    lnum = 0, col = 6, end_lnum = 0, end_col = 10,
    severity = 'ERROR',
    message = 'e0',
    source = 'srcA',
    code = 101,
    _tags = {{ deprecated = true }},
    user_data = {{ nested = {{ k = 'v', arr = {{ 1, 2 }} }}, meta = ud_obj, nul = vim.NIL, cb = fn_marker }},
  }},
  {{
    lnum = 1, col = 0, end_lnum = 3, end_col = 4,
    severity = 'W',
    message = 'w1_multi',
    source = 'srcB',
    code = 'W002',
    _tags = {{ unnecessary = true }},
    user_data = 42,
  }},
  {{
    lnum = 2, col = 5, end_lnum = 2, end_col = 8,
    severity = vim.diagnostic.severity.INFO,
    message = 'i2',
    source = 'srcA',
    user_data = 'str_ud',
  }},
  {{
    lnum = 4, col = 0, end_lnum = 4, end_col = 2,
    severity = 'N',
    message = 'h4',
    user_data = true,
  }},
}}

local diags_ns2 = {{
  {{ lnum = 2, col = 0, end_lnum = 2, end_col = 4, severity = vim.diagnostic.severity.ERROR, message = 'ns2_e2', source = 'srcC' }},
}}

vim.diagnostic.set(ns1, buf1, diags_ns1, {{ underline = false, signs = false, virtual_text = false, severity_sort = true }})
vim.diagnostic.set(ns2, buf1, diags_ns2, {{ underline = false, signs = false, virtual_text = false }})
vim.diagnostic.set(ns1, buf2, {{
  {{ lnum = 0, col = 0, end_lnum = 0, end_col = 5, severity = vim.diagnostic.severity.WARN, message = 'b2_w0', source = 'srcA' }},
}}, {{ underline = false, signs = false, virtual_text = false }})

-- 1. user_data arbitrary values + copy isolation
local g_ns1 = vim.diagnostic.get(buf1, {{ namespace = ns1 }})
local ud_check = {{
  cb_ok = type(g_ns1[1].user_data.cb) == 'function' and g_ns1[1].user_data.cb(41) == 42,
  meta_inherited = g_ns1[1].user_data.meta.inherited,
  nul_ok = g_ns1[1].user_data.nul == vim.NIL,
  num_ud = g_ns1[2].user_data,
  str_ud = g_ns1[3].user_data,
  bool_ud = g_ns1[4].user_data,
  code_int = g_ns1[1].code,
  code_str = g_ns1[2].code,
  tags1 = g_ns1[1]._tags,
  tags2 = g_ns1[2]._tags,
}}
g_ns1[1].message = 'MUTATED'
g_ns1[1].user_data.nested.k = 'MUTATED'
g_ns1[1].user_data.nested.arr[1] = 999
g_ns1[1].user_data.meta.own = 'MUTATED'
g_ns1[1]._tags.deprecated = false

local g_ns1_again = vim.diagnostic.get(buf1, {{ namespace = ns1 }})
local isolation_check = {{
  msg = g_ns1_again[1].message,
  nested_k = g_ns1_again[1].user_data.nested.k,
  arr1 = g_ns1_again[1].user_data.nested.arr[1],
  own = g_ns1_again[1].user_data.meta.own,
  inherited = g_ns1_again[1].user_data.meta.inherited,
  tag_dep = g_ns1_again[1]._tags.deprecated,
}}

-- 2. Filtering: lnum (including multiline), severity (scalar/string/range/list), namespace, all buffers
local function msgs(list)
  local out = {{}}
  for i, d in ipairs(list) do out[i] = d.message end
  table.sort(out)
  return out
end

local filters = {{
  lnum2 = msgs(vim.diagnostic.get(buf1, {{ lnum = 2 }})),
  lnum2_ns1 = msgs(vim.diagnostic.get(buf1, {{ namespace = ns1, lnum = 2 }})),
  sev_err = msgs(vim.diagnostic.get(buf1, {{ severity = vim.diagnostic.severity.ERROR }})),
  sev_str = msgs(vim.diagnostic.get(buf1, {{ severity = 'WARN' }})),
  sev_range = msgs(vim.diagnostic.get(buf1, {{ severity = {{ min = vim.diagnostic.severity.INFO, max = vim.diagnostic.severity.WARN }} }})),
  sev_list = msgs(vim.diagnostic.get(buf1, {{ severity = {{ 'ERROR', 'HINT' }} }})),
  multi_ns = msgs(vim.diagnostic.get(buf1, {{ namespace = {{ ns1, ns2 }} }})),
  all_bufs = msgs(vim.diagnostic.get(nil)),
  all_bufs_ns1 = msgs(vim.diagnostic.get(nil, {{ namespace = ns1 }})),
  count_buf1 = vim.diagnostic.count(buf1),
  count_buf1_lnum2 = vim.diagnostic.count(buf1, {{ lnum = 2 }}),
  count_all = vim.diagnostic.count(nil),
}}

-- 3. Post-edit extmark position tracking
api.nvim_buf_set_lines(buf1, 0, 0, false, {{ 'inserted_top_1', 'inserted_top_2' }})
api.nvim_buf_set_text(buf1, 2, 0, 2, 0, {{ 'PRE_' }})
api.nvim_win_set_cursor(0, {{ 1, 0 }})
local next_d = vim.diagnostic.get_next({{ namespace = ns1 }})
local loc_ns1 = vim.diagnostic.get_namespace(ns1).user_data.location_ns
local em1 = api.nvim_buf_get_extmark_by_id(buf1, loc_ns1, next_d._extmark_id, {{ details = true }})
local post_edit = {{
  raw_lnum = next_d.lnum,
  raw_col = next_d.col,
  em_row = em1[1],
  em_col = em1[2],
  em_end_row = em1[3].end_row,
  em_end_col = em1[3].end_col,
}}

-- 4. Atomic validation error preserves existing diagnostics
local bad_ok = pcall(vim.diagnostic.set, ns1, buf1, {{
  {{ lnum = 0, col = 0, message = 'good', user_data = {{ a = 1 }} }},
  {{ col = 0, message = 'missing lnum' }},
}}, {{ underline = false, signs = false, virtual_text = false }})
local after_bad_count = #vim.diagnostic.get(buf1, {{ namespace = ns1 }})

-- 5. Monkey-patch fallback for nvim_buf_set_extmark
local orig_set_em = api.nvim_buf_set_extmark
local wrapped_calls = 0
api.nvim_buf_set_extmark = function(...)
  wrapped_calls = wrapped_calls + 1
  return orig_set_em(...)
end
vim.diagnostic.set(ns2, buf1, {{
  {{ lnum = 0, col = 0, end_lnum = 0, end_col = 3, severity = 1, message = 'wrapped_diag' }},
}}, {{ underline = false, signs = false, virtual_text = false }})
api.nvim_buf_set_extmark = orig_set_em
local wrapped_check = {{
  calls = wrapped_calls,
  count = #vim.diagnostic.get(buf1, {{ namespace = ns2 }}),
  has_extmark_id = vim.diagnostic.get(buf1, {{ namespace = ns2 }})[1]._extmark_id ~= nil,
}}

-- 6. Reset + BufWipeout + zero ref leaks
vim.diagnostic.reset(ns1, buf1)
local after_reset_ns1 = {{
  ns1 = #vim.diagnostic.get(buf1, {{ namespace = ns1 }}),
  ns2 = #vim.diagnostic.get(buf1, {{ namespace = ns2 }}),
  buf2 = #vim.diagnostic.get(buf2),
}}
api.nvim_buf_delete(buf1, {{ force = true }})
vim.diagnostic.reset(nil, buf2)
local after_wipe_all = #vim.diagnostic.get(nil)
local ref_count_after = (vim.rvim and vim.rvim.diag_ref_count) and vim.rvim.diag_ref_count() or 0

-- Normalize handler_calls / events bufnr/ns to relative indices for oracle parity
local ns_map = {{ [ns1] = 'ns1', [ns2] = 'ns2' }}
local buf_map = {{ [buf1] = 'buf1', [buf2] = 'buf2' }}
for _, e in ipairs(events) do e.buf = buf_map[e.buf] or tostring(e.buf) end
for _, h in ipairs(handler_calls) do
  h.ns = ns_map[h.ns] or tostring(h.ns)
  h.buf = buf_map[h.buf] or tostring(h.buf)
end

-- Convert integer keys in count tables to string keys for JSON stability
local function stringify_keys(t)
  local out = {{}}
  for k, v in pairs(t) do out[tostring(k)] = v end
  return out
end
filters.count_buf1 = stringify_keys(filters.count_buf1)
filters.count_buf1_lnum2 = stringify_keys(filters.count_buf1_lnum2)
filters.count_all = stringify_keys(filters.count_all)

local result = {{
  ud_check = ud_check,
  isolation_check = isolation_check,
  filters = filters,
  post_edit = post_edit,
  bad_ok = bad_ok,
  after_bad_count = after_bad_count,
  wrapped_check = wrapped_check,
  after_reset_ns1 = after_reset_ns1,
  after_wipe_all = after_wipe_all,
  ref_count_after = ref_count_after,
  events = events,
  handler_calls = handler_calls,
}}

local f = assert(io.open({json.dumps(str(out_json))}, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""
    )
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    res = subprocess.run(
        [str(binary), "--headless", "-u", "NONE", "-i", "NONE", "-S", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if res.returncode != 0 or not out_json.exists():
        raise RuntimeError(
            f"{tag} failed rc={res.returncode}\nstdout:\n{res.stdout}\nstderr:\n{res.stderr}"
        )
    return json.loads(out_json.read_text())


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: diagnostic_rust_store_parity.py <rvi-bin>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="diag-rust-store-") as td:
        tmp = Path(td)
        got = run_probe(rvi, ROOT / "runtime", tmp, "rvim")
        assert got["ref_count_after"] == 0, f"Lua registry ref leak: {got['ref_count_after']}"
        assert got["bad_ok"] is False, "expected validation error on missing lnum"
        assert got["after_bad_count"] == 4, f"store mutated on failed set: {got['after_bad_count']}"
        assert got["wrapped_check"]["calls"] >= 1, "monkey-patched nvim_buf_set_extmark was bypassed"

        if ORACLE.exists():
            exp = run_probe(ORACLE, None, tmp, "oracle")
            if got != exp:
                print("MISMATCH vs nvim 0.12.6!", file=sys.stderr)
                for k in sorted(set(got) | set(exp)):
                    if got.get(k) != exp.get(k):
                        print(f"  key {k}:\n    rvim  : {got.get(k)}\n    oracle: {exp.get(k)}", file=sys.stderr)
                return 1
            print("PASS diagnostic_rust_store_parity (exact match with nvim 0.12.6, 0 ref leaks)")
        else:
            print("PASS diagnostic_rust_store_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

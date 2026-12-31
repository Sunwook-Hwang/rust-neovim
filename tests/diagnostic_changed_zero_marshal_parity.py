#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for zero-C-marshal DiagnosticChanged dispatch."""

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

local buf1 = api.nvim_create_buf(false, true)
local buf2 = api.nvim_create_buf(false, true)
api.nvim_buf_set_name(buf1, 'diag_zm_buf1.lua')
api.nvim_buf_set_name(buf2, 'diag_zm_buf2.lua')
api.nvim_set_current_buf(buf1)
api.nvim_buf_set_lines(buf1, 0, -1, false, {{ 'line one', 'line two', 'line three' }})
api.nvim_buf_set_lines(buf2, 0, -1, false, {{ 'other one', 'other two' }})

local ns = api.nvim_create_namespace('ws2_zm_ns')
local off = {{ underline = false, signs = false, virtual_text = false }}

local function snap_diag(d, buf_map, ns_map)
  return {{
    bufnr = buf_map[d.bufnr] or tostring(d.bufnr),
    namespace = ns_map[d.namespace] or tostring(d.namespace),
    lnum = d.lnum,
    col = d.col,
    end_lnum = d.end_lnum,
    end_col = d.end_col,
    severity = d.severity,
    message = d.message,
    source = d.source,
    code = d.code,
    _tags = d._tags,
    user_data = d.user_data,
    has_extmark_id = type(d._extmark_id) == 'number' and d._extmark_id > 0,
  }}
end

local buf_map = {{ [buf1] = 'buf1', [buf2] = 'buf2' }}
local ns_map = {{ [ns] = 'ns' }}

-- 1. Multiple Lua callbacks (global '*' + buffer-local), full payload, mutation isolation,
--    <abuf>/<afile>/<amatch>, args metadata, once=true, return true, retained-ref isolation.
local aug1 = api.nvim_create_augroup('ws2_zm_aug1', {{ clear = true }})
local log1 = {{}}
local saved_list, saved_first = nil, nil
local cb2_meta = nil

api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug1,
  pattern = '*',
  callback = function(args)
    local ds = args.data.diagnostics
    table.insert(log1, {{ who = 'global1', n = #ds, msg1 = ds[1] and ds[1].message or '' }})
    if not saved_list and ds[1] then
      saved_list = ds
      saved_first = ds[1]
    end
    if ds[1] then
      ds[1].message = 'MUTATED_BY_CB1'
      if ds[1].user_data and ds[1].user_data.nested then
        ds[1].user_data.nested.k = 'MUTATED_NESTED'
      end
    end
  end,
}})

api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug1,
  buffer = buf1,
  callback = function(args)
    local ds = args.data.diagnostics
    local snaps = {{}}
    for i, d in ipairs(ds) do
      snaps[i] = snap_diag(d, buf_map, ns_map)
    end
    table.insert(log1, {{ who = 'buf1_cb2', snaps = snaps }})
    if not cb2_meta then
      cb2_meta = {{
        has_id = type(args.id) == 'number' and args.id > 0,
        group_match = args.group == aug1,
        event = args.event,
        buf = buf_map[args.buf] or tostring(args.buf),
        file_tail = fn.fnamemodify(args.file, ':t'),
        match_tail = fn.fnamemodify(args.match, ':t'),
        abuf_match = tonumber(fn.expand('<abuf>')) == buf1,
        afile_tail = fn.fnamemodify(fn.expand('<afile>'), ':t'),
        amatch_tail = fn.fnamemodify(fn.expand('<amatch>'), ':t'),
      }}
    end
  end,
}})

local once_count = 0
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug1,
  buffer = buf1,
  once = true,
  callback = function()
    once_count = once_count + 1
  end,
}})

local ret_true_count = 0
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug1,
  buffer = buf1,
  callback = function()
    ret_true_count = ret_true_count + 1
    return true
  end,
}})

local diags_v1 = {{
  {{
    lnum = 0, col = 1, end_lnum = 0, end_col = 4,
    severity = vim.diagnostic.severity.ERROR,
    message = 'err_v1',
    source = 'src1',
    code = 'E100',
    _tags = {{ deprecated = true }},
    user_data = {{ nested = {{ k = 'orig_k', nums = {{ 1, 2, 3 }} }}, tag = 'v1' }},
  }},
  {{
    lnum = 1, col = 0, end_lnum = 2, end_col = 3,
    severity = vim.diagnostic.severity.WARN,
    message = 'warn_v1',
    source = 'src2',
    code = 202,
    _tags = {{ unnecessary = true }},
    user_data = {{ flag = true }},
  }},
}}

vim.diagnostic.set(ns, buf1, diags_v1, off)

-- Second update on buf1: verify once/return-true didn't re-run AND saved_list/saved_first
-- (retained references from v1) are NOT mutated by v2!
vim.diagnostic.set(ns, buf1, {{
  {{
    lnum = 2, col = 0, end_lnum = 2, end_col = 5,
    severity = vim.diagnostic.severity.INFO,
    message = 'info_v2',
    source = 'src_v2',
    code = 'I300',
    user_data = {{ nested = {{ k = 'v2_k' }} }},
  }},
}}, off)

local retained_after_v2 = {{
  saved_len = #saved_list,
  saved_first_msg = saved_first.message,
  saved_second_msg = saved_list[2].message,
}}

-- 2. eventignore = 'DiagnosticChanged' and 'all'
local pre_ei = #log1
vim.o.eventignore = 'DiagnosticChanged'
vim.diagnostic.set(ns, buf1, {{ {{ lnum = 0, col = 0, message = 'ignored1' }} }}, off)
vim.o.eventignore = 'all'
vim.diagnostic.set(ns, buf1, {{ {{ lnum = 0, col = 0, message = 'ignored2' }} }}, off)
vim.o.eventignore = ''
local ei_delta = #log1 - pre_ei

api.nvim_del_augroup_by_id(aug1)

-- 3. Mixed Lua #1 -> Vimscript #2 -> Lua #3 exact execution order & payload
local mixed_order = {{}}
_G._ws2_push_vim = function(abuf)
  local ds = vim.diagnostic.get(abuf)
  table.insert(mixed_order, {{ 2, #ds, ds[1] and ds[1].message or '' }})
end
local aug_mix = api.nvim_create_augroup('ws2_zm_mixed', {{ clear = true }})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug_mix,
  buffer = buf1,
  callback = function(args)
    table.insert(mixed_order, {{ 1, #args.data.diagnostics, args.data.diagnostics[1].message }})
  end,
}})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug_mix,
  buffer = buf1,
  command = "let g:vim_diag_seen = str2nr(expand('<abuf>')) | call v:lua._ws2_push_vim(g:vim_diag_seen)",
}})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug_mix,
  buffer = buf1,
  callback = function(args)
    table.insert(mixed_order, {{ 3, #args.data.diagnostics, args.data.diagnostics[1].message }})
  end,
}})
vim.diagnostic.set(ns, buf1, {{
  {{ lnum = 0, col = 0, end_lnum = 0, end_col = 4, severity = 1, message = 'mix_msg', source = 'mix' }},
}}, off)
api.nvim_del_augroup_by_id(aug_mix)

-- 4. Nested re-entrant vim.diagnostic.set inside DiagnosticChanged callback
local nest_log = {{}}
local nested_fired = false
local aug_nest = api.nvim_create_augroup('ws2_zm_nest', {{ clear = true }})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug_nest,
  callback = function(args)
    local bname = buf_map[args.buf] or tostring(args.buf)
    local m = args.data.diagnostics[1] and args.data.diagnostics[1].message or ''
    table.insert(nest_log, {{ 'cb1', bname, m }})
    if args.buf == buf1 and not nested_fired then
      nested_fired = true
      vim.diagnostic.set(ns, buf2, {{
        {{ lnum = 0, col = 0, end_lnum = 0, end_col = 3, severity = 2, message = 'nested_b2' }},
      }}, off)
    end
  end,
}})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug_nest,
  callback = function(args)
    local bname = buf_map[args.buf] or tostring(args.buf)
    local m = args.data.diagnostics[1] and args.data.diagnostics[1].message or ''
    table.insert(nest_log, {{ 'cb2', bname, m }})
  end,
}})
vim.diagnostic.set(ns, buf1, {{
  {{ lnum = 0, col = 0, end_lnum = 0, end_col = 3, severity = 1, message = 'outer_b1' }},
}}, off)
api.nvim_del_augroup_by_id(aug_nest)

-- 5. Monkey-patched nvim_exec_autocmds fallback
local orig_exec = api.nvim_exec_autocmds
local wrapped_seen = nil
api.nvim_exec_autocmds = function(ev, opts)
  if ev == 'DiagnosticChanged' then
    wrapped_seen = {{
      has_data = opts and opts.data ~= nil,
      count = opts and opts.data and opts.data.diagnostics and #opts.data.diagnostics or -1,
      msg1 = opts and opts.data and opts.data.diagnostics and opts.data.diagnostics[1] and opts.data.diagnostics[1].message or '',
    }}
  end
  return orig_exec(ev, opts)
end
vim.diagnostic.set(ns, buf1, {{
  {{ lnum = 0, col = 0, end_lnum = 0, end_col = 2, severity = 1, message = 'wrapped_msg' }},
}}, off)
api.nvim_exec_autocmds = orig_exec

-- 6. LSP publishDiagnostics fast-clone template isolation (nested user_data.lsp.range mutation)
local lsp_cb_log = {{}}
local aug_lsp = api.nvim_create_augroup('ws2_zm_lsp_iso', {{ clear = true }})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug_lsp,
  buffer = buf1,
  callback = function(args)
    local d = args.data.diagnostics[1]
    table.insert(lsp_cb_log, {{ 'cb1', d.message, d.user_data.lsp.range.start.character, d.user_data.lsp.code }})
    d.message = 'MUT_LSP_MSG'
    d.user_data.lsp.range.start.character = 999
    d.user_data.lsp.code = 'MUT_CODE'
  end,
}})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = aug_lsp,
  buffer = buf1,
  callback = function(args)
    local d = args.data.diagnostics[1]
    table.insert(lsp_cb_log, {{ 'cb2', d.message, d.user_data.lsp.range.start.character, d.user_data.lsp.code }})
  end,
}})
local lsp_payload = {{
  {{
    range = {{ start = {{ line = 0, character = 2 }}, ['end'] = {{ line = 0, character = 5 }} }},
    severity = 1,
    code = 'LSP1',
    source = 'lsp_test',
    message = 'lsp_iso_msg',
  }},
}}
vim.lsp.diagnostic.on_publish_diagnostics(nil, {{
  uri = vim.uri_from_bufnr(buf1),
  diagnostics = lsp_payload,
}}, {{ client_id = 777 }})
local lsp_get1 = vim.diagnostic.get(buf1, {{ namespace = vim.lsp.diagnostic.get_namespace(777) }})
lsp_get1[1].user_data.lsp.range.start.character = 888
local lsp_get2 = vim.diagnostic.get(buf1, {{ namespace = vim.lsp.diagnostic.get_namespace(777) }})
local lsp_get_iso = {{
  msg = lsp_get2[1].message,
  start_char = lsp_get2[1].user_data.lsp.range.start.character,
  code = lsp_get2[1].user_data.lsp.code,
}}
api.nvim_del_augroup_by_id(aug_lsp)

local out = {{
  log1 = log1,
  cb2_meta = cb2_meta,
  once_count = once_count,
  ret_true_count = ret_true_count,
  retained_after_v2 = retained_after_v2,
  ei_delta = ei_delta,
  mixed_order = mixed_order,
  nest_log = nest_log,
  wrapped_seen = wrapped_seen,
  lsp_cb_log = lsp_cb_log,
  lsp_get_iso = lsp_get_iso,
}}

local f = assert(io.open({json.dumps(str(out_json))}, 'w'))
f:write(vim.json.encode(out))
f:close()
vim.cmd('qa!')
"""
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
    res = subprocess.run(
        [str(binary), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script)],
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
        print("usage: diagnostic_changed_zero_marshal_parity.py <rvi-bin>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="diag-zm-parity-") as td:
        tmp = Path(td)
        got = run_probe(rvi, ROOT / "runtime", tmp, "rvim")
        assert got["once_count"] == 1, f"once failed: {got['once_count']}"
        assert got["ret_true_count"] == 1, f"return true failed: {got['ret_true_count']}"
        assert got["ei_delta"] == 0, f"eventignore failed: {got['ei_delta']}"
        assert got["mixed_order"] == [[1, 1, "mix_msg"], [2, 1, "mix_msg"], [3, 1, "mix_msg"]], got["mixed_order"]
        assert got["wrapped_seen"] == {"has_data": True, "count": 1, "msg1": "wrapped_msg"}, got["wrapped_seen"]

        if ORACLE.exists():
            exp = run_probe(ORACLE, None, tmp, "oracle")
            if got != exp:
                print("MISMATCH vs nvim 0.12.6!", file=sys.stderr)
                for k in sorted(set(got) | set(exp)):
                    if got.get(k) != exp.get(k):
                        print(f"  key {k}:\n    rvim  : {got.get(k)}\n    oracle: {exp.get(k)}", file=sys.stderr)
                return 1
            print("PASS diagnostic_changed_zero_marshal_parity (exact match with nvim 0.12.6)")
        else:
            print("PASS diagnostic_changed_zero_marshal_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for DiagnosticChanged delivery and M.show handler/hide behavior."""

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
  'delta epsilon zeta',
  'eta theta iota',
}})

local ns = api.nvim_create_namespace('ws2_pr1_diag')
local base_diags = {{
  {{
    lnum = 0, col = 0, end_lnum = 0, end_col = 5,
    severity = vim.diagnostic.severity.ERROR,
    message = 'first error',
    user_data = {{ tag = 'orig1' }},
  }},
  {{
    lnum = 1, col = 6, end_lnum = 1, end_col = 13,
    severity = vim.diagnostic.severity.WARN,
    message = 'second warn',
    user_data = {{ tag = 'orig2' }},
  }},
}}

-- 1. Default status autocmd presence + set with all built-in handlers false
local init_aus = api.nvim_get_autocmds({{ event = 'DiagnosticChanged' }})
local init_au_groups = {{}}
for _, au in ipairs(init_aus) do
  init_au_groups[#init_au_groups + 1] = au.group_name or ''
end
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false,
}})
local after_fast_get = vim.diagnostic.get(buf, {{ namespace = ns }})

-- 1b. Monkey-patching vim.api.nvim_exec_autocmds while only default status hook exists must still pass opts.data
local wrapped_seen = nil
local saved_exec = api.nvim_exec_autocmds
api.nvim_exec_autocmds = function(ev, opts)
  if ev == 'DiagnosticChanged' then
    wrapped_seen = {{
      has_data = type(opts.data) == 'table',
      count = opts.data and opts.data.diagnostics and #opts.data.diagnostics or -1,
      first_msg = opts.data and opts.data.diagnostics and opts.data.diagnostics[1] and opts.data.diagnostics[1].message or '',
    }}
  end
  return saved_exec(ev, opts)
end
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false,
}})
api.nvim_exec_autocmds = saved_exec

-- 2. Show built-in virtual_text/underline, then hide via set(..., all false)
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = true, signs = false, underline = true,
}})
local ns_meta = vim.diagnostic.get_namespace(ns)
local marks_when_shown = 0
for _, ns_id in pairs(api.nvim_get_namespaces()) do
  if ns_id ~= ns_meta.user_data.location_ns then
    marks_when_shown = marks_when_shown + #api.nvim_buf_get_extmarks(buf, ns_id, 0, -1, {{}})
  end
end
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false,
}})
local marks_after_hide = 0
for _, ns_id in pairs(api.nvim_get_namespaces()) do
  if ns_id ~= ns_meta.user_data.location_ns then
    marks_after_hide = marks_after_hide + #api.nvim_buf_get_extmarks(buf, ns_id, 0, -1, {{}})
  end
end

-- 3. Custom user-defined handler show & hide side effects
local custom_events = {{}}
vim.diagnostic.handlers.ws2_custom = {{
  show = function(namespace, bufnr, diagnostics, opts)
    custom_events[#custom_events + 1] = {{ 'show', #diagnostics, bufnr == buf }}
  end,
  hide = function(namespace, bufnr)
    custom_events[#custom_events + 1] = {{ 'hide', bufnr == buf }}
  end,
}}
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false, ws2_custom = true,
}})
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false, ws2_custom = false,
}})
vim.diagnostic.handlers.ws2_custom = nil

-- 4. User Lua callbacks: ordering, once, data mutation isolation, nested set()
local cb_log = {{}}
local nested_done = false
local g_user = api.nvim_create_augroup('ws2_pr1_user', {{ clear = true }})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = g_user,
  callback = function(ev)
    cb_log[#cb_log + 1] = {{ 'cb1', #ev.data.diagnostics, ev.data.diagnostics[1].message, ev.data.diagnostics[1].user_data.tag }}
    -- Mutate ev.data to verify isolation from cb2 and cached diagnostics
    ev.data.diagnostics[1].message = 'MUTATED_BY_CB1'
    ev.data.diagnostics[1].user_data.tag = 'MUTATED_TAG'
  end,
}})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = g_user,
  once = true,
  callback = function(ev)
    cb_log[#cb_log + 1] = {{ 'cb_once', #ev.data.diagnostics, ev.data.diagnostics[1].message, ev.data.diagnostics[1].user_data.tag }}
  end,
}})
api.nvim_create_autocmd('DiagnosticChanged', {{
  group = g_user,
  callback = function(ev)
    cb_log[#cb_log + 1] = {{ 'cb2', #ev.data.diagnostics, ev.data.diagnostics[1].message, ev.data.diagnostics[1].user_data.tag }}
    if not nested_done then
      nested_done = true
      vim.diagnostic.set(ns, buf, {{
        {{
          lnum = 2, col = 0, end_lnum = 2, end_col = 3,
          severity = vim.diagnostic.severity.INFO,
          message = 'nested diag',
          user_data = {{ tag = 'nested' }},
        }},
      }}, {{ virtual_text = false, signs = false, underline = false }})
    end
  end,
}})

-- 5. Vimscript DiagnosticChanged autocmd
vim.cmd([[
  let g:ws2_vim_events = []
  augroup ws2_pr1_vim
    autocmd!
    autocmd DiagnosticChanged * call add(g:ws2_vim_events, [+expand('<abuf>'), len(get(v:event, 'diagnostics', []))])
  augroup END
]])

vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false,
}})
local after_nested_get = vim.diagnostic.get(buf, {{ namespace = ns }})
local vim_events = vim.g.ws2_vim_events

-- 6. eventignore suppresses DiagnosticChanged
vim.o.eventignore = 'DiagnosticChanged'
local pre_ignore_len = #cb_log
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false,
}})
local post_ignore_len = #cb_log
vim.o.eventignore = ''

-- 7. Option function call count / error parity on empty M.show(ns, buf, {{}}) and last-diag clear M.set(ns, buf, {{}})
local opt_fn_calls = 0
local opt_fn_opts = {{
  virtual_text = function()
    opt_fn_calls = opt_fn_calls + 1
    return false
  end,
  signs = false,
  underline = false,
}}
local err_opt_opts = {{
  virtual_text = function()
    error('opt_fn_should_not_run_when_empty')
  end,
  signs = false,
  underline = false,
}}
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{ virtual_text = false, signs = false, underline = false }})
local ok_show_empty = pcall(vim.diagnostic.show, ns, buf, {{}}, err_opt_opts)
vim.diagnostic.show(ns, buf, {{}}, opt_fn_opts)
local calls_after_show_empty = opt_fn_calls
local ok_clear_err = pcall(vim.diagnostic.set, ns, buf, {{}}, err_opt_opts)
vim.diagnostic.set(ns, buf, {{}}, opt_fn_opts)
local calls_after_clear = opt_fn_calls
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), opt_fn_opts)
local calls_after_nonempty = opt_fn_calls
local ok_nonempty_err = pcall(vim.diagnostic.set, ns, buf, vim.deepcopy(base_diags), err_opt_opts)

-- 8. Clearing all DiagnosticChanged autocmds (including nvim.diagnostic.status)
vim.cmd('augroup ws2_pr1_vim | autocmd! | augroup END')
api.nvim_del_augroup_by_id(g_user)
api.nvim_clear_autocmds({{ group = 'nvim.diagnostic.status' }})
local zero_aus = #api.nvim_get_autocmds({{ event = 'DiagnosticChanged' }})
vim.diagnostic.set(ns, buf, vim.deepcopy(base_diags), {{
  virtual_text = false, signs = false, underline = false,
}})
local after_zero_get = vim.diagnostic.get(buf, {{ namespace = ns }})

local function strip_ids(list)
  local res = {{}}
  for i, d in ipairs(list) do
    res[i] = {{
      lnum = d.lnum, col = d.col, end_lnum = d.end_lnum, end_col = d.end_col,
      severity = d.severity, message = d.message, user_data = d.user_data,
    }}
  end
  return res
end

local out = {{
  init_au_groups = init_au_groups,
  after_fast_get = strip_ids(after_fast_get),
  wrapped_seen = wrapped_seen,
  marks_when_shown_gt0 = marks_when_shown > 0,
  marks_after_hide = marks_after_hide,
  custom_events = custom_events,
  cb_log = cb_log,
  after_nested_get = strip_ids(after_nested_get),
  vim_events = vim_events,
  ignore_delta = post_ignore_len - pre_ignore_len,
  ok_show_empty = ok_show_empty,
  calls_after_show_empty = calls_after_show_empty,
  ok_clear_err = ok_clear_err,
  calls_after_clear = calls_after_clear,
  calls_after_nonempty = calls_after_nonempty,
  ok_nonempty_err = ok_nonempty_err,
  zero_aus = zero_aus,
  after_zero_get = strip_ids(after_zero_get),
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
    with tempfile.TemporaryDirectory(prefix="diag-autocmd-show-") as td:
        tmp = Path(td)
        got = run_probe(binary, ROOT / "runtime", tmp, "rvim")
        assert got["marks_when_shown_gt0"] is True, got
        assert got["wrapped_seen"] == {"has_data": True, "count": 2, "first_msg": "first error"}, got
        assert got["marks_after_hide"] == 0, got
        assert got["ignore_delta"] == 0, got
        assert got["zero_aus"] == 0, got
        assert got["ok_show_empty"] is True and got["calls_after_show_empty"] == 0, got
        assert got["ok_clear_err"] is True and got["calls_after_clear"] == 0, got
        assert got["calls_after_nonempty"] == 1 and got["ok_nonempty_err"] is False, got
        if ORACLE.is_file():
            want = run_probe(ORACLE, None, tmp, "nvim")
            assert got == want, f"diagnostic_autocmd_show parity mismatch:\ngot={got}\nwant={want}"
            print("PASS diagnostic_autocmd_show_parity (exact match with nvim 0.12.6)")
        else:
            print("PASS diagnostic_autocmd_show_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

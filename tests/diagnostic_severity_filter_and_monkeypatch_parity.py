#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for vim.diagnostic severity filters and handler monkeypatching.

Covers two P0 regressions:
1. severity_mask_for_filter() passing number instead of { severity = sev } to severity_predicate()
   when underline/signs/virtual_text configure severity = min/max/single/list.
2. orig_builtin_handlers lazy capture (Case A: table replaced before first M.show()) and
   table-only comparison (Case B: .show/.hide mutated in-place after first M.show()).
"""

import json
import os
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def run_lua(binary: Path, runtime: Path | None, lua: str) -> dict:
    import tempfile

    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    with tempfile.TemporaryDirectory(prefix="diag-parity-") as td:
        script = Path(td) / "probe.lua"
        script.write_text(
            "local _ok, _err = xpcall(function()\n"
            + lua
            + "\nend, debug.traceback)\n"
            + "if not _ok then io.stderr:write('LUA_ERR: ' .. tostring(_err) .. '\\n'); vim.cmd('cq!') end\n"
            + "vim.cmd('qa!')\n",
            encoding="utf-8",
        )
        proc = subprocess.run(
            [
                str(binary),
                "--clean",
                "--headless",
                "-u",
                "NONE",
                "-i",
                "NONE",
                "-S",
                str(script),
            ],
            capture_output=True,
            stdin=subprocess.DEVNULL,
            text=True,
            env=env,
            timeout=30,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"{binary} failed (rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
            )
        for line in (proc.stderr + "\n" + proc.stdout).splitlines():
            if line.startswith("RESULT_JSON="):
                return json.loads(line[len("RESULT_JSON=") :])
        raise RuntimeError(
            f"{binary} produced no RESULT_JSON:\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )


SEVERITY_PROBE = r"""
local api = vim.api
vim.o.columns = 100
vim.o.lines = 30
vim.o.swapfile = false
vim.g._diag_sync_apply = true

local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, {
  'local alpha = 1 -- error line',
  'local beta = 2 -- warn line',
  'local gamma = 3 -- info line',
  'local delta = 4 -- hint line',
})

local sev = vim.diagnostic.severity
local diags = {
  { lnum = 0, col = 6, end_col = 11, severity = sev.ERROR, message = 'err' },
  { lnum = 1, col = 6, end_col = 10, severity = sev.WARN, message = 'warn' },
  { lnum = 2, col = 6, end_col = 11, severity = sev.INFO, message = 'info' },
  { lnum = 3, col = 6, end_col = 11, severity = sev.HINT, message = 'hint' },
}

local filters = {
  { name = 'min_warn', val = { min = sev.WARN } },
  { name = 'max_info', val = { max = sev.INFO } },
  { name = 'single_error', val = sev.ERROR },
  { name = 'list_err_hint', val = { sev.ERROR, sev.HINT } },
}

local function snapshot_ns(ns_id)
  if not ns_id then
    return {}
  end
  local marks = api.nvim_buf_get_extmarks(buf, ns_id, 0, -1, { details = true })
  local out = {}
  for _, m in ipairs(marks) do
    local d = m[4] or {}
    out[#out + 1] = {
      row = m[2],
      col = m[3],
      end_row = d.end_row,
      end_col = d.end_col,
      hl_group = d.hl_group,
      sign_text = d.sign_text,
      sign_hl_group = d.sign_hl_group,
      virt_text = d.virt_text,
    }
  end
  table.sort(out, function(a, b)
    if a.row ~= b.row then return a.row < b.row end
    if a.col ~= b.col then return a.col < b.col end
    return (a.hl_group or a.sign_hl_group or '') < (b.hl_group or b.sign_hl_group or '')
  end)
  return out
end

local results = {}
for _, kind in ipairs({ 'underline', 'signs', 'virtual_text' }) do
  for _, f in ipairs(filters) do
    local ns = api.nvim_create_namespace('sev_' .. kind .. '_' .. f.name)
    local cfg = { underline = false, signs = false, virtual_text = false }
    cfg[kind] = { severity = f.val }
    vim.diagnostic.config(cfg, ns)
    vim.diagnostic.set(ns, buf, diags)
    local ns_obj = vim.diagnostic.get_namespace(ns)
    local ud = ns_obj.user_data or {}
    local target_ns = kind == 'underline' and ud.underline_ns
      or kind == 'signs' and ud.sign_ns
      or ud.virt_text_ns
    results[kind .. ':' .. f.name] = snapshot_ns(target_ns)
    vim.diagnostic.reset(ns, buf)
  end
end
print('RESULT_JSON=' .. vim.json.encode(results))
"""

# Case A: fresh process, replace handlers.signs and handlers.underline tables BEFORE first M.show()
MONKEYPATCH_CASE_A_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
vim.g._diag_sync_apply = true

local counts = { signs_show = 0, signs_hide = 0, ul_show = 0, ul_hide = 0 }
local orig_signs = vim.diagnostic.handlers.signs
local orig_ul = vim.diagnostic.handlers.underline

vim.diagnostic.handlers.signs = {
  show = function(ns, bufnr, diags, opts)
    counts.signs_show = counts.signs_show + #diags
    return orig_signs.show(ns, bufnr, diags, opts)
  end,
  hide = function(ns, bufnr)
    counts.signs_hide = counts.signs_hide + 1
    return orig_signs.hide(ns, bufnr)
  end,
}
vim.diagnostic.handlers.underline = {
  show = function(ns, bufnr, diags, opts)
    counts.ul_show = counts.ul_show + #diags
    return orig_ul.show(ns, bufnr, diags, opts)
  end,
  hide = function(ns, bufnr)
    counts.ul_hide = counts.ul_hide + 1
    return orig_ul.hide(ns, bufnr)
  end,
}

local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, { 'local x = 1', 'local y = 2' })
local ns = api.nvim_create_namespace('mp_case_a')
vim.diagnostic.set(ns, buf, {
  { lnum = 0, col = 6, end_col = 7, severity = vim.diagnostic.severity.ERROR, message = 'e1' },
  { lnum = 1, col = 6, end_col = 7, severity = vim.diagnostic.severity.WARN, message = 'w1' },
})
print('RESULT_JSON=' .. vim.json.encode(counts))
"""

# Case B: fresh process, first M.show() runs unpatched, THEN mutate .show in-place on same tables
MONKEYPATCH_CASE_B_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
vim.g._diag_sync_apply = true

local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, { 'local x = 1', 'local y = 2' })
local ns = api.nvim_create_namespace('mp_case_b')

-- First show with unmodified built-in handlers (triggers fast path)
vim.diagnostic.set(ns, buf, {
  { lnum = 0, col = 6, end_col = 7, severity = vim.diagnostic.severity.ERROR, message = 'e1' },
})

-- Now monkeypatch .show in-place on the SAME handler tables
local counts = { signs_show = 0, ul_show = 0 }
local orig_signs_show = vim.diagnostic.handlers.signs.show
local orig_ul_show = vim.diagnostic.handlers.underline.show

vim.diagnostic.handlers.signs.show = function(ns_, bufnr, diags, opts)
  counts.signs_show = counts.signs_show + #diags
  return orig_signs_show(ns_, bufnr, diags, opts)
end
vim.diagnostic.handlers.underline.show = function(ns_, bufnr, diags, opts)
  counts.ul_show = counts.ul_show + #diags
  return orig_ul_show(ns_, bufnr, diags, opts)
end

vim.diagnostic.set(ns, buf, {
  { lnum = 0, col = 6, end_col = 7, severity = vim.diagnostic.severity.ERROR, message = 'e1' },
  { lnum = 1, col = 6, end_col = 7, severity = vim.diagnostic.severity.WARN, message = 'w1' },
})
print('RESULT_JSON=' .. vim.json.encode(counts))
"""


# Case C: vim.diagnostic.status(0) must emit severities in E->W->I->H order (array part 1..4)
DIAG_STATUS_ORDER_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, { 'a', 'b', 'c', 'd' })
local sev = vim.diagnostic.severity
local ns = api.nvim_create_namespace('status_order_test')
vim.diagnostic.set(ns, buf, {
  { lnum = 3, col = 0, severity = sev.HINT, message = 'h' },
  { lnum = 2, col = 0, severity = sev.INFO, message = 'i' },
  { lnum = 1, col = 0, severity = sev.WARN, message = 'w' },
  { lnum = 0, col = 0, severity = sev.ERROR, message = 'e' },
})
local status = vim.diagnostic.status(0)
local keys = {}
for k, v in pairs(vim.diagnostic.count(0)) do
  keys[#keys + 1] = { k, v }
end
print('RESULT_JSON=' .. vim.json.encode({ status = status, keys = keys }))
"""


# Case D: signs={text={[1]=''}, numhl={[1]='ErrorMsg'}} parity against nvim 0.12.6
SIGN_EDGE_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
vim.o.number = true
vim.o.signcolumn = 'yes'
vim.g._diag_sync_apply = true

local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, { 'hello world' })
local ns1 = api.nvim_create_namespace('sign_empty_text_numhl')
vim.diagnostic.config({ signs = { text = { [1] = '' }, numhl = { [1] = 'ErrorMsg' } } }, ns1)
vim.diagnostic.set(ns1, buf, { { lnum = 0, col = 0, severity = 1, message = 'e' } })
vim.cmd('redraw!')
local ud1 = vim.diagnostic.get_namespace(ns1).user_data
local marks1 = ud1.sign_ns and api.nvim_buf_get_extmarks(buf, ud1.sign_ns, 0, -1, { details = true }) or {}
local norm1 = {}
for _, m in ipairs(marks1) do
  local d = m[4] or {}
  norm1[#norm1 + 1] = {
    row = m[2], col = m[3],
    sign_text = d.sign_text,
    sign_hl_group = d.sign_hl_group,
    number_hl_group = d.number_hl_group,
  }
end
vim.diagnostic.reset(ns1, buf)

-- Also test scratch buffer + underline=false + end_col + exit without reset (exercises sh.flags|=1 in decor_free)
local b2 = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(b2, 0, -1, false, { 'hello' })
api.nvim_win_set_buf(0, b2)
local ns_b2 = api.nvim_create_namespace('sign_empty_text_numhl_no_reset')
vim.diagnostic.config({ signs = { text = { [1] = '' }, numhl = { [1] = 'ErrorMsg' } }, underline = false }, ns_b2)
vim.diagnostic.set(ns_b2, b2, { { lnum = 0, col = 0, end_col = 5, severity = 1, message = 'e' } })
local ud2 = vim.diagnostic.get_namespace(ns_b2).user_data
local marks2 = ud2.sign_ns and api.nvim_buf_get_extmarks(b2, ud2.sign_ns, 0, -1, { details = true }) or {}

print('RESULT_JSON=' .. vim.json.encode({
  empty_text_numhl = norm1,
  no_reset_mark_count = #marks2,
}))
"""

# Case E (rvim-only safety): 200-char sign text must return a clean Lua error
# instead of overflowing sh.text[2] (upstream nvim 0.12.6 aborts with SIGABRT).
SIGN_LONG_TEXT_SAFETY_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
vim.o.number = true
vim.o.signcolumn = 'yes'
vim.g._diag_sync_apply = true

local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, { 'hello world' })
local ns2 = api.nvim_create_namespace('sign_long_text')
vim.diagnostic.config({ signs = { text = { [4] = string.rep('A', 200) } } }, ns2)
local ok_long, err_long = pcall(vim.diagnostic.set, ns2, buf, {
  { lnum = 0, col = 0, severity = 4, message = 'h' },
})
vim.diagnostic.reset(ns2, buf)

print('RESULT_JSON=' .. vim.json.encode({
  long_text_errored = (not ok_long) and tostring(err_long):find('sign_text', 1, true) ~= nil,
}))
"""


# Case E: vim.diagnostic.set must normalize input diags in-place even with no DiagnosticChanged listeners (Bug #13)
SET_INPLACE_NORM_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
local ns = api.nvim_create_namespace('inplace_norm_test')
local diags = { { lnum = 0, col = 0, message = 'hi' } }
vim.diagnostic.set(ns, 0, diags)
local ok, err = pcall(vim.diagnostic.show, ns, 0, diags)
local qf = vim.diagnostic.toqflist(diags)
local d = diags[1]
-- Also verify unloaded buffer path
local ubuf = api.nvim_create_buf(false, false)
local udiags = { { lnum = 0, col = 2, message = 'unloaded' } }
vim.diagnostic.set(ns, ubuf, udiags)
local ud = udiags[1]
print('RESULT_JSON=' .. vim.json.encode({
  show_ok = ok,
  show_err = err,
  qf = qf,
  has_bufnr = (d.bufnr == api.nvim_get_current_buf()),
  has_ns = (d.namespace == ns),
  severity = d.severity,
  end_lnum = d.end_lnum,
  end_col = d.end_col,
  has_extmark_id = (type(d._extmark_id) == 'number' and d._extmark_id > 0),
  unloaded_bufnr = (ud.bufnr == ubuf),
  unloaded_end_lnum = ud.end_lnum,
  unloaded_end_col = ud.end_col,
}))
"""


# Case F: vim.diagnostic.config({ severity_sort = true / { reverse = true } }) underline & sign extmark order (v0.4.1 #17)
SEVERITY_SORT_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
local buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buf, 0, -1, false, { 'alpha beta gamma delta', 'second line here' })
api.nvim_win_set_buf(0, buf)

local function collect_for(sev_sort)
  local ns = api.nvim_create_namespace('sev_sort_' .. vim.inspect(sev_sort))
  vim.diagnostic.config({
    underline = true,
    signs = true,
    virtual_text = false,
    severity_sort = sev_sort,
  }, ns)
  -- Unsorted severities on same line & range so extmark order/hl/priority directly reflects severity_sort
  vim.diagnostic.set(ns, buf, {
    { lnum = 0, col = 0, end_col = 5, severity = vim.diagnostic.severity.WARN, message = 'w' },
    { lnum = 0, col = 0, end_col = 5, severity = vim.diagnostic.severity.ERROR, message = 'e' },
    { lnum = 0, col = 0, end_col = 5, severity = vim.diagnostic.severity.HINT, message = 'h' },
    { lnum = 0, col = 0, end_col = 5, severity = vim.diagnostic.severity.INFO, message = 'i' },
  })
  local ns_info = vim.diagnostic.get_namespace(ns)
  local ul_marks = api.nvim_buf_get_extmarks(buf, ns_info.user_data.underline_ns, 0, -1, { details = true })
  local sign_marks = api.nvim_buf_get_extmarks(buf, ns_info.user_data.sign_ns, 0, -1, { details = true })
  local ul = {}
  for _, m in ipairs(ul_marks) do
    ul[#ul + 1] = { m[2], m[3], m[4].hl_group, m[4].priority }
  end
  local signs = {}
  for _, m in ipairs(sign_marks) do
    signs[#signs + 1] = { m[2], m[4].sign_text, m[4].sign_hl_group, m[4].priority }
  end
  if not sev_sort then
    -- When severity_sort is false, equal-position equal-priority marks have unspecified
    -- tie order in upstream Neovim's marktree; compare as a deterministic set.
    table.sort(ul, function(a, b) return a[3] < b[3] end)
    table.sort(signs, function(a, b) return a[2] < b[2] end)
  end
  return { ul = ul, signs = signs }
end

print('RESULT_JSON=' .. vim.json.encode({
  none = collect_for(false),
  asc = collect_for(true),
  rev = collect_for({ reverse = true }),
}))
"""


# Case G: Custom severities outside 1..=4 (e.g. 0 and 5) must still render 'U' signs via Lua fallback (v0.4.1 #20)
CUSTOM_SEVERITY_SIGNS_PROBE = r"""
local api = vim.api
vim.o.swapfile = false
local buf = api.nvim_create_buf(false, true)
api.nvim_buf_set_lines(buf, 0, -1, false, { 'line zero', 'line one', 'line two' })
api.nvim_win_set_buf(0, buf)
local ns = api.nvim_create_namespace('custom_sev_signs')
vim.diagnostic.config({ signs = true, underline = false, virtual_text = false }, ns)
vim.diagnostic.set(ns, buf, {
  { lnum = 0, col = 0, severity = 0, message = 'sev0' },
  { lnum = 1, col = 0, severity = 5, message = 'sev5' },
  { lnum = 2, col = 0, severity = vim.diagnostic.severity.ERROR, message = 'err' },
})
local ns_info = vim.diagnostic.get_namespace(ns)
local sign_marks = api.nvim_buf_get_extmarks(buf, ns_info.user_data.sign_ns, 0, -1, { details = true })
local signs = {}
for _, m in ipairs(sign_marks) do
  signs[#signs + 1] = { m[2], m[4].sign_text, m[4].sign_hl_group }
end
print('RESULT_JSON=' .. vim.json.encode({ signs = signs }))
"""


def main() -> int:
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} <path-to-rvi>", file=sys.stderr)
        return 2
    rvim = Path(sys.argv[1]).resolve()
    if not ORACLE.exists():
        print(f"SKIP: pinned nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1

    runtime = ROOT / "runtime"
    for label, probe in [
        ("severity_filters", SEVERITY_PROBE),
        ("severity_sort", SEVERITY_SORT_PROBE),
        ("custom_severity_signs", CUSTOM_SEVERITY_SIGNS_PROBE),
        ("monkeypatch_case_a", MONKEYPATCH_CASE_A_PROBE),
        ("monkeypatch_case_b", MONKEYPATCH_CASE_B_PROBE),
        ("diag_status_order", DIAG_STATUS_ORDER_PROBE),
        ("sign_edge_cases", SIGN_EDGE_PROBE),
        ("set_inplace_norm", SET_INPLACE_NORM_PROBE),
    ]:
        expected = run_lua(ORACLE, None, probe)
        actual = run_lua(rvim, runtime, probe)
        if actual != expected:
            print(f"FAIL [{label}]: mismatch vs nvim 0.12.6", file=sys.stderr)
            print("EXPECTED:", json.dumps(expected, sort_keys=True), file=sys.stderr)
            print("ACTUAL:  ", json.dumps(actual, sort_keys=True), file=sys.stderr)
            return 1
        if label == "monkeypatch_case_a":
            assert actual["signs_show"] == 2 and actual["ul_show"] == 2, actual
        elif label == "monkeypatch_case_b":
            assert actual["signs_show"] == 2 and actual["ul_show"] == 2, actual

    safety = run_lua(rvim, runtime, SIGN_LONG_TEXT_SAFETY_PROBE)
    if not safety.get("long_text_errored"):
        print(f"FAIL [sign_long_text_safety]: {safety}", file=sys.stderr)
        return 1

    print(
        "PASS diagnostic_severity_filter_and_monkeypatch_parity "
        "(12 severity filter combos + Case A pre-show table swap + Case B post-show in-place .show swap + sign edge/overflow safety; exact match with nvim 0.12.6)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

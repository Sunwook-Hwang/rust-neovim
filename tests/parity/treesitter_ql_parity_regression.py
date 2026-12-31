#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""vim.treesitter language (language_version, minimum_language_version, register,
get_filetypes, require_language, inspect) and query (list_predicates, list_directives,
add_predicate, add_directive, get_files, set, omnifunc, lint, edit), rvim vs official Neovim."""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import compare  # noqa: E402

PROBE = r"""
local api = vim.api
local ts = vim.treesitter

local function sorted(tbl)
  local copy = {}
  for i = 1, #tbl do copy[i] = tbl[i] end
  table.sort(copy)
  return copy
end

-- 1. language_version, minimum_language_version, register, get_filetypes, require_language
local l_ver = ts.language_version
local l_min_ver = ts.minimum_language_version
ts.language.register("my_custom_lang", { "my_ft_a", "my_ft_b" })
local l_fts = sorted(ts.language.get_filetypes("my_custom_lang"))
local l_req_missing_silent = ts.language.require_language("nonexistent_lang_xyz", nil, true)
local l_req_missing_falsy = not ts.language.require_language("nonexistent_lang_xyz")

-- 2. query.list_predicates, list_directives, add_predicate, add_directive, get_files, set
local l_preds_before = sorted(ts.query.list_predicates())
local l_dirs_before = sorted(ts.query.list_directives())
local l_pred_dup_err = not pcall(ts.query.add_predicate, "eq?", function() return true end)
ts.query.add_predicate("custom-pred?", function() return true end)
local l_dir_dup_err = not pcall(ts.query.add_directive, "set!", function() end)
ts.query.add_directive("custom-dir!", function() end)
local l_preds_after = sorted(ts.query.list_predicates())
local l_dirs_after = sorted(ts.query.list_directives())
local l_files = ts.query.get_files("lua", "highlights")
ts.query.set("my_custom_lang", "highlights", "(identifier) @variable")

-- 3. query.omnifunc findstart=1 and findstart=0 (no parser -> -2)
local l_buf = api.nvim_create_buf(false, true)
api.nvim_set_current_buf(l_buf)
api.nvim_buf_set_lines(l_buf, 0, -1, false, { "(#eq? @a)" })
api.nvim_win_set_cursor(0, { 1, 5 })
local l_omni_start = ts.query.omnifunc(1, "")
local l_omni_no_parser = ts.query.omnifunc(0, "#eq")

-- 4. query.lint clear + edit (function check)
ts.query.lint(l_buf, { clear = true })

local lua = {
  ver = l_ver,
  min_ver = l_min_ver,
  fts = l_fts,
  req_missing_silent = l_req_missing_silent,
  req_missing_falsy = l_req_missing_falsy,
  preds_before = l_preds_before,
  dirs_before = l_dirs_before,
  pred_dup_err = l_pred_dup_err,
  dir_dup_err = l_dir_dup_err,
  preds_after = l_preds_after,
  dirs_after = l_dirs_after,
  -- Install prefixes differ (rvim vs nvim runtime dir): keep the part from "queries/".
  files = vim.tbl_map(function(f) return f:match("queries/.*$") or f end, l_files),
  omni_start = l_omni_start,
  omni_no_parser = l_omni_no_parser,
  edit_ok = type(ts.query.edit) == "function",
  inspect_proc = type(ts.language.inspect) == "function",
}

vim.fn.writefile({ vim.json.encode(lua) }, vim.env.PARITY_RESULT)
"""


if __name__ == "__main__":
    raise SystemExit(compare(Path(__file__).stem, PROBE,
                             check=lambda g: [] if g["files"] and g["preds_before"] else [f"rvim: {g}"]))

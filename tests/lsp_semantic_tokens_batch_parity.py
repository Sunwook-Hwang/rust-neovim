#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for WS2 native Rust vim.lsp.semantic_tokens batch apply."""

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
local st = require('vim.lsp.semantic_tokens')
local util = require('vim.lsp.util')

-- Helper: test one buffer with given encoding, fileformat, lines, data, and optional LspTokenUpdate/wrap
local function run_case(opts)
  local buf = api.nvim_create_buf(false, true)
  api.nvim_set_current_buf(buf)
  api.nvim_buf_set_lines(buf, 0, -1, false, opts.lines)
  vim.bo[buf].filetype = opts.ft or 'lua'
  vim.bo[buf].fileformat = opts.ff or 'unix'
  util.buf_versions[buf] = 1

  local token_updates = {{}}
  local aug = nil
  if opts.with_autocmd then
    aug = api.nvim_create_augroup('ws2_st_test_' .. opts.name, {{ clear = true }})
    api.nvim_create_autocmd('LspTokenUpdate', {{
      group = aug,
      buffer = opts.global_autocmd and nil or buf,
      callback = function(ev)
        local t = ev.data.token
        local mods = {{}}
        for k in pairs(t.modifiers) do table.insert(mods, k) end
        table.sort(mods)
        table.insert(token_updates, {{
          line = t.line,
          start_col = t.start_col,
          end_line = t.end_line,
          end_col = t.end_col,
          type = t.type,
          mods = mods,
          client_id = ev.data.client_id,
        }})
      end,
    }})
  end

  local wrapped_calls = 0
  local orig_set_em = api.nvim_buf_set_extmark
  if opts.wrap_extmark then
    api.nvim_buf_set_extmark = function(...)
      wrapped_calls = wrapped_calls + 1
      return orig_set_em(...)
    end
  end

  local fake_client_id = opts.client_id
  local fake_client = {{
    id = fake_client_id,
    offset_encoding = opts.encoding,
    server_capabilities = {{
      semanticTokensProvider = {{
        legend = {{
          tokenTypes = {{ 'variable', 'function', 'keyword', 'string' }},
          tokenModifiers = {{ 'readonly', 'static', 'deprecated' }},
        }},
      }},
    }},
    supports_method = function() return false end,
    cancel_request = function() end,
  }}

  local orig_get_client = vim.lsp.get_client_by_id
  vim.lsp.get_client_by_id = function(id)
    if id == fake_client_id then return fake_client end
    return orig_get_client(id)
  end

  local ns = api.nvim_create_namespace('nvim.lsp.semantic_tokens:' .. fake_client_id)
  local highlighter = setmetatable({{
    bufnr = buf,
    augroup = api.nvim_create_augroup('ws2_st_hl_' .. opts.name, {{ clear = true }}),
    client_state = {{
      [fake_client_id] = {{
        namespace = ns,
        supports_range = false,
        supports_delta = false,
        active_request = {{ request_id = 1, version = 1 }},
        active_range_request = {{}},
        current_result = {{}},
        has_full_result = false,
      }},
    }},
  }}, getmetatable(vim.lsp._capability.all.semantic_tokens) or {{}})
  -- Use real STHighlighter methods via Capability.all.semantic_tokens
  local STHighlighter = vim.lsp._capability.all.semantic_tokens
  setmetatable(highlighter, STHighlighter)
  STHighlighter.active[buf] = highlighter

  highlighter:process_response({{ data = opts.data, resultId = 'r1' }}, fake_client, 1, 1, false)
  highlighter:on_win(0, #opts.lines - 1)

  if opts.wrap_extmark then
    api.nvim_buf_set_extmark = orig_set_em
  end

  local raw_marks = api.nvim_buf_get_extmarks(buf, ns, 0, -1, {{ details = true }})
  local marks = {{}}
  for _, m in ipairs(raw_marks) do
    table.insert(marks, {{
      row = m[2],
      col = m[3],
      end_row = m[4].end_row,
      end_col = m[4].end_col,
      hl_group = m[4].hl_group,
      priority = m[4].priority,
    }})
  end
  -- Sort marks deterministically (row, col, end_row, end_col, priority, hl_group)
  -- because Lua pairs(token.modifiers) iteration order is hash-randomized.
  table.sort(marks, function(a, b)
    if a.row ~= b.row then return a.row < b.row end
    if a.col ~= b.col then return a.col < b.col end
    if a.end_row ~= b.end_row then return a.end_row < b.end_row end
    if a.end_col ~= b.end_col then return a.end_col < b.end_col end
    if a.priority ~= b.priority then return a.priority < b.priority end
    return (a.hl_group or '') < (b.hl_group or '')
  end)

  local at_pos = nil
  if opts.check_pos then
    local res = st.get_at_pos(buf, opts.check_pos[1], opts.check_pos[2]) or {{}}
    at_pos = {{}}
    for i, t in ipairs(res) do
      local mods = {{}}
      for k in pairs(t.modifiers) do table.insert(mods, k) end
      table.sort(mods)
      at_pos[i] = {{
        line = t.line, start_col = t.start_col, end_line = t.end_line, end_col = t.end_col,
        type = t.type, mods = mods, client_id = t.client_id,
      }}
    end
  end

  STHighlighter.active[buf] = nil
  vim.lsp.get_client_by_id = orig_get_client
  if aug then api.nvim_del_augroup_by_id(aug) end
  api.nvim_buf_delete(buf, {{ force = true }})

  return {{
    marks = marks,
    at_pos = at_pos,
    token_updates = token_updates,
    wrapped_calls = wrapped_calls,
  }}
end

-- Test lines with ASCII, Korean (3-byte UTF-8, 1 UTF-16 unit), and Emoji (4-byte UTF-8, 2 UTF-16 units)
local lines = {{
  'local 한글 = "🚀ok"',
  'function foo(x)',
  '  return x + 1',
  'end',
}}

-- UTF-16 tokens:
-- Line 0: 'local' (0, len=5, keyword=2, mod=0)
-- Line 0: '한글' (delta_start=6, len=2 utf16, variable=0, mod=1|2=3 -> readonly+static)
-- Line 0: '"🚀ok"' (delta_start=5 -> char 11, len=6 utf16 ['"', '🚀'(2), 'o', 'k', '"'], string=3, mod=4 -> deprecated)
-- Line 1: 'function' (delta_line=1, start=0, len=8, keyword=2, mod=0)
-- Line 1->2 multiline token: starts at line 1 char 9 ('foo(x)\\n  return'), len = 6 + 1 + 8 = 15 (unix eol=1)
local data_utf16 = {{
  0, 0, 5, 2, 0,
  0, 6, 2, 0, 3,
  0, 5, 6, 3, 4,
  1, 0, 8, 2, 0,
  0, 9, 15, 1, 1,
}}

-- UTF-8 tokens on same line 0:
-- 'local' (0..5), '한글' (6..12 -> len=6 bytes), '"🚀ok"' (15..23 -> delta_start=9, len=8 bytes)
local data_utf8 = {{
  0, 0, 5, 2, 0,
  0, 6, 6, 0, 1,
  0, 9, 8, 3, 2,
}}

-- UTF-32 tokens on line 0:
-- 'local' (0, len=5), '한글' (delta=6, len=2), '"🚀ok"' (delta=5, len=5 codepoints)
local data_utf32 = {{
  0, 0, 5, 2, 0,
  0, 6, 2, 0, 1,
  0, 5, 5, 3, 0,
}}

local result = {{
  utf16_fast = run_case({{
    name = 'utf16_fast', client_id = 901, encoding = 'utf-16', lines = lines, data = data_utf16,
    check_pos = {{ 0, 7 }},
  }}),
  utf8_fast = run_case({{
    name = 'utf8_fast', client_id = 902, encoding = 'utf-8', lines = lines, data = data_utf8,
    check_pos = {{ 0, 16 }},
  }}),
  utf32_fast = run_case({{
    name = 'utf32_fast', client_id = 903, encoding = 'utf-32', lines = lines, data = data_utf32,
  }}),
  dos_multiline = run_case({{
    name = 'dos_multiline', client_id = 904, encoding = 'utf-16', ff = 'dos', lines = lines,
    data = {{ 1, 9, 16, 1, 0 }}, -- len=6 + 2(CRLF) + 8 = 16
  }}),
  autocmd_buf = run_case({{
    name = 'autocmd_buf', client_id = 905, encoding = 'utf-16', lines = lines, data = data_utf16,
    with_autocmd = true, global_autocmd = false,
  }}),
  autocmd_global = run_case({{
    name = 'autocmd_global', client_id = 906, encoding = 'utf-16', lines = lines, data = data_utf16,
    with_autocmd = true, global_autocmd = true,
  }}),
  wrapped_fallback = run_case({{
    name = 'wrapped_fallback', client_id = 907, encoding = 'utf-16', lines = lines, data = data_utf16,
    wrap_extmark = true,
  }}),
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
        print("usage: lsp_semantic_tokens_batch_parity.py <rvi-bin>", file=sys.stderr)
        return 2
    rvi = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="lsp-st-batch-") as td:
        tmp = Path(td)
        got = run_probe(rvi, ROOT / "runtime", tmp, "rvim")
        assert len(got["autocmd_buf"]["token_updates"]) == 5, "buf LspTokenUpdate fallback failed"
        assert len(got["autocmd_global"]["token_updates"]) == 5, "global LspTokenUpdate fallback failed"
        assert got["wrapped_fallback"]["wrapped_calls"] > 0, "monkey-patch fallback bypassed"

        if ORACLE.exists():
            exp = run_probe(ORACLE, None, tmp, "oracle")
            if got != exp:
                print("MISMATCH vs nvim 0.12.6!", file=sys.stderr)
                for k in sorted(set(got) | set(exp)):
                    if got.get(k) != exp.get(k):
                        print(f"  case {k}:\n    rvim  : {got.get(k)}\n    oracle: {exp.get(k)}", file=sys.stderr)
                return 1
            print("PASS lsp_semantic_tokens_batch_parity (exact match with nvim 0.12.6)")
        else:
            print("PASS lsp_semantic_tokens_batch_parity (oracle not installed; rvim invariants only)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

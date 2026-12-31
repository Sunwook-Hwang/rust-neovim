#!/usr/bin/env python3
"""Every key of every option dict of the API, with values of every type, does what nvim 0.12.6 does:
the result or the whole error message, from Lua (`vim.api`) and through the dispatcher (`vim.call`).
The keys come from spec/api/keysets_defs.h, so a new key is tested without a change here.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402

PROBE = r"""
local keysets = vim.json.decode(table.concat(vim.fn.readfile('keys.json'), '\n'))
local ns = vim.api.nvim_create_namespace('probe')
local out = {}
vim.api.nvim_buf_set_lines(0, 0, -1, true, { 'one two', 'three', 'four' })
vim.api.nvim_buf_set_extmark(0, ns, 0, 0, { id = 1, hl_group = 'Error', end_col = 3 })
-- nvim 0.12.6 releases callbacks of the default commands here and then lists numbers for them.
vim.cmd('augroup probe | augroup END | comclear | command Known echo 1')

local function with(base)
  return function(opts) return vim.tbl_extend('force', base, opts) end
end
local function same(opts) return opts end
local float = with({ relative = 'editor', row = 1, col = 1, width = 5, height = 2 })
local function scratch() return vim.api.nvim_create_buf(false, true) end

-- option dict -> calls that take it: function, arguments before it, what surrounds the key
local calls = {
  empty = { { 'nvim_parse_cmd', { 'echo 1' }, same } },
  context = { { 'nvim_get_context', {}, with({ types = { 'jumps' } }) } },
  set_decoration_provider = { { 'nvim_set_decoration_provider', { ns }, same } },
  set_extmark = { { 'nvim_buf_set_extmark', { 0, ns, 1, 0 }, same } },
  get_extmark = { { 'nvim_buf_get_extmark_by_id', { 0, ns, 1 }, same } },
  get_extmarks = { { 'nvim_buf_get_extmarks', { 0, ns, 0, 0 }, same } },
  keymap = { { 'nvim_set_keymap', { 'n', '<F5>', 'x' }, same }, { 'nvim_buf_set_keymap', { 0, 'n', '<F5>', 'x' }, same } },
  get_commands = { { 'nvim_get_commands', {}, same }, { 'nvim_buf_get_commands', { 0 }, same } },
  user_command = { { 'nvim_create_user_command', { 'Probe', 'echo 1' }, same } },
  win_config = { { 'nvim_open_win', { 0, false }, float }, { 'nvim_win_set_config', { 0 }, same } },
  runtime = { { 'nvim__get_runtime', { { 'nosuchfile' }, false }, same } },
  eval_statusline = { { 'nvim_eval_statusline', { 'a%=b' }, with({ maxwidth = 9 }) } },
  option = { { 'nvim_get_option_value', { 'tabstop' }, same }, { 'nvim_set_option_value', { 'tabstop', 8 }, same } },
  highlight = { { 'nvim_set_hl', { 0, 'Probe' }, same } },
  highlight_cterm = { { 'nvim_set_hl', { 0, 'Probe' }, function(opts) return { cterm = opts } end } },
  get_highlight = { { 'nvim_get_hl', { ns }, same } },
  get_ns = { { 'nvim_get_hl_ns', {}, same } },
  win_text_height = { { 'nvim_win_text_height', { 0 }, same } },
  clear_autocmds = { { 'nvim_clear_autocmds', {}, with({ event = 'User' }) } },
  create_autocmd = { { 'nvim_create_autocmd', { 'User' }, with({ command = 'let g:x = 1' }) } },
  exec_autocmds = { { 'nvim_exec_autocmds', { 'User' }, same } },
  get_autocmds = { { 'nvim_get_autocmds', {}, with({ event = 'User' }) } },
  create_augroup = { { 'nvim_create_augroup', { 'probe' }, same } },
  cmd = { { 'nvim_cmd', nil, with({ cmd = 'echo' }), { { output = true } } } },
  cmd_magic = { { 'nvim_cmd', nil, function(opts) return { cmd = 'echo', magic = opts } end, { {} } } },
  cmd_mods = { { 'nvim_cmd', nil, function(opts) return { cmd = 'echo', mods = opts } end, { {} } } },
  cmd_mods_filter = { { 'nvim_cmd', nil, function(opts) return { cmd = 'echo', mods = { filter = opts } } end, { {} } } },
  cmd_opts = { { 'nvim_cmd', { { cmd = 'echo', args = { '1' } } }, same } },
  echo_opts = { { 'nvim_echo', { { { 'a' } }, false }, same } },
  exec_opts = { { 'nvim_exec2', { 'echo 1' }, same } },
  buf_attach = { { 'nvim_buf_attach', { 0, false }, same } },
  buf_delete = { { 'nvim_buf_delete', { scratch }, same } },
  open_term = { { 'nvim_open_term', { scratch }, same } },
  complete_set = { { 'nvim__complete_set', { 0 }, same } },
  redraw = { { 'nvim__redraw', {}, same } },
  ns_opts = { { 'nvim__ns_set', { ns }, same } },
  tabpage_config = { { 'nvim_open_tabpage', { 0, false }, same } },
}
local lua_only = { 'function', 'thread' }
local values = {
  { 'nil', vim.NIL }, { 'true', true }, { 'false', false }, { '0', 0 }, { '-1', -1 }, { '7', 7 }, { '1.5', 1.5 }, { "''", '' },
  { "'x'", 'x' }, { "'Error'", 'Error' }, { "'editor'", 'editor' }, { 'NUL', 'a\0b' }, { '[]', {} }, { '[1]', { 1 } }, { "['x']", { 'x' } },
  { '[[x]]', { { 'x', 'Error' } } }, { '{}', vim.empty_dict() }, { '{x=1}', { x = 1 } }, { 'function', function() end },
}

local function note(what, ok, result, ...)
  -- The ShaDa entries of a context hold the time.
  if ok and what:find('^context') then result = vim.tbl_keys(result) table.sort(result) end
  result = vim.inspect(result):gsub('<function %d+>', '<function>'):gsub('%s+', ' ')
  table.insert(out, what .. ' => ' .. tostring(ok) .. ' ' .. result)
end
local function try(set, call, key, label, value)
  local name, before, wrap, after = call[1], call[2] or {}, call[3], call[4] or {}
  for _, way in ipairs(type(value) == 'function' and { 'api' } or { 'api', 'call' }) do
    local args = {}
    if way == 'call' then args[1] = name end
    for _, arg in ipairs(before) do table.insert(args, type(arg) == 'function' and arg() or arg) end
    table.insert(args, wrap(key and { [key] = value } or value))
    vim.list_extend(args, after)
    note(('%s.%s %s %s=%s'):format(set, name, way, tostring(key), label), pcall(way == 'api' and vim.api[name] or vim.call, unpack(args)))
    if name == 'nvim_set_hl' then note('   hl', pcall(vim.api.nvim_get_hl, 0, { name = 'Probe' })) end
    if name == 'nvim_buf_set_extmark' then
      note('   marks', pcall(vim.api.nvim_buf_get_extmarks, 0, ns, 0, -1, { details = true }))
      vim.api.nvim_buf_clear_namespace(0, ns, 1, -1)
    end
    if name == 'nvim_create_user_command' then note('   commands', pcall(vim.api.nvim_get_commands, {})) end
    if name == 'nvim_create_autocmd' then
      note('   autocmds', pcall(vim.api.nvim_get_autocmds, { event = 'User' }))
      vim.api.nvim_clear_autocmds({ event = 'User' })
    end
    if name == 'nvim_open_win' or name == 'nvim_win_set_config' then
      for _, win in ipairs(vim.api.nvim_list_wins()) do
        note('   config', pcall(vim.api.nvim_win_get_config, win))
      end
    end
    if vim.fn.tabpagenr('$') > 1 then vim.cmd('silent! tabonly!') end
    vim.cmd('silent! only!')
  end
end

local function probe(set)
  if not calls[set] then table.insert(out, 'NOT CALLED: ' .. set) end
  for _, call in ipairs(calls[set] or {}) do
    local keys = vim.list_extend({ 'nosuchkey', '', 'a\0b', 'e' }, keysets[set])
    for _, key in ipairs(keys) do
      for _, value in ipairs(values) do
        -- nvim 0.12.6 crashes on an empty 'addr', and takes any 'wins' item for an integer.
        local undefined = key == 'addr' and value[2] == ''
          or key == 'wins' and (value[1] == "['x']" or value[1] == '[[x]]')
        if not undefined then try(set, call, key, value[1], value[2]) end
      end
    end
    if call[3] == same then
      for _, value in ipairs(values) do try(set, call, nil, value[1], value[2]) end
    end
  end
end
local sets = vim.tbl_keys(keysets)
table.sort(sets)
for _, set in ipairs(sets) do
  local ok, why = pcall(probe, set)
  if not ok then table.insert(out, 'NOT CALLED: ' .. set .. ' ' .. why) end
end
local file = assert(io.open('out.txt', 'wb'))
file:write(table.concat(out, '\n'))
file:close()
vim.cmd('qall!')
"""


def keysets() -> dict[str, list[str]]:
    text = (ROOT / "spec/api/keysets_defs.h").read_text(encoding="utf-8")
    found = {}
    for body, name in re.findall(r"typedef struct \{(.*?)\} Dict\((\w+)\);", text, re.S):
        fields = re.findall(r"^\s+(\w+)(?:\([^;]*?\))?\s+(\w+)(?:\s+DictKey\((\w+)\))?;", body, re.M)
        # ShaDa entries and vim.text.diff() options are not arguments of an API function.
        if not name.startswith("_shada_") and name != "xdl_diff":
            found[name] = [key or field for kind, field, key in fields if kind != "OptionalKeys"]
    return found


def run(binary: str | Path, base: Path, keys: dict[str, list[str]]) -> list[str]:
    base.mkdir()
    (base / "probe.lua").write_text(PROBE, encoding="utf-8")
    (base / "keys.json").write_text(json.dumps(keys), encoding="utf-8")
    done = subprocess.run(
        [str(binary), "-u", "NONE", "-n", "-i", "NONE", "--headless", "-S", "probe.lua"],
        env=editor_env(binary, base), cwd=base, capture_output=True, timeout=60,
        stdin=subprocess.DEVNULL,
    )
    assert (base / "out.txt").exists(), f"{binary}: rc={done.returncode} {done.stderr[-600:]!r}"
    text = (base / "out.txt").read_bytes().decode("utf-8", "replace")
    return text.replace(str(base), "BASE").splitlines()


def main() -> int:
    binary = resolve_binary(sys.argv)
    keys = keysets()
    with tempfile.TemporaryDirectory(prefix="rvi-option-dict-") as tmp:
        base = Path(tmp).resolve()
        got, want = run(binary, base / "rvi", keys), run(oracle_path(), base / "nvim", keys)
    missing = [line for line in want if line.startswith("NOT CALLED")]
    assert not missing, missing
    differ = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in differ[:12]:
        print(f"  rvi:  {g[:260]}\n  nvim: {w[:260]}")
    assert not differ and len(got) == len(want), f"{len(differ)} lines differ, {len(got)} and {len(want)} lines"
    assert len(want) > 8000, f"the probe did not run to its end: {len(want)} lines"
    print(f"api_option_dict_parity: ok ({len(want)} lines match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

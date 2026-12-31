#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""Diagnostics are on the screen when `vim.diagnostic.set()` returns, at every list size, as in nvim 0.12.6.

Every case gives a buffer two lists, does one thing with them, and compares with nvim: the extmarks
of all handlers, `get()`, `count()`, the text on the screen, and the `DiagnosticChanged` events with
what was drawn when they came -- before that one thing, right after it, and after the event loop
ran. The cells and highlights an attached UI gets are compared at the end. The lists come from
`vim.diagnostic.set()` or from a language server. An editor that hangs in a case fails it.
"""

from __future__ import annotations

import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _ui_screen import DIED, compare

SETUP = r"""
local api = vim.api
vim.o.hidden = true
local A, B = api.nvim_create_namespace('A'), api.nvim_create_namespace('B')
local events, full = {}, false

-- The text of a value; a table with its keys in order, since pairs() has another order in each process.
local function text(v)
  if type(v) ~= 'table' then return tostring(v) end
  local keys, r = {}, {}
  for k in pairs(v) do keys[#keys + 1] = k end
  table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
  for i, k in ipairs(keys) do r[i] = tostring(k) .. '=' .. text(v[k]) end
  return '{' .. table.concat(r, ',') .. '}'
end

local first_buf = 0
local function add_items(r, tag, items)
  for _, d in ipairs(items) do
    local copy = {}
    for k, v in pairs(d) do copy[k] = v end
    copy.bufnr = d.bufnr and d.bufnr - first_buf
    copy.namespace = d.namespace == A and 'A' or d.namespace == B and 'B' or 'other'
    r[#r + 1] = tag .. text(copy)
  end
end

local function marks(buf)
  local r = {}
  if not api.nvim_buf_is_loaded(buf) then return r end
  for name, ns in pairs(api.nvim_get_namespaces()) do
    if name:match('diagnostic') then
      for _, m in ipairs(api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })) do
        m[4].ns_id = nil
        r[#r + 1] = name .. ' ' .. m[1] .. ' ' .. m[2] .. ' ' .. m[3] .. ' ' .. text(m[4])
      end
    end
  end
  table.sort(r)
  return r
end

local function state(buf)
  local r = marks(buf)
  if api.nvim_buf_is_valid(buf) then
    r[#r + 1] = 'count ' .. text(vim.diagnostic.count(buf))
    add_items(r, 'get ', vim.diagnostic.get(buf))
    add_items(r, 'get B ', vim.diagnostic.get(buf, { namespace = B, severity = { min = 2 } }))
  end
  vim.list_extend(r, events)
  events = {}
  vim.cmd('redraw!')
  for row = 1, vim.o.lines - 1 do
    local cells = {}
    for column = 1, vim.o.columns do cells[column] = vim.fn.screenstring(row, column) end
    r[#r + 1] = 'screen ' .. table.concat(cells)
  end
  return full and r or #r .. ' ' .. vim.fn.sha256(table.concat(r, '\n'))
end

api.nvim_create_autocmd('DiagnosticChanged', {
  callback = function(ev)
    events[#events + 1] = 'event ' .. ev.buf - first_buf .. ' marks ' .. #marks(ev.buf)
    add_items(events, 'event ', ev.data.diagnostics)
  end,
})

local function server(name)
  return vim.lsp.start({
    name = name,
    cmd = function()
      local closing = false
      return {
        request = function(method, _, callback)
          callback(nil, method == 'initialize' and { capabilities = {} } or nil)
          return true, 1
        end,
        notify = function() return true end,
        is_closing = function() return closing end,
        terminate = function() closing = true end,
      }
    end,
  }, { attach = false })
end
local servers

-- `n` items from the first source and up to 7 from the second. `step` spreads them over the n + 9 lines
-- with no line used twice: marks at one position are drawn in an order that differs between two runs
-- of nvim, since it follows the order of pairs(vim.diagnostic.handlers).
local function publish(source, buf, n, step)
  for k = 1, 2 do
    local list = {}
    for i = 1, k == 1 and n or math.min(n, 7) do
      local lnum, col, end_col = ((k - 1) * n + i) * step % (n + 9), i % 3, 3 + i % 2
      local severity, tagged = (i + k) % 4 + 1, i % 5 == 0
      if source == 'lsp' then
        list[i] = {
          range = { start = { line = lnum, character = col }, ['end'] = { line = lnum, character = end_col } },
          severity = severity, message = 'm' .. i, source = 's' .. k, code = i, tags = tagged and { 1 } or nil,
        }
      else
        list[i] = {
          lnum = lnum, col = col, end_col = end_col, severity = severity, message = 'm' .. i,
          source = 's' .. k, _tags = tagged and { unnecessary = true } or nil,
        }
      end
    end
    if source == 'lsp' then
      vim.lsp.diagnostic.on_publish_diagnostics(
        nil, { uri = vim.uri_from_bufnr(buf), diagnostics = list }, { client_id = servers[k], method = 'textDocument/publishDiagnostics' }
      )
    else
      vim.diagnostic.set(k == 1 and A or B, buf, list)
    end
  end
end

local function float(scope, extra)
  local buf, win = vim.diagnostic.open_float(vim.tbl_extend('force', { scope = scope }, extra or {}))
  if not buf then return { 'no float' } end
  local r = api.nvim_buf_get_lines(buf, 0, -1, false)
  for _, m in ipairs(api.nvim_buf_get_extmarks(buf, -1, 0, -1, { details = true })) do
    m[4].ns_id = nil
    r[#r + 1] = m[2] .. ' ' .. m[3] .. ' ' .. text(m[4])
  end
  r[#r + 1] = 'size ' .. api.nvim_win_get_width(win) .. ' ' .. api.nvim_win_get_height(win)
  api.nvim_win_close(win, true)
  return r
end

-- Marks of deleted lines end up at one position, so for the screen look at the lines below them.
local function below() vim.cmd('normal! 9Gzt') end

local actions = {
  none = function() end,
  del = function() vim.cmd('1,3d'); below() end,
  ins = function() api.nvim_buf_set_lines(0, 0, 0, false, { 'n1', 'n2' }) end,
  setl = function() api.nvim_buf_set_lines(0, 2, 6, false, { 'aaaa', 'bbbb' }); below() end,
  ins_edit = function()
    api.nvim_buf_set_lines(0, 0, 0, false, { 'n1' })
    api.nvim_buf_set_text(0, 3, 0, 3, 1, { 'Q' })
  end,
  hide = function() vim.diagnostic.hide() end,
  hideshow = function() vim.diagnostic.hide(); vim.cmd('1d'); vim.diagnostic.show(); below() end,
  reset = function() vim.diagnostic.reset() end,
  cfg = function() vim.diagnostic.config({ signs = { priority = 30 }, severity_sort = true }) end,
  wipe = function() vim.cmd('bwipe!') end,
  set2 = function(_, source, buf, n) vim.cmd('2d'); publish(source, buf, n, 19) end,
  -- The buffer is edited and gets another list while no window shows it.
  hidden = function(_, source, buf, n)
    vim.cmd('enew')
    api.nvim_buf_set_lines(buf, 0, 1, false, {})
    publish(source, buf, n, 23)
    vim.cmd('buffer ' .. buf)
  end,
  unload = function(_, _, buf) vim.cmd('enew'); vim.cmd('bunload! ' .. buf) end,
  fewer = function(_, source, buf, n) publish(source, buf, math.ceil(n / 2), 1) end,
  empty = function(_, source, buf) publish(source, buf, 0, 1) end,
  reset_ns = function(_, _, buf) vim.diagnostic.reset(A, buf) end,
  cfg_ns = function() vim.diagnostic.config({ virtual_text = { prefix = '>' }, underline = false }, A) end,
  disable = function(_, _, buf)
    vim.diagnostic.enable(false, { bufnr = buf })
    vim.cmd('1d')
    vim.diagnostic.enable(true, { bufnr = buf })
    below()
  end,
  handler = function(_, source, buf, n)
    vim.diagnostic.handlers.own = {
      show = function(_, b, list) events[#events + 1] = 'own show'; add_items(events, 'own ', list) end,
      hide = function(_, b) events[#events + 1] = 'own hide' end,
    }
    publish(source, buf, n, 29)
    vim.diagnostic.handlers.own = nil
  end,
  insert = function(_, source, buf, n)
    _G.publish_now = function() publish(source, buf, n, 37) end
    api.nvim_feedkeys(vim.keycode('iab<Cmd>lua publish_now()<CR><CR>c<Esc>'), 'nx', false)
  end,
  undo = function() vim.cmd('1,3d'); vim.cmd('undo'); below() end,
  soon = function() vim.schedule(function() vim.cmd('1,3d'); below() end) end,
  -- Two sources on the same lines: which sign is shown follows the ids of the extmarks.
  same_line = function(_, _, buf)
    vim.diagnostic.config({ virtual_text = false, underline = false })
    vim.diagnostic.config({ virtual_text = false, underline = false }, A)
    local list = vim.diagnostic.get(buf, { namespace = A })
    for i, d in ipairs(list) do list[i] = { lnum = d.lnum, col = 0, message = 'same', severity = d.severity % 4 + 1 } end
    vim.diagnostic.set(B, buf, vim.list_slice(list, 1, 40))
  end,
  float = function(note, _, buf)
    api.nvim_win_set_cursor(0, { 8, 1 })
    note(float('line')); note(float('cursor')); note(float('line', { severity_sort = true, source = true }))
    if api.nvim_buf_line_count(buf) < 100 then note(float('buffer')) end
  end,
  jump = function(note)
    for _, count in ipairs({ 1, 3, -2 }) do
      vim.diagnostic.jump({ count = count })
      note(api.nvim_win_get_cursor(0))
    end
  end,
}

local configs = {
  default = {},
  vt = { virtual_text = true },
  vl = { virtual_lines = true },
  sort = { severity_sort = true, virtual_text = true },
  rev = { severity_sort = { reverse = true } },
  sev = { signs = { severity = { min = 2 } }, underline = { severity = 1 }, virtual_text = { severity = 4 } },
}

servers = { server('one'), server('two') }

function _G.run_case(case)
  local source, n, config, action
  source, n, config, action, full = unpack(case)
  vim.diagnostic.reset()
  vim.diagnostic.config({ virtual_text = false, virtual_lines = false, severity_sort = false, signs = true, underline = true })
  vim.diagnostic.config({ virtual_text = false, underline = true }, A)
  vim.diagnostic.config(configs[config])
  if config ~= 'default' then vim.diagnostic.config({ virtual_text = vim.diagnostic.config().virtual_text, underline = vim.diagnostic.config().underline }, A) end
  vim.cmd('silent! %bwipe!')
  local buf = api.nvim_get_current_buf()
  first_buf, events = buf, {}
  if source == 'lsp' then vim.cmd('file /case') end
  local lines = {}
  for i = 1, n + 10 do lines[i] = 'line ' .. i end
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  local result = {}
  publish(source, buf, n, 11)
  result[1] = state(buf)
  actions[action](function(t) vim.list_extend(events, vim.tbl_map(tostring, t)) end, source, buf, n)
  result[2] = state(buf)
  vim.wait(5)
  result[3] = state(buf)
  vim.cmd('redraw!')
  return result
end
"""

LINES = {1, 499, 500, 501, 2000}
CONFIGS = ["default", "vt", "vl", "sort", "rev", "sev"]
ACTIONS = ["none", "del", "ins", "setl", "ins_edit", "hide", "hideshow", "reset", "cfg", "wipe", "set2"]
MORE = ["hidden", "unload", "fewer", "empty", "reset_ns", "cfg_ns", "disable", "handler", "insert", "undo", "soon", "same_line", "float", "jump"]
CASES = [["set", n, c, a, False] for n in sorted(LINES) for c in CONFIGS for a in ACTIONS]
CASES += [["set", n, c, a, False] for n in (1, 501, 1200) for c in ("default", "vt", "sort") for a in MORE]
CASES += [["lsp", n, c, a, False] for n in (1, 501, 1200) for c in ("default", "vt", "vl") for a in ("none", "ins_edit", "hideshow", "wipe", "set2", "hidden", "fewer", "empty", "insert", "float", "handler")]
SHARDS = 2


def draw(binary: Path, cases: list) -> list:
    return compare(binary, (60, 16), SETUP, "return run_case(...)", cases)


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    with ThreadPoolExecutor(SHARDS) as pool:
        parts = pool.map(lambda k: draw(binary, CASES[k::SHARDS]), range(SHARDS))
        bad = [difference for part in parts for difference in part]
    for case, got, _ in bad[:6]:
        print(*case[:4], ":", got if got == DIED else "")
        for _, g, w in draw(binary, [case[:4] + [True]]) if got != DIED else ():
            for when, mine, nvim in zip(("before", "after", "later"), g[0], w[0]):
                pairs = [p for p in zip(mine, nvim) if p[0] != p[1]][:2]
                if mine != nvim:
                    print(f"  {when}: rvim {len(mine)} lines, nvim {len(nvim)}")
                for m, n in pairs:
                    print(f"    rvim {m[:300]}\n    nvim {n[:300]}")
            for number, (m, n) in enumerate(zip(g[1], w[1])):
                if m != n:
                    print(f"  screen row {number}\n    rvim {str(m)[:300]}\n    nvim {str(n)[:300]}")
                    break
    if bad:
        print(f"FAIL: {len(bad)} of {len(CASES)} cases differ from nvim")
        return 1
    print(f"PASS: {len(CASES)} cases equal nvim")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

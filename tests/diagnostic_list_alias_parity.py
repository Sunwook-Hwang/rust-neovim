#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for a list of diagnostics that is changed after vim.diagnostic.set().

nvim keeps the tables of the caller, so a changed, added or removed diagnostic shows in every later
get(), count(), show(), config(), jump(), float, status and quickfix list. rvim also has a native copy
of the values, which must not answer for a changed list. Every change is looked at in every way,
once more after an edit, and after a new list replaced the changed one; also in a buffer that is not
loaded, and in a handler that changes the diagnostics it gets.

usage: diagnostic_list_alias_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

PROBE = r"""
local out = {}
local ns = vim.api.nvim_create_namespace('a')
local ns2 = vim.api.nvim_create_namespace('b')
local buf = vim.api.nvim_get_current_buf()
local function strip(d) local c = vim.deepcopy(d) c._extmark_id = c._extmark_id and 'id' return c end
local function add(...) out[#out+1] = vim.inspect({...}, {newline='',indent=''}) end
local function marks()
  local r = {}
  for name, id in vim.spairs(vim.api.nvim_get_namespaces()) do
    if name:find('diagnostic') then
      for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, id, 0, -1, {details=true})) do
        m[1] = 0 m[4].ns_id = nil r[#r+1] = {name, m}
      end
    end
  end
  -- The handlers run in the order of `pairs()`, which is not the same in every process of nvim.
  table.sort(r, function(a, b) return vim.inspect(a) < vim.inspect(b) end)
  return r
end
local queries = {
  function() return vim.diagnostic.count(0) end,
  function() return vim.diagnostic.count(nil, {severity=2}) end,
  function() return vim.diagnostic.count(0, {lnum=2}) end,
  function() return vim.diagnostic.count(0, {namespace=ns}) end,
  function() return vim.diagnostic.count(0, {enabled=true}) end,
  function() return vim.tbl_map(strip, vim.diagnostic.get(0)) end,
  function() return vim.tbl_map(strip, vim.diagnostic.get(0, {namespace=ns})) end,
  function() return vim.tbl_map(strip, vim.diagnostic.get(nil, {lnum=1})) end,
  function() return vim.tbl_map(strip, vim.diagnostic.get(0, {severity={min=2}})) end,
  function() return vim.tbl_map(strip, vim.diagnostic.get(0, {lnum=0, severity=1})) end,
  function() vim.diagnostic.show() return marks() end,
  function() vim.diagnostic.show(ns, 0) return marks() end,
  function() vim.diagnostic.config({virtual_text={source='if_many'}, underline=true, signs=true}) return marks() end,
  function() vim.diagnostic.config({virtual_lines=true}) local m = marks() vim.diagnostic.config({virtual_lines=false}) return m end,
  function() vim.diagnostic.hide() vim.diagnostic.show(nil, 0) return marks() end,
  function() vim.api.nvim_win_set_cursor(0, {1,0}) local d = vim.diagnostic.get_next() return d and strip(d) or 'none' end,
  function() vim.api.nvim_win_set_cursor(0, {1,0}) local d = vim.diagnostic.jump({count=1}) return {d and strip(d) or 'none', vim.api.nvim_win_get_cursor(0)} end,
  function() return vim.diagnostic.status() end,
  function() vim.diagnostic.setqflist({open=false}) return vim.tbl_map(function(i) return {i.lnum,i.col,i.text,i.type} end, vim.fn.getqflist()) end,
  function() local b, w = vim.diagnostic.open_float({scope='buffer', source=true}) local l = b and vim.api.nvim_buf_get_lines(b,0,-1,false) if w then vim.api.nvim_win_close(w,true) end return l or 'none' end,
  function() vim.diagnostic.enable(false) vim.diagnostic.enable(true) return marks() end,
}
local changes = {
  none = function(t) end,
  message = function(t) t[1].message = 'new' end,
  severity = function(t) t[1].severity = 2 end,
  severity_all = function(t) for _, d in ipairs(t) do d.severity = 4 end end,
  lnum = function(t) t[2].lnum = 0 t[2].end_lnum = 0 end,
  lnum_big = function(t) t[2].lnum = 90 t[2].end_lnum = 95 end,
  col = function(t) t[1].col = 3 t[1].end_col = 4 end,
  source = function(t) t[1].source = 'other' end,
  source_new = function(t) t[2].source = 'third' end,
  code = function(t) t[1].code = 'E5' t[2].code = nil end,
  user = function(t) t[1].user_data = {x=1} t[3].user_data.lsp.code = 77 end,
  tags = function(t) t[3]._tags.unnecessary = true t[1]._tags = {deprecated=true} end,
  extra = function(t) t[1].extra = {1,2} end,
  extra_old = function(t) t[4].plugin = 'q' end,
  extra_gone = function(t) t[4].plugin = nil end,
  add = function(t) t[#t+1] = {lnum=2,col=0,end_lnum=2,end_col=1,message='added',severity=3,bufnr=buf,namespace=ns} end,
  remove = function(t) table.remove(t, 1) end,
  replace = function(t) t[1] = {lnum=1,col=1,end_lnum=1,end_col=2,message='swapped',severity=2,bufnr=buf,namespace=ns} end,
  clear = function(t) for i = #t, 1, -1 do t[i] = nil end end,
  swap = function(t) t[1], t[2] = t[2], t[1] end,
  message_nil = function(t) t[2].source = nil t[2].code = nil end,
  twice = function(t) vim.diagnostic.set(ns2, 0, t) end,
  namespace = function(t) t[1].namespace = ns2 end,
  extmark = function(t) t[1]._extmark_id = nil end,
  item = function(t, i) i.message = 'by item' i.severity = 4 end,
}
for name, change in vim.spairs(changes) do
  for q, query in ipairs(queries) do
    vim.diagnostic.reset()
    vim.diagnostic.config({virtual_text=false, underline=false, signs=false, virtual_lines=false, float={header=''}})
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, {'one two', 'three four', 'five', 'six'})
    vim.diagnostic.set(ns2, 0, {{lnum=3,col=0,message='b1',severity=3,source='B'}})
    local t = {
      {lnum=0,col=0,end_col=3,message='m1',severity=1,source='A'},
      {lnum=1,col=2,message='m2',severity='WARN',source='A',code=12},
      {lnum=2,col=0,end_lnum=2,end_col=2,message='m3',user_data={lsp={code=1}},_tags={deprecated=true}},
      {lnum=2,col=1,message='m4',severity=4,plugin='p',code='c'},
    }
    local item = t[1]
    vim.diagnostic.set(ns, 0, t)
    query()
    change(t, item)
    local ok, r = pcall(query)
    add(name, q, ok, r)
    if q % 3 == 0 then
      -- and once more, and after an edit, and after a new list
      change(t, item)
      vim.api.nvim_buf_set_lines(buf, 0, 0, false, {'top'})
      ok, r = pcall(query) add(name, q, 'edit', ok, r)
      vim.diagnostic.set(ns, 0, {{lnum=0,col=0,message='fresh'}})
      ok, r = pcall(query) add(name, q, 'fresh', ok, r)
    end
  end
end
-- not loaded, a handler that changes what it gets, events
do
  vim.diagnostic.reset()
  local un = vim.fn.bufadd('unloaded.txt')
  local t = {{lnum=0,col=0,message='u'}}
  vim.diagnostic.set(ns, un, t)
  t[1].message = 'changed' t[1].lnum = 1
  add('unloaded', vim.diagnostic.get(un), vim.diagnostic.count(un))
  vim.fn.writefile({'a','b','c'}, 'unloaded.txt')
  add('load', (pcall(vim.fn.bufload, un)))
  add('loaded', vim.tbl_map(strip, vim.diagnostic.get(un)))
  local seen = {}
  vim.diagnostic.handlers['my/h'] = {show=function(_, _, list) for _, d in ipairs(list) do seen[#seen+1]=d.message d.message = d.message..'!' end end}
  t = {{lnum=0,col=0,message='h'}}
  vim.diagnostic.set(ns, 0, t)
  add('handler', seen, t[1].message, vim.tbl_map(strip, vim.diagnostic.get(0)))
  vim.diagnostic.show(ns, 0)
  add('handler2', seen, t[1].message, vim.diagnostic.get(0)[1].message)
  vim.api.nvim_create_autocmd('DiagnosticChanged', {callback=function(a) seen[#seen+1] = a.data.diagnostics[1] and a.data.diagnostics[1].message end})
  vim.diagnostic.set(ns, 0, t) t[1].message = 'z' vim.diagnostic.show(ns,0)
  add('event', seen)
end
vim.fn.writefile(out, vim.env.PROBE_OUT)
vim.cmd('qa!')
"""

# Random lists in three buffers and namespaces and those of an LSP client, random changes of the lists (also
# holes, an item 0, items that are no table) and random queries. One handler at a time: nvim
# calls the handlers in the order of `pairs()`, and one that raises stops the others.
SWEEP = r"""
vim.diagnostic.config({ virtual_text = false, underline = vim.env.HANDLER == 'underline', signs = vim.env.HANDLER == 'signs' })
local seed = tonumber(vim.env.SEED)
local function rand(n) seed = (seed * 48271) % 2147483647 return seed % n + 1 end
local D, api = vim.diagnostic, vim.api
vim.o.swapfile = false
-- The default one raises in a redraw for a diagnostic without a severity.
vim.o.statusline = 'x'
local out = {}
local function show(v) return (vim.inspect(v, { newline = '', indent = '' }):gsub('_extmark_id = %d+', '_extmark_id = X')) end
local bufs, nss, lists = {}, {}, {}
for i = 1, 3 do
  bufs[i] = i == 1 and api.nvim_get_current_buf() or api.nvim_create_buf(true, false)
  api.nvim_buf_set_lines(bufs[i], 0, -1, false, { 'aaa bbb', 'ccc', '', 'ddd eee fff', 'g' })
  nss[i] = api.nvim_create_namespace('n' .. i)
end
api.nvim_buf_set_name(bufs[1], vim.fn.getcwd() .. '/one.txt')
local client = vim.lsp.start({ name = 'x', root_dir = '/', cmd = function()
  return { request = function(m, p, cb) if type(cb) == 'function' then cb(nil, { capabilities = {} }) elseif cb == nil then end return true, 1 end,
    notify = function() return true end, is_closing = function() return false end, terminate = function() end }
end })
vim.wait(200, function() return client and vim.lsp.get_client_by_id(client) and vim.lsp.get_client_by_id(client).initialized end)
local n_id = 0
local function diag()
  n_id = n_id + 1
  local l = rand(6) - 1
  local d = { lnum = l, col = rand(4) - 1, message = 'm' .. n_id, severity = rand(5) }
  if d.severity == 5 then d.severity = nil end
  if rand(2) == 1 then d.end_lnum = l + rand(2) - 1 d.end_col = d.col + rand(3) end
  if rand(3) == 1 then d.source = 's' .. rand(3) end
  if rand(3) == 1 then d.code = rand(9) end
  if rand(4) == 1 then d.user_data = { a = { rand(5) }, n = vim.NIL } end
  if rand(4) == 1 then d._tags = { unnecessary = true } end
  if rand(5) == 1 then d.extra = { rand(5) } end
  if d.end_lnum and d.end_lnum > 4 then d.end_lnum = 4 d.end_col = 1 d.lnum = math.min(d.lnum, 4) end
  return d
end
local function new_list()
  local l, n = {}, rand(6) - 1
  if rand(5) == 1 then for i = n, 1, -1 do l[i] = diag() end else for i = 1, n do l[i] = diag() end end
  return l
end
local muts = {
  function(l) l[#l + 1] = diag() end,
  function(l) table.remove(l, rand(math.max(#l, 1))) end,
  function(l) if l[1] then l[rand(#l)].severity = rand(4) end end,
  function(l) if l[1] then local d = l[rand(#l)] d.lnum = rand(5) - 1 d.end_lnum = d.lnum end end,
  function(l) if l[1] then l[rand(#l)].message = 'changed' .. rand(9) end end,
  function(l) if l[1] then l[rand(#l)].end_lnum = nil end end,
  function(l) if l[2] then l[1], l[2] = l[2], l[1] end end,
  function(l) if l[1] then l[rand(#l)].added = { { rand(9) } } end end,
  function(l) if l[3] then l[2] = nil end end,
  function(l) l[#l + 1 + rand(3)] = diag() end,
  function(l) for i = #l, 1, -1 do l[i] = nil end end,
  function(l) if l[1] then l[rand(#l)].severity = nil end end,
  function(l) if l[1] then l[rand(#l)].user_data = { z = rand(9) } end end,
  function(l) if l[1] then l[rand(#l)].namespace = nss[rand(3)] end end,
  function(l) if rand(4) == 1 then l[1] = 'no table' end end,
  function(l) l[0] = diag() l[0].end_lnum = l[0].lnum l[0].severity = 1 end,
}
local filters = {
  function() return nil end, function() return {} end,
  function() return { lnum = rand(5) - 1 } end,
  function() return { severity = rand(4) } end,
  function() return { severity = { min = rand(4) } } end,
  function() return { severity = { max = 2, min = 'HINT' } } end,
  function() return { severity = { 1, 3 } } end,
  function() return { namespace = nss[rand(3)] } end,
  function() return { namespace = { nss[rand(3)], nss[rand(3)] }, severity = 1 } end,
  function() return { enabled = rand(2) == 1 } end,
  function() return { enabled = true, lnum = 1, severity = { min = 3 } } end,
  function() return { severity = 'bogus' } end,
  function() return { namespace = {} } end,
}
local function call(name, f, ...)
  local r = { pcall(f, ...) }
  if not r[1] then r[2] = 'ERR ' .. tostring(r[2]):gsub('^.-:%d+: ', '') end
  local keys = {}
  if name:find('count') and r[1] then for k in pairs(r[2]) do keys[#keys + 1] = k end end
  out[#out + 1] = name .. ' ' .. show(r) .. show(keys)
end
local fine, why = xpcall(function()
for step = 1, 250 do
  local op = rand(12)
  local b, ns = rand(3), rand(3)
  if op <= 3 then
    lists[#lists + 1] = new_list()
    call('set', D.set, nss[ns], bufs[b], lists[#lists])
  elseif op == 4 and client then
    local items = {}
    for i = 1, rand(4) - 1 do local l = rand(5) - 1 items[i] = { range = { start = { line = l, character = 0 }, ['end'] = { line = l, character = 1 } }, message = 'lsp' .. i, severity = rand(4) } end
    call('lsp', vim.lsp.diagnostic.on_publish_diagnostics, nil, { uri = vim.uri_from_bufnr(bufs[1]), diagnostics = items }, { client_id = client, method = 'textDocument/publishDiagnostics' })
  elseif op == 5 and rand(3) == 1 then call('reset', D.reset, rand(2) == 1 and nss[ns] or nil, rand(3) > 1 and bufs[b] or nil)
  elseif op == 6 and rand(2) == 1 then call('enable', D.enable, rand(2) == 1, { bufnr = bufs[b], ns_id = nss[ns] })
  elseif op == 7 then call('edit', api.nvim_buf_set_lines, bufs[b], 1, 1, false, { 'new' })
  elseif lists[1] then
    local m = rand(#muts)
    -- A change of an item that is no table raises.
    pcall(muts[m], lists[math.max(1, #lists - rand(6) + 1)])
    out[#out + 1] = 'mut ' .. m
  end
  for _ = 1, 4 do
    local bn = ({ bufs[1], bufs[2], bufs[3], 0, false })[rand(5)] or nil
    local fi = rand(#filters)
    local o = filters[fi]()
    call('get ' .. fi, D.get, bn, o)
    call('count ' .. fi, D.count, bn, o and vim.deepcopy(o))
  end
  local fwd = rand(2) == 1 and 1 or -1
  call('next', fwd == 1 and D.get_next or D.get_prev, { pos = { rand(4), 0 } })
  call('qf', D.setqflist, { open = false }) 
  local q = vim.fn.getqflist() for _, i in ipairs(q) do i.user_data = nil end call('qfl', function() return q end)
  call('show', D.show, nss[ns], bufs[b])
  call('status', D.status, bufs[b])
  for _, bb in ipairs(bufs) do local n = 0
    for name, id in vim.spairs(api.nvim_get_namespaces()) do if name:find('underline') or name:find('signs') then
      local ms = api.nvim_buf_get_extmarks(bb, id, 0, -1, { details = true }) for _, x in ipairs(ms) do x[1] = 0 x[4].ns_id = nil end
      local t = vim.tbl_map(show, ms) table.sort(t) out[#out + 1] = 'marks ' .. name .. table.concat(t) end end end
end
end, debug.traceback)
if not fine then out[#out + 1] = 'PROBE ' .. why end
vim.fn.writefile(vim.tbl_map(function(l) return (l:gsub('\n', '\\n')) end, out), vim.env.PROBE_OUT)
vim.cmd('qa!')
"""
SEEDS = range(1, 5)


def run(binary: Path | str, probe_text: str, **extra: str) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="diagnostic-alias-") as home:
        probe, out = Path(home) / "probe.lua", Path(home) / "out"
        probe.write_text(probe_text, encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {probe}", "-c", "cquit"],
            env=editor_env(binary, home, PROBE_OUT=str(out), **extra), cwd=home, capture_output=True, text=True,
            timeout=300,
        )
        if not out.exists():
            raise SystemExit(f"{binary}: no result, exit {result.returncode}\n{result.stderr[-3000:]}")
        return out.read_text(encoding="utf-8").replace(home, "HOME").splitlines()


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    want, got = run(oracle_path(), PROBE), run(binary, PROBE)
    assert len(want) > 800, len(want)
    for handler in ("underline", "signs"):
        for seed in SEEDS:
            extra = {"HANDLER": handler, "SEED": str(seed * 7919 + 1)}
            a, b = run(oracle_path(), SWEEP, **extra), run(binary, SWEEP, **extra)
            assert len(a) > 3000 and "PROBE " not in a[-1], (len(a), a[-1])
            want += a
            got += b
    failed = [(a, b) for a, b in zip(want, got, strict=True) if a != b]
    for a, b in failed[:10]:
        at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), 0)
        print(f"{a[:40]}\n  nvim ..{a[max(0, at - 60):at + 100]}\n  rvim ..{b[max(0, at - 60):at + 100]}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} answers differ")
    print(f"PASS: {len(want)} answers after a change of the caller's list are those of nvim")


if __name__ == "__main__":
    main()

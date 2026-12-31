#!/usr/bin/env python3
"""What Insert mode completion offers, shows and inserts, step by step, and what user code sees of it.

Every way to start a completion (CTRL-N, CTRL-P and the CTRL-X modes) runs with each combination of
'completeopt', and the list, the menu, the text and the cursor are read after every key. Then user code
that ends, restarts or changes a completion while its list is in use: autocommands, 'completefunc',
complete(), complete_add() and an external popup menu. The editor under test is compared with Neovim 0.12.6.
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parent.parent
from _editor_env import editor_env, oracle_path  # noqa: E402

PROBE = r"""
local f, api, o = vim.fn, vim.api, vim.o
local out = {}
local case
local function keys(text) return api.nvim_replace_termcodes(text, true, true, true) end
function _G.Cap(step)
  local info = f.complete_info({ 'mode', 'pum_visible', 'items', 'selected', 'completed', 'preinserted_text' })
  local pum = f.pum_getpos()
  out[#out + 1] = { case, step, info, pum, f.getline(1, '$'), f.getpos('.'), f.mode(1), vim.v.completed_item }
end
local lines = {
  'foobar foo_long Foo fob foobaz', 'other fable foobar word', 'éclair école écran', 'if (foo) return fo',
  '  foobar second line', '', 'last fooz line', 'x',
}
local function run(name, typed, setup)
  case = name
  vim.cmd('silent! bwipeout! 2 3 4')
  vim.cmd('enew!')
  api.nvim_buf_set_lines(0, 0, -1, true, lines)
  vim.cmd('set complete& completeopt& ignorecase& infercase& completefunc& omnifunc& autocomplete&')
  vim.cmd('silent! autocmd! probe')
  f.cursor(8, 1)
  if setup then setup() end
  local steps, all = 0, {}
  for _, key in ipairs(typed) do
    steps = steps + 1
    all[#all + 1] = key .. ('<Cmd>lua Cap(%d)<CR>'):format(steps)
  end
  local ok, err = pcall(api.nvim_feedkeys, keys('S' .. table.concat(all) .. '<Esc>'), 'xt', false)
  Cap(ok and 'end' or tostring(err))
end
f.writefile({ 'fooword', 'forge', 'fable', 'Foreign', 'éclat' }, 'words')
f.writefile({ 'foo food,fodder fool', 'fast quick,rapid fleet' }, 'thes')
f.writefile({ 'foo\twords\t1;"\tf', 'foobar\twords\t2;"\tv', 'forge\twords\t/^forge$/;"\tk\tsignature:(int a)' }, 'tags')
f.writefile({ '#define FOO 1', '#define FOOBAR 2', 'int foo_inc;' }, 'inc.h')
f.writefile({ 'foo in another buffer', 'forest foobar' }, 'fo_file')
vim.cmd('set dictionary=words thesaurus=thes spelllang=en')
local list = {
  { word = 'foo', abbr = 'the foo', menu = 'M', kind = 'k', info = 'long\ninfo', user_data = { a = { 1, 2 } } },
  { word = 'foobar', dup = 1, icase = 1, user_data = 'text' }, { word = 'foobar', dup = 1 }, 'foobar',
  { word = '', abbr = 'empty', empty = 1 }, { word = 'a\nb', abbr = 'two lines' }, { word = '' }, { abbr = 'none' },
  { word = 'FOOd', icase = 1, equal = 1, abbr_hlgroup = 'Error', kind_hlgroup = 'Search' }, 'écran',
}
function _G.Func(findstart, base)
  if findstart == 1 then return 0 end
  return { words = vim.list_extend({ base .. '_base' }, list), refresh = _G.refresh }
end
function _G.Adding(findstart, base)
  if findstart == 1 then return 0 end
  local ret = {}
  for _, item in ipairs(list) do ret[#ret + 1] = f.complete_add(item) end
  ret[#ret + 1] = f.complete_check()
  out[#out + 1] = { case, 'added', ret }
  return {}
end
local ways = {
  { 'n', 'fo', '<C-N>' }, { 'p', 'fo', '<C-P>' }, { 'none', '', '<C-N>' }, { 'accent', 'éc', '<C-N>' },
  { 'line', 'f', '<C-X><C-L>' }, { 'word', 'fo', '<C-X><C-N>' }, { 'back', 'fo', '<C-X><C-P>' },
  { 'dict', 'fo', '<C-X><C-K>' }, { 'thes', 'foo', '<C-X><C-T>' }, { 'tag', 'fo', '<C-X><C-]>' },
  { 'inc', 'fo', '<C-X><C-I>' }, { 'def', 'FO', '<C-X><C-D>' }, { 'file', 'fo', '<C-X><C-F>' },
  { 'vim', 'fu', '<C-X><C-V>' }, { 'func', 'fo', '<C-X><C-U>' }, { 'omni', 'fo', '<C-X><C-O>' },
  { 'reg', 'fo', '<C-X><C-R>' }, { 'spell', 'fooo', '<C-X>s' },
}
local options = {
  'menu,popup', 'menuone,noinsert', 'menuone,noselect', 'menuone,fuzzy', 'menuone,fuzzy,noselect', 'menuone,fuzzy,nosort',
  'menu,longest', 'menuone,longest,fuzzy', 'menuone,preinsert', 'menuone,nearest', 'menuone,fuzzy,noinsert', 'menuone,preview', '',
}
for _, way in ipairs(ways) do
  for _, cot in ipairs(options) do
    run(way[1] .. ':' .. cot, { way[2], way[3], '<C-N>', 'o', '<C-P>', '<BS>', '<C-L>', '<PageDown>', '<C-Y>' }, function()
      o.completeopt = cot
      o.completefunc, o.omnifunc = 'v:lua.Func', 'v:lua.Adding'
      vim.bo.include = ''
      f.setreg('a', 'foo from a register\nfourth')
      if way[1] == 'inc' or way[1] == 'def' then
        vim.bo.include = '^#include'
        api.nvim_buf_set_lines(0, 0, 1, true, { '#include "inc.h"', '#define FOLD 2' })
        f.cursor(9, 1)
      end
    end)
  end
end
for _, cpt in ipairs({ '.', 'w', 'b', 'u', 'k', 'kwords', 'sthes', 't', 'i', 'd', 'f', 'F{x}', 'o', 'Fv:lua.Func', '.^2,k^1,t', '.,w,b,u,t', '' }) do
  for _, cot in ipairs({ 'menuone', 'menuone,fuzzy', 'menuone,longest', 'menuone,nearest' }) do
    run('complete=' .. cpt .. ':' .. cot, { 'fo', '<C-N>', '<C-N>', '<C-P>', 'o', '<C-E>' }, function()
      vim.cmd('silent! badd fo_file')
      o.completeopt = cot
      o.completefunc, o.omnifunc = 'v:lua.Func', 'v:lua.Adding'
      out[#out + 1] = { cpt, pcall(vim.cmd, 'set complete=' .. f.escape(cpt, ' \\')) }
    end)
  end
end
for _, case_opts in ipairs({ 'ignorecase', 'ignorecase infercase', 'ignorecase smartcase' }) do
  run(case_opts, { 'FO', '<C-N>', '<C-N>', 'o', '<C-P>', '<C-Y>' }, function() vim.cmd('set ' .. case_opts) end)
  vim.cmd('set smartcase&')
end
-- User code while the list is in use.
local function event(name, code)
  return function()
    o.completeopt = 'menuone,noselect'
    o.completefunc = 'v:lua.Func'
    api.nvim_create_augroup('probe', {})
    local depth = 0
    api.nvim_create_autocmd(name, { group = 'probe', callback = function()
      if depth > 1 then return end
      depth = depth + 1
      local before = vim.deepcopy(vim.v.event)
      out[#out + 1] = { case, name, before, { pcall(code) }, f.complete_info() }
      depth = depth - 1
    end })
  end
end
local acts = {
  complete = function() f.complete(1, { 'new one', { word = 'newer', user_data = {} } }) end,
  empty = function() f.complete(1, {}) end,
  add = function() return f.complete_add('late') end,
  info = function() return f.complete_info({ 'items', 'matches', 'selected' }) end,
  stop = function() vim.cmd('stopinsert') end,
  keys = function() api.nvim_feedkeys(keys('<C-E>'), 'n', false) end,
  text = function() api.nvim_buf_set_lines(0, 0, 1, true, { 'changed' }) end,
  buffer = function() vim.cmd('new') end,
  wipe = function() vim.cmd('bwipeout!') end,
  fail = function() error('user error') end,
}
for _, name in ipairs({ 'CompleteChanged', 'CompleteDone', 'CompleteDonePre', 'TextChangedP', 'InsertCharPre' }) do
  for act, code in vim.spairs(acts) do
    for _, start in ipairs({ '<C-N>', '<C-X><C-U>' }) do
      run(name .. ':' .. act .. start, { 'fo', start, '<C-N>', 'o', '<C-Y>', 'x' }, event(name, code))
    end
  end
end
for act, code in vim.spairs(acts) do
  for _, when in ipairs({ 0, 1 }) do
    run('func:' .. act .. when, { 'fo', '<C-X><C-U>', '<C-N>', 'o', '<C-Y>' }, function()
      o.completeopt = 'menuone'
      function _G.Hostile(findstart, base)
        if findstart == when then out[#out + 1] = { case, { pcall(code) } } end
        return findstart == 1 and 0 or list
      end
      o.completefunc = 'v:lua.Hostile'
    end)
  end
end
_G.refresh = 'always'
run('refresh', { 'fo', '<C-X><C-U>', 'o', 'b', '<BS>', '<C-N>', 'z' }, function()
  o.completeopt = 'menuone,noinsert'
  o.completefunc = 'v:lua.Func'
end)
_G.refresh = nil
for _, start in ipairs({ -1, 0, 1, 3, 99 }) do
  for _, items in ipairs({ list, {}, { 1, 2.5, { word = 3 } }, { 'a', 'a', 'b' }, { { word = {} } } }) do
    case = 'complete()'
    run('complete():' .. start, { 'fob', ('<Cmd>lua Try(%d)<CR>'):format(start), '<C-N>', '<C-N>', '<C-P>', '<BS>', '<C-Y>' }, function()
      function _G.Try(col) out[#out + 1] = { case, { pcall(f.complete, col, items) } } end
    end)
  end
end
-- The list grows past the room it starts with, while the menu shows it.
local many = {}
for index = 1, 3000 do many[index] = { word = ('item%04d'):format(index), info = ('i'):rep(index % 60), user_data = index } end
run('many', { 'it', '<Cmd>call complete(1, g:many)<CR>', '<C-N>', 'e', 'm0', '2', '<BS>', '<PageDown>', '<C-Y>' }, function()
  vim.g.many = many
end)
-- An external menu, which reads the list and ends the completion while it is shown.
local ns = api.nvim_create_namespace('menu')
for act, code in vim.spairs({ none = function() end, info = acts.info, complete = acts.complete, add = acts.add }) do
  local busy, seen = false, 0
  vim.ui_attach(ns, { ext_popupmenu = true }, function(name, ...)
    if name:sub(1, 9) ~= 'popupmenu' or busy then return end
    busy, seen = true, seen + 1
    local args = { ... }
    if seen < 20 then
      local res = { pcall(code) }
      out[#out + 1] = { 'ext:' .. act, name, args, res[1] }
    end
    busy = false
  end)
  run('ext:' .. act, { 'fo', '<C-N>', '<C-N>', 'o', '<C-Y>' })
  vim.ui_detach(ns)
end
-- The same while the message with the file of a match is shown.
for act, code in vim.spairs({ add = acts.add, complete = acts.complete, info = acts.info }) do
  local busy, seen = false, 0
  vim.ui_attach(ns, { ext_messages = true }, function(name, kind, content)
    if name ~= 'msg_show' or busy or seen > 9 then return end
    busy, seen = true, seen + 1
    out[#out + 1] = { 'msg:' .. act, kind, content, { pcall(code) } }
    busy = false
  end)
  run('msg:' .. act, { 'fo', '<C-X><C-K>', '<C-N>', '<C-N>', '<C-Y>' })
  vim.ui_detach(ns)
end
local file = io.open(vim.env.PROBE_OUT, 'w')
for _, item in ipairs(out) do
  local ok, text = pcall(vim.json.encode, item)
  file:write(ok and text or vim.json.encode(vim.inspect(item)), '\n')
end
file:close()
vim.cmd('qall!')
"""


def answers(editor: Path) -> list:
    with TemporaryDirectory(prefix="completion-list-") as tmp:
        home, work = Path(tmp).resolve() / "home", Path(tmp).resolve() / "work"
        home.mkdir(), work.mkdir()
        probe, out = home / "probe.lua", home / "out"
        probe.write_text(PROBE, encoding="utf-8")
        done = subprocess.run(
            [str(editor), "--clean", "-n", "-i", "NONE", "--headless", "-S", "../home/probe.lua"],
            cwd=work, env=editor_env(editor, home, PROBE_OUT=str(out)), capture_output=True, timeout=600,
            stdin=subprocess.DEVNULL,
        )
        assert out.exists(), f"{editor}: rc {done.returncode} {done.stderr[-2000:]!r}"
        # Error texts name the script, sometimes with only the end of its path.
        text = out.read_bytes().decode("utf-8", "backslashreplace").replace(Path(tmp).name, "TMP")
        return [json.loads(line, strict=False) for line in text.splitlines()]


def main() -> None:
    editor = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    want, got = answers(oracle_path()), answers(editor)
    wrong = [(w, g) for w, g in zip(want, got) if w != g]
    for w, g in wrong[:10]:
        print("nvim:", json.dumps(w, ensure_ascii=False)[:900], "\nrvim:", json.dumps(g, ensure_ascii=False)[:900])
    if wrong or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(wrong)} of {len(want)} answers differ ({len(got)} given)")
    print(f"PASS: completion_match_list_parity ({len(want)} answers)")


if __name__ == "__main__":
    main()

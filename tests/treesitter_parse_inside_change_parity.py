#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""A tree-sitter parse that is asked for in the middle of a change of the text (#833).

`cw` on a closed fold in markdown ended the editor, and nvim 0.12.6 too: `on_bytes` had told the tree another change
than the one that was made, and the highlighter asks for a parse (_on_conceal_line) before the command is at its end.
Random commands change small random texts of the languages that have a parser in the runtime, with 'conceallevel' 0
and 2, with and without the foldexpr of vim.treesitter, folds closed or open, one or two windows. Who parses:
- usual:  the highlighter and the foldexpr,
- asks:   also on_lines, on_bytes, 'statusline', 'indentexpr' and a decoration provider ask the LanguageTree,
- raw:    these parse with a parser and a tree of their own that on_bytes edits, as a plugin does.
Checked for each command and for its undo and redo:
- the editor lives,
- the text is that of nvim, where nvim lives,
- the trees are those of a parse from the start. (Where the library itself gives another tree for a part of the text
  than for the whole, nvim has the same one.)

usage: treesitter_parse_inside_change_parity.py <binary> [cases of each kind] [seed]
"""

import json
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

SCRIPT = r"""
local api, ts = vim.api, vim.treesitter
local first, last, seed, who = tonumber(vim.env.FIRST), tonumber(vim.env.LAST), tonumber(vim.env.SEED), vim.env.WHO
local out = assert(io.open(vim.env.OUT, 'a'))
vim.g._ts_force_sync_parsing = true
vim.o.more, vim.o.report, vim.o.swapfile = false, 9999, false

local state
local function random(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n + 1
end
local function pick(t) return t[random(#t)] end

local LINES = {
  markdown = { 'intro', 'text *a* `b`', '', '# Head', '- one', '- two', '  - three', '> quote', '> > two', '1. x', '```lua',
    'local a = 1', '```', '| a | b |', '|---|---|', '***', 'Title', '===', '    code', '<div>', '</div>', '~~~', '\tx', '' },
  lua = { 'local a = 1', 'if a then', 'end', 'for i = 1, 2 do', 'f(a, "b")', '-- note', '--[[ long', ']]', 'return {', '}',
    'x = [==[ t', ']==]', 'vim.cmd([[ let a = 1 ]])', '', 'function f()', "s = 'q\\' r'" },
  vimdoc = { '*tag*  text', '====================', 'Head ~', '  |link| `code`', '>lua', '  local a = 1', '<', '- item', 'A B',
    '', 'text {arg} <Esc>', '1. one', '>', '  code' },
  c = { 'int f(int a) {', '}', '  return a;', '/* note', ' */', '// line', '#define A \\', '  b', '#if A', '#endif', 'char *s = "a\\n";',
    'if (a) {', '} else {', '', 'struct s { int a; };' },
  vim = { 'let a = 1', 'if a', 'endif', 'function! F() abort', 'endfunction', 'let x =<< trim END', '  body', 'END', '" note',
    'lua << EOF', 'local b = 1', 'EOF', 'echo "a" . b', '  \\ .c', '', 'augroup g' },
  query = { '(a) @b', '; note', '((c) @d', '  (#eq? @d "x"))', '[ "a" "b" ] @k', '(e f: (g))', '', '(h', ')' },
}
local KEYS = { 'cwfoo', 'cwfoo', 'cc', 'c$x', 'cGx', 'cggx', 'c}y', 'ciwz', 'cipx', 'S#', 'C>', 'dd', '2dd', 'dj', 'dk', 'dw', 'de', 'd$',
  'd}', 'd{', 'dG', 'dgg', 'dip', 'D', 'x', 'X', '3x', 'J', '3J', 'gJ', 'yyp', 'yyP', 'ywP', 'yjp', 'ddp', 'ddkP', 'xp', 'p', 'P',
  ']p', '>>', '<<', '>j', '<G', '==', '=G', 'gqq', 'gqG', 'gqip', 'gwj', '~', 'g~~', 'gUj', 'g??', 'rx', 'r\r', '3rx', 'Rab\rcd',
  'gRab', 'ofoo', 'O- x', '2o# y', 'ia\rb', 'I\t', 'A\r', 'a\21', 'a\23', 'a\8\8', 'i\21x', 'vjd', 'v$d', 'vj$d', 'vj$cz', 'vjp',
  'v$p', 'vjU', 'vjJ', 'vjr\r', 'Vjd', 'Vjcx', 'Vj>', 'Vjp', 'VGoJ', '\22jd', '\22j$d', '\22jlcx', '\22jlIab', '\22j$Aab', '\22jlr\r',
  '\22jy$p', '\22j>', 'g\1', '\1', 'qqddq@q', 'qqA!\27jq@q', 'dw.', 'ddu', 'ddu\18', 'zjdd', 'zkcwq' }
local COMMANDS = { 's/a/b/', '%s/a/xy/g', '%s/$/;/', '%s/\\n//', '%s/\\n/,/', '%s/ /\\r/g', '%s/^/> /', '%s/^/\\r/', '%s/e\\n/Z/',
  '1,2s/.*/#/', 'm0', 'm$', '1,2m$', 't.', '%t$', 'd', '%d', '2,$d', 'sort', 'sort!', 'sort u', '%uniq', '%uniq!', 'g/a/d', 'v/a/d',
  'g/./m0', 'g/a/t.', 'g/a/norm! dd', 'g/o/j', 'j', '%j', '%j!', '>', '<', '%>', 'retab! 3', '%left 2', '%norm! A x', '%norm! 0dw', '%norm! cwx',
  "put ='a'", "0put =['- x','']", 'a|z|.', '1,2!cat', '%!cat', "call setline(1, ['# p', 'q'])", "call append('$', '```')",
  "call append(0, ['> n', ''])", "call deletebufline('%', 1, 2)", 'call nvim_buf_set_text(0, 0, 0, 0, 0, ["a", "- b"])',
  'call nvim_buf_set_lines(0, 0, 1, v:false, [])', 'call nvim_buf_set_lines(0, 0, -1, v:false, ["# all", "- new"])',
  'call nvim_put(["a", "b"], "c", v:true, v:true)', 'call nvim_put(["a", "b"], "b", v:true, v:true)',
  'call nvim_put(["a", "b"], "l", v:false, v:true)', 'undo', 'redo' }

local function dump(trees)
  local texts = {}
  for _, t in ipairs(trees) do
    local lang, tree = t[1], t[2]
    local parts = { lang }
    local function walk(node, field)
      local a, b, c, d = node:range()
      parts[#parts + 1] = ('%s%s%s[%d,%d,%d,%d'):format(field or '', node:type(), node:missing() and '!' or '', a, b, c, d)
      for child, name in node:iter_children() do walk(child, name) end
      parts[#parts + 1] = ']'
    end
    walk(tree:root())
    texts[#texts + 1] = table.concat(parts, ' ')
  end
  table.sort(texts)
  return table.concat(texts, '\n')
end
local function all_trees(parser)
  parser:parse(true)
  local trees = {}
  parser:for_each_tree(function(tree, ltree) trees[#trees + 1] = { ltree:lang(), tree } end)
  return trees
end

local ask = function() end
_G.ask = function() pcall(ask) return '' end
_G.indent = function() pcall(ask) return 2 end
local ns = api.nvim_create_namespace('ask')

for n = first, last do
  state = seed * 10007 + n * 7919
  for _ = 1, 3 do random(2) end
  local lang = random(2) == 1 and 'markdown' or pick({ 'lua', 'vimdoc', 'c', 'vim', 'query' })
  vim.cmd('enew!')
  local buf = api.nvim_get_current_buf()
  vim.o.columns, vim.o.lines = 60, 24
  local text = {}
  for i = 1, random(9) do text[i] = pick(LINES[lang]) end
  local conceal, folds, closed, two = 2 * (random(2) - 1), random(3) > 1, random(3) > 1, random(3) == 1
  if n <= 8 then -- the text of #833
    lang, text, folds, closed = 'markdown', { 'intro', 'text', '', '# Head', '- one', '- two' }, true, true
    conceal, two = n % 2 * 2, n % 4 > 1
  end
  api.nvim_buf_set_lines(buf, 0, -1, false, text)
  ts.start(buf, lang)
  local parser = ts.get_parser(buf, lang)
  vim.wo.conceallevel = conceal
  if folds then vim.cmd('setl fdm=expr fde=v:lua.vim.treesitter.foldexpr() fdl=' .. (closed and 0 or 9)) end
  local option = random(4) == 1
      and pick({ 'setl ai', 'setl sw=2 et', 'setl tw=12', 'setl tw=12 fo+=a', 'setl ve=all', 'setl noeol nofixeol' })
    or ''
  vim.cmd(option)
  if two then vim.cmd('split') end
  local own, tree
  if who ~= 'usual' then
    if who == 'raw' then
      own = vim._create_ts_parser(lang)
      tree = own:parse(nil, buf, true, nil)
      ask = function() tree = own:parse(tree, buf, true, nil) end
    else
      local asked = 0
      ask = function()
        asked = asked + 1 -- not random(): two editors do not ask equally often
        parser:parse(asked % 2 == 1)
      end
    end
    api.nvim_buf_attach(buf, false, {
      on_lines = function() pcall(ask) end,
      on_bytes = function(_, _, _, sr, sc, sb, orow, oc, ob, nr, nc, nb)
        if own then
          tree = tree:edit(sb, sb + ob, sb + nb, sr, sc, sr + orow, orow == 0 and sc + oc or oc, sr + nr, nr == 0 and sc + nc or nc)
        end
        if n % 3 == 0 then pcall(ask) end
      end,
    })
    api.nvim_set_decoration_provider(ns, { _on_conceal_line = function() pcall(ask) end, on_win = function() pcall(ask) end })
    vim.wo.statusline = '%{v:lua.ask()}'
    vim.bo.indentexpr = 'v:lua.indent()'
  end
  vim.cmd('redraw')
  local steps, result = {}, {}
  for _ = 1, 2 do
    api.nvim_win_set_cursor(0, { random(api.nvim_buf_line_count(buf)), random(4) - 1 })
    vim.fn.setreg('"', pick({ 'zz', '- q\n', 'm\nn' }))
    vim.bo.undolevels = vim.bo.undolevels
    local step = n <= 8 and 'cwfoo' or random(5) < 4 and pick(KEYS) or ':' .. pick(COMMANDS)
    if #steps == 0 or n > 8 then steps[#steps + 1] = step end
    out:write(vim.json.encode({ case = n, lang = lang, option = option, text = text, steps = steps, conceal = conceal, folds = folds, closed = closed, two = two }), '\n')
    out:flush()
    for _, run in ipairs({ step, ':undo', ':redo' }) do
      if run:sub(1, 1) == ':' then
        pcall(vim.cmd, 'silent! ' .. run:sub(2))
      else
        pcall(api.nvim_feedkeys, run .. '\27', 'tx', false)
      end
      pcall(vim.cmd, 'redraw')
      result[#result + 1] = { api.nvim_buf_get_lines(buf, 0, -1, false) }
      local fresh = ts.languagetree.new(buf, lang)
      local now = own and dump({ { lang, (own:parse(tree, buf, true, nil)) } }) or dump(all_trees(parser))
      local whole = own and dump({ { lang, (vim._create_ts_parser(lang):parse(nil, buf, true, nil)) } }) or dump(all_trees(fresh))
      fresh:destroy()
      result[#result][2] = now == whole
      result[#result][3] = vim.fn.sha256(now)
    end
  end
  ask = function() end
  out:write(vim.json.encode({ case = n, result = result }), '\n')
  out:flush()
  vim.cmd('silent! only!')
end
out:close()
"""

MEMORY_KB = 1_000_000


def run(binary, who, first, last, seed):
    """The answers by the number of the case, and the cases in which the editor ended."""
    answers, asked, dead = {}, {}, {}
    while first <= last:
        with tempfile.TemporaryDirectory(prefix="ts-inside-") as home:
            script, out = Path(home) / "s.lua", Path(home) / "out"
            script.write_text(SCRIPT)
            out.touch()
            names = {"FIRST": first, "LAST": last, "SEED": seed, "WHO": who, "OUT": out}
            env = editor_env(binary, home, **{name: str(value) for name, value in names.items()})
            command = [binary, "--clean", "-i", "NONE", "--headless", "-c", f"luafile {script}", "-c", "qa!"]
            editor = subprocess.Popen(
                command, env=env, cwd=home, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
            )
            size, stopped = -1, None
            quiet = time.monotonic()
            while stopped is None:
                try:
                    message = editor.communicate(timeout=0.2)[0].decode(errors="replace")[-600:]
                    break
                except subprocess.TimeoutExpired:
                    pass
                if out.stat().st_size != size:
                    size, quiet = out.stat().st_size, time.monotonic()
                rss = subprocess.run(["ps", "-o", "rss=", "-p", str(editor.pid)], capture_output=True, text=True)
                if time.monotonic() - quiet > 60:
                    stopped = "hangs"
                elif int(rss.stdout.strip() or 0) > MEMORY_KB:
                    stopped = "too much memory"
            if stopped:
                editor.kill()
                editor.wait()
                message = stopped
            rows = [json.loads(line) for line in out.read_text().splitlines()]
        for row in rows:
            (answers if "result" in row else asked)[row["case"]] = row
        if last in answers:
            break
        failed = max((row["case"] for row in rows), default=first)
        dead[failed] = f"exit {editor.returncode} {message}"
        first = failed + 1
    return answers, asked, dead


def main():
    binary = str(Path(sys.argv[1]).resolve())
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 240
    seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    nvim = pinned_nvim()
    part = 60
    jobs = [
        (who, first, min(first + part - 1, count)) for who in ("usual", "asks", "raw") for first in range(1, count + 1, part)
    ]
    failures, compared, ended, steps = [], 0, 0, 0
    with ThreadPoolExecutor(2) as pool:
        ours = [pool.submit(run, binary, *job, seed) for job in jobs]
        theirs = [pool.submit(run, nvim, *job, seed) for job in jobs]
        for (who, first, last), one, other in zip(jobs, ours, theirs):
            answers, asked, dead = one.result()
            expected, _, dead_nvim = other.result()
            ended += len(dead_nvim)
            failures += [f"{who}: the editor ended: {why}: {json.dumps(asked.get(n))}" for n, why in dead.items()]
            for n, answer in answers.items():
                reference = expected.get(n, {}).get("result")
                compared += reference is not None
                for i, (text, is_whole, tree) in enumerate(answer["result"]):
                    steps += 1
                    where = f"{who}: after change {i // 3 + 1}{['', ' undo', ' redo'][i % 3]}: {json.dumps(asked[n])}"
                    if reference and text != reference[i][0]:
                        failures.append(f"another text {text}, nvim {reference[i][0]}: {where}")
                    if not is_whole and not (reference and tree == reference[i][2] and text == reference[i][0]):
                        failures.append(f"another tree than that of the whole text {text}: {where}")
    for failure in failures[:20]:
        print("FAIL", failure[:900])
    print(f"{3 * count} cases, {steps} texts, {compared} cases compared with nvim, which ended in {ended}; {len(failures)} wrong")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())

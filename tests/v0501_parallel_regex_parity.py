#!/usr/bin/env python3
"""Regular expressions that all CPUs match in a snapshot (search/ahead.rs) against nvim 0.12.6.

Each case runs `/`, `?`, `:g`, `:v`, `:s` with its flags, `:vimgrep` and searchcount() over so many lines
that the matches are found ahead, in rvim with four threads and with one. All give what nvim gives:
positions, text, counts, messages and errors. The texts have matches over the borders of the pieces of
work: every line has the same chance to be one."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession, interrupt_ms

PROBE = r"""
local api, fn = vim.api, vim.fn
vim.o.swapfile = false
vim.o.undolevels = -1
vim.o.shortmess = 'filnxtToOCF'
vim.o.more = false
local N = 12000

-- Words, numbers, letters of more bytes, combining marks, empty lines and long ones.
local function text_line(i)
  local kind = i % 11
  if kind == 0 then return '' end
  if kind == 1 then return ('item %d: value=%d; next=%d'):format(i, i * 7 % 1000, i % 13) end
  if kind == 2 then return ('한글 %d ÄÖÜ äöü ßſ K%d e\204\129e'):format(i % 100, i % 7) end
  if kind == 3 then return ('abab%sabab cd%dcd'):format(('ab'):rep(i % 5), i % 3) end
  if kind == 4 then return '\tif (x_' .. i % 50 .. ' == y) { return foo(bar, "baz"); }' end
  if kind == 5 then return 'end of block ' .. i % 4 end
  if kind == 6 then return 'begin block ' .. i % 4 end
  if kind == 7 then return ('x'):rep(i % 40) .. 'Foo foo FOO fOo' end
  if kind == 8 and i % 88 == 8 then return ('lorem Ipsum dolor%d '):format(i % 9):rep(15) end
  if kind == 9 then return '  trailing blanks ' .. i .. '   ' end
  return ('%d-%02d-%02d %s'):format(1990 + i % 40, i % 12 + 1, i % 28 + 1, i % 2 == 0 and 'done' or 'open')
end
local lines = {}
for i = 1, N do lines[i] = text_line(i) end
lines[8500] = 'the only place: UNIQUE-8500!'
lines[11990] = 'near the end: UNIQUE-11990!'

-- What a long result is, short; the keys of a dictionary have no order of their own.
local function digest(value)
  local text = type(value) == 'string' and value or vim.json.encode(value, { sort_keys = true })
  return #text < 300 and text or (#text .. ':' .. fn.sha256(text))
end
local results = {}
local function note(name, value) results[#results + 1] = { name, digest(value) } end
local function reset()
  vim.cmd('silent %d _')
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  api.nvim_win_set_cursor(0, { 1, 0 })
end
-- The messages and the error of a command, and where it leaves the cursor.
local function run(command)
  vim.cmd('messages clear')
  local ok, output = pcall(api.nvim_exec2, command, { output = true })
  return { ok, ok and output.output or output, fn.execute('messages'), api.nvim_win_get_cursor(0) }
end
local function text() return api.nvim_buf_get_lines(0, 0, -1, false) end

local file = 'sample.txt'
fn.writefile(lines, file)

local function all_commands(name, pattern)
  reset()
  if pattern ~= '' then fn.setreg('/', pattern) end
  local places = {}
  for _, start in ipairs({ { 1, 0 }, { 8500, 5 }, { N, 0 } }) do
    for _, flags in ipairs({ '', 'b', 'bW', 'cW', 'e', 'be', 'pz' }) do
      api.nvim_win_set_cursor(0, start)
      places[#places + 1] = { pcall(fn.search, pattern, flags) }
      places[#places + 1] = api.nvim_win_get_cursor(0)
    end
    for _, stop in ipairs({ 6000, 8500 }) do
      api.nvim_win_set_cursor(0, start)
      places[#places + 1] = { pcall(fn.searchpos, pattern, 'W', stop) }
      places[#places + 1] = { pcall(fn.searchpos, pattern, 'bW', stop) }
    end
    api.nvim_win_set_cursor(0, start)
    for _, keys in ipairs({ '3n', '2N', 'gn\27', 'n' }) do
      places[#places + 1] = run('silent! normal! ' .. keys)
    end
  end
  note(name .. ' search', places)
  local counts = {}
  for _, maxcount in ipairs({ 0, 99, 1000 }) do
    for _, line in ipairs({ 1, 7500 }) do
      api.nvim_win_set_cursor(0, { line, 0 })
      counts[#counts + 1] = { pcall(fn.searchcount, { recompute = 1, maxcount = maxcount, timeout = 0 }) }
    end
  end
  note(name .. ' count', counts)
  local delimited = pattern:gsub('/', '\\/')
  _G.seen = {}
  note(name .. ' global', run('g/' .. delimited .. '/lua seen[#seen + 1] = vim.fn.line(".")'))
  note(name .. ' global lines', _G.seen)
  _G.seen = {}
  note(name .. ' vglobal', run('300,10000v/' .. delimited .. '/lua seen[#seen + 1] = vim.fn.line(".")'))
  note(name .. ' vglobal lines', _G.seen)
  for _, command in ipairs({
    's/%s/<&>/', 's/%s/[\\0|\\1]/g', 's/%s//gn', 's/%s/\\r/g', 's/%s/\\=submatch(0) .. line(".")/g', 's/%s//ge',
  }) do
    reset()
    note(name .. ' ' .. command, run('%' .. command:gsub('%%s', function() return delimited end)))
    note(name .. ' ' .. command .. ' text', text())
  end
  reset()
  note(name .. ' part', { run('500,10500s/' .. delimited .. '/_/g'), text() })
  for _, flags in ipairs({ 'j', 'gj' }) do
    note(name .. ' vimgrep ' .. flags, run('silent vimgrep /' .. delimited .. '/' .. flags .. ' ' .. file))
    local list = {}
    for i, item in ipairs(fn.getqflist()) do
      list[i] = { item.lnum, item.col, item.end_lnum, item.end_col, item.text }
    end
    note(name .. ' vimgrep list ' .. flags, list)
  end
  note(name .. ' vimgrep some', run('silent 5vimgrep /' .. delimited .. '/gj ' .. file))
end

local patterns = {
  ['words'] = [[\<\w\+\>]],
  ['one place'] = [[UNIQUE-\d\+!]],
  ['no place'] = [[\d\{7,}x]],
  ['back reference'] = [[\(\a\+\)\1]],
  ['groups'] = [[\(\d\+\)-\(\d\d\)-\(\d\d\)]],
  ['two lines'] = [[block \d\nend\|\d\n\s*trail]],
  ['three lines'] = [[done\_.\{-}\n\zs.\{-}\ze\n]],
  ['line ends'] = [[\s\+$]],
  ['empty matches'] = [[x*]],
  ['starts'] = [[^\s*]],
  ['ends'] = [[$]],
  ['look behind'] = [[\(foo\)\@<=(\w\+]],
  ['look behind lines'] = [[\(done\n\)\@20<=\w\+]],
  ['not behind'] = [[\(value\)\@<!=\d]],
  ['ahead'] = [[foo\ze(]],
  ['moved start'] = [[value=\zs\d\+]],
  ['branches'] = [[return\|begin\|ÄÖ]],
  ['and'] = [[.*foo\&.*bar]],
  ['class'] = [=[[[:upper:]]\{2,}\|[가-힣]\+]=],
  ['composing'] = [[e\Ze]],
  ['identifiers'] = [[\i\+(\f\+]],
  ['line number'] = [[\%>16990l\%<17010l\d]],
  ['first line'] = [[\%^\_.\{-}item]],
  ['last line'] = [[\_.\{-}\%$\&near.*]],
  ['column'] = [[\%5c.]],
  ['virtual column'] = [[\%9v\S]],
  ['cursor'] = [[\%#.]],
  ['optional'] = [[do\%[ne]\>]],
  ['many'] = [[\(ab\)\{3,5}]],
  ['few'] = [[a.\{-1,}b]],
  ['any newline'] = [[4\_s\+item]],
  ['bad'] = [[\(open]],
}
for _, name in ipairs(vim.tbl_keys(patterns)) do patterns[#patterns + 1] = name end
table.sort(patterns)
local chosen = (vim.env.CASES or '') ~= '' and vim.split(vim.env.CASES, ',') or nil
for _, name in ipairs(patterns) do
  for _, engine in ipairs({ 1, 2 }) do
    if not chosen or vim.tbl_contains(chosen, name) then
      vim.o.regexpengine = engine
      all_commands(name .. ' re=' .. engine, patterns[name])
    end
  end
end
vim.o.regexpengine = 0

if not chosen or vim.tbl_contains(chosen, 'options') then
  for _, setup in ipairs({
    { 'ignorecase', 'set ignorecase', [[foo\d*\s]] },
    { 'smartcase', 'set ignorecase smartcase', [[Foo\s]] },
    { 'smartcase low', 'set ignorecase smartcase', [[foo\s]] },
    { 'case folding', 'set ignorecase re=1', [[ä\S\S\s\+SS\=]] },
    { 'case folding nfa', 'set ignorecase re=2', [[ä\S\S\s\|k\d]] },
    { 'nomagic', 'set nomagic', [[f\.\*(\w\+]] },
    { 'very magic', 'set magic', [[\v(\d+)[-:].*(open|value)]] },
    { 'cpo c', 'set cpo+=c', [[abab]] },
    { 'no cpo c', 'set cpo-=c', [[abab]] },
    { 'cpo l', 'set cpo+=l', '[\\t(]\\S' },
    { 'keywords', 'set iskeyword=a-z,=', [[\<\k\+\>]] },
    { 'less memory', 'set maxmempattern=1 re=1', [[\(\w\|\s\)*x]] },
    { 'less memory nfa', 'set maxmempattern=1 re=2', [[\(\w\|\s\)\{1,4}x\d]] },
  }) do
    vim.cmd(setup[2])
    all_commands(setup[1], setup[3])
    vim.cmd('set ignorecase& smartcase& magic& cpo& iskeyword& maxmempattern& regexpengine&')
  end
  fn.setreg('/', [[\d\+]])
  api.nvim_win_set_cursor(0, { 3, 0 })
  all_commands('last pattern', '')
  reset()
  vim.cmd('normal! 4500GV8750G\27')
  all_commands('visual', [[\%V\d\+]])
  reset()
  vim.cmd('8500mark a')
  all_commands('mark', [[\%>'a\d\+]])
  reset()
  note('substitute last string', { run([[%s/\d\+/~x/g]]), text() })
  reset()
  note('expression in pattern', { run([[%s/\(\a\)\(\d\)/\=submatch(2) .. submatch(1)/g]]), text() })
end

-- The text changes while the command goes through it.
if not chosen or vim.tbl_contains(chosen, 'changes') then
  -- An option that the pattern asks for: the text itself is locked meanwhile.
  reset()
  _G.replaced = 0
  _G.replacement = function()
    replaced = replaced + 1
    return 'n' .. replaced
  end
  local is_done = false
  api.nvim_buf_attach(0, false, {
    on_bytes = function(_, _, _, row)
      if row % 700 == 1 then vim.bo.iskeyword = row % 1400 == 1 and '@,48-57' or '@,45' end
      return is_done
    end,
  })
  note('option changed', { run([[%s/\<\k*[0-9-]\k*\>/\=v:lua.replacement()/g]]), text(), replaced })
  is_done = true
  vim.cmd('1s/^/x/')
  vim.bo.iskeyword = '@,48-57,_,192-255'
  -- The expression of search() may change all there is.
  for _, change in ipairs({
    function(line) fn.setline(line + 30, 'put 77-88 here') end,
    function(line) fn.append(line + 40, 'new 99-11') end,
    function(line) fn.deletebufline('%', line + 25) end,
    function(line) fn.setline(math.max(line - 3, 1), 'above 1-1') end,
    function(line) vim.o.ignorecase = line % 2 == 0 end,
  }) do
    reset()
    local seen = {}
    local function skip()
      local line = fn.line('.')
      seen[#seen + 1] = line
      if #seen % 50 == 0 then change(line) end
      return line < 9000
    end
    local found = fn.search([[\d\+-\d\+\|NEW\|DONE$]], 'W', 0, 0, skip)
    note('changed by search()', { found, seen, text() })
    vim.o.ignorecase = false
  end
  -- An autocommand that is run by the first change.
  reset()
  fn.writefile(lines, file)
  vim.cmd('silent edit! ' .. file)
  vim.bo.readonly = true
  api.nvim_create_autocmd('FileChangedRO', { callback = function() fn.setline(4500, 'put 1 here 2') end })
  note('changed by FileChangedRO', { run([[%s/\d\+$/<&>/g]]), text() })
  vim.cmd('silent enew!')
  -- The command of `:g` changes what comes later, which is marked already.
  reset()
  note('global deletes', { run([[g/\d\+$/s/\d/#/|+1delete]]), text() })
  reset()
  note('global joins', { run([[g/block \d$/join]]), text() })
end

-- Limits: nothing is found when the time is over, and all of it when there is enough.
if not chosen or vim.tbl_contains(chosen, 'limits') then
  reset()
  note('search timeout', fn.search([[UNIQUE-\d\+! *$]], 'W', 0, 10000))
  api.nvim_win_set_cursor(0, { 1, 0 })
  note('search skip', fn.search([[\d\+-\d\+-]], 'W', 0, 0, function() return fn.line('.') < 7500 end))
  api.nvim_win_set_cursor(0, { 1, 0 })
  note('search pair', fn.searchpair([[\d\{7}]], '', [[^end.* 3$]], 'W', 'line(".") < 4500'))
  note('matchbufline', #fn.matchbufline('%', [[\d\+]], 1, '$'))
  note('many in one line', (function()
    api.nvim_buf_set_lines(0, 0, -1, false, { ('ab '):rep(60000), 'ab', ('a'):rep(3000) .. '\t' })
    local all = { run([[%s/\w\+/<&>/gn]]), run([[%s/\a\>/X/g]]), run([[%s/\(a*\)*\t/T/]]) }
    all[#all + 1] = text()
    return all
  end)())
end

fn.writefile({ vim.json.encode(results) }, vim.env.RESULT)
vim.cmd('qa!')
"""


def run(binary: Path, cases: str, threads: int | None) -> list[list[str]]:
    with tempfile.TemporaryDirectory() as name:
        directory = Path(name).resolve()
        script, result = directory / "probe.lua", directory / "result.json"
        script.write_text(PROBE, encoding="utf-8")
        extra = {"RESULT": str(result), "CASES": cases, "TMPDIR": str(directory)}
        if threads:
            extra["RVIM_SEARCH_THREADS"] = str(threads)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-i", "NONE", "-n", "-c", f"luafile {script}", "-c", "cquit"],
            env=editor_env(binary, home=directory, **extra),
            cwd=directory,
            capture_output=True,
            text=True,
            timeout=900,
        )
        if not result.exists():
            raise SystemExit(f"{binary}: no result (rc={done.returncode}):\n{done.stderr[-3000:]}")
        return json.loads(result.read_text(encoding="utf-8"))


# It takes many seconds: at each place the pattern looks at all that is before it.
SLOW = r"\%#={}\(nothing.*\)\@<=[a-z_]\{{3}}"
INTERRUPTED = ("%s/{}/y/", "g/{}/let g:x = 1", "call search('{}', 'w')", "vimgrep /{}/gj sample.txt",
               "call setreg('/', '{}') | let g:counted = searchcount(#{{timeout: 0, maxcount: 0}})")


def interrupted(binary: Path) -> list[str]:
    """The commands that CTRL-C does not end at once, or that change something before it does."""
    bad = []
    with tempfile.TemporaryDirectory() as name:
        env = editor_env(binary, home=Path(name).resolve(), RVIM_SEARCH_THREADS="4")
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], env)
        try:
            editor.attach_ui(80, 24, {})
            editor.request("nvim_set_current_dir", [name])
            lines = "map(range(1, 40000), {i -> repeat('some_words', i % 1300 ? 6 : 300) .. ' ' .. i})"
            editor.request("nvim_command", [f"call writefile({lines}, 'sample.txt') | edit sample.txt"], 30.0)
            unchanged = editor.request("nvim_eval", ["b:changedtick"])
            for pattern in (SLOW.format(1), SLOW.format(2)):
                for command in INTERRUPTED:
                    command = "silent! " + command.format(pattern)
                    waited = interrupt_ms(editor, command)
                    changed = editor.request("nvim_eval", ["b:changedtick"])
                    if waited > 1500 or changed != unchanged:
                        bad.append(f"{command}: {waited:.0f} ms, changedtick {changed}")
        finally:
            editor.close()
    return bad


def main() -> int:
    oracle = oracle_path()
    if oracle is None:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    candidate = Path(sys.argv[1]).resolve()
    cases = ",".join(sys.argv[2:])
    with ThreadPoolExecutor(3) as pool:
        oracle_run = pool.submit(run, Path(oracle), cases, None)
        runs = {threads: pool.submit(run, candidate, cases, threads) for threads in (4, 1)}
    wanted = oracle_run.result()
    failures = 0
    for threads, done in runs.items():
        found = done.result()
        assert len(found) == len(wanted), (len(found), len(wanted))
        for (name, expected), (same_name, actual) in zip(wanted, found, strict=True):
            assert name == same_name, (name, same_name)
            if actual != expected:
                failures += 1
                print(f"FAIL threads={threads} {name}\n  nvim {expected[:400]}\n  rvim {actual[:400]}")
    if not cases:
        slow = interrupted(candidate)
        failures += len(slow)
        print(*(f"FAIL CTRL-C {command}" for command in slow), sep="\n")
    print(f"{len(wanted)} results, {failures} differences")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())

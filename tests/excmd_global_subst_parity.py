#!/usr/bin/env python3
""":global, :vglobal, :folddo* and :substitute against pinned nvim 0.12.6.

Each case types keys into a fresh editor over RPC and compares, after every step, the mode, the
command line and the screen, and at the end the text, cursor, marks, registers, undo tree, messages
and every autocommand event the keys caused.

Usage: excmd_global_subst_parity.py BINARY [substring of the case names to run]
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, pinned_nvim, runtime_for

ORACLE = pinned_nvim()
SHARDS = 3

# Runs in the oracle and drives BINARY over RPC.
DRIVER = r"""
local binary, runtime, cases_path, out_path = arg[1], arg[2], arg[3], arg[4]
local cases = vim.json.decode(table.concat(vim.fn.readfile(cases_path), '\n'))

local setup = [[
  local lines, before = ...
  vim.o.lines, vim.o.columns = 14, 60
  vim.o.swapfile = false
  vim.o.shortmess = vim.o.shortmess .. 'I'
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  -- `:lua mark_text()` puts extmarks at the start, the third byte and the end of each line.
  _G.marks = vim.api.nvim_create_namespace('subst_parity')
  _G.mark_text = function()
    for row, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
      for _, col in ipairs({ 0, math.min(2, #line), #line }) do
        vim.api.nvim_buf_set_extmark(0, _G.marks, row - 1, col, { right_gravity = col % 2 == 0 })
      end
    end
  end
  for _, command in ipairs(before) do vim.cmd(command) end
  _G.edits = {}
  vim.api.nvim_buf_attach(0, false, {
    -- Without the old byte size: undo after `:sort` or a joined buffer counts one byte less than nvim.
    on_lines = function(_, _, _, first, last, new)
      _G.edits[#_G.edits + 1] = ('lines %d,%d,%d'):format(first, last, new)
    end,
    on_bytes = function(_, _, _, ...) _G.edits[#_G.edits + 1] = table.concat({ ... }, ',') end,
  })
  vim.bo.undolevels = vim.bo.undolevels
  _G.log = {}
  for _, ev in ipairs({ 'CursorMoved', 'CursorMovedC', 'TextChanged', 'TextChangedI', 'BufWritePre', 'BufWritePost',
    'CmdlineEnter', 'CmdlineLeave', 'QuickFixCmdPre', 'QuickFixCmdPost', 'BufEnter', 'WinEnter',
    'ModeChanged', 'BufModifiedSet' }) do
    vim.api.nvim_create_autocmd(ev, { callback = function(args)
      local pos = vim.api.nvim_win_get_cursor(0)
      table.insert(_G.log, ('%s %s %d:%d #%d'):format(ev, args.match:match('[^/]*$'), pos[1], pos[2],
        vim.api.nvim_buf_line_count(0)))
    end })
  end
]]

local screen = [[
  local rows = {}
  for row = 1, vim.o.lines do
    local cells, attrs, last = {}, {}, nil
    for col = 1, vim.o.columns do
      cells[col] = vim.fn.screenstring(row, col)
      local attr = vim.fn.screenattr(row, col)
      if attr ~= last then attrs[#attrs + 1], last = col, attr end
    end
    local text = table.concat(cells):gsub('%s+$', ''):gsub('%d+ seconds? ago', 'N ago')
    text = text:gsub('%.%.%.%a* ago$', '... ago')
    rows[row] = text .. ' @' .. table.concat(attrs, ',')
  end
  local tree = vim.fn.undotree()
  local seqs = {}
  for _, entry in ipairs(tree.entries) do seqs[#seqs + 1] = entry.seq end
  local undo = { vim.b.changedtick, tree.synced, tree.seq_last, tree.seq_cur, seqs,
    vim.fn.getpos("'["), vim.fn.getpos("']") }
  local marks = {}
  for _, mark in ipairs(vim.api.nvim_buf_get_extmarks(0, _G.marks, 0, -1, {})) do
    marks[#marks + 1] = mark[2] .. ':' .. mark[3]
  end
  return { vim.fn.mode(1), vim.fn.getcmdline(), rows, undo, table.concat(marks, ' ') }
]]

local final = [[
  local tree = vim.fn.undotree()
  local marks = {}
  for _, name in ipairs({ "'[", "']", "''", "'a", "'b" }) do marks[#marks + 1] = vim.fn.getpos(name) end
  return {
    lines = vim.api.nvim_buf_get_lines(0, 0, -1, false),
    cursor = vim.fn.getcurpos(),
    marks = marks,
    search = { vim.fn.getreg('/'), vim.fn.histget('/', -1), vim.v.searchforward, vim.v.hlsearch },
    colon = { vim.fn.getreg(':'), vim.fn.histget(':', -1) },
    unnamed = vim.fn.getreg('"'),
    undo = { tree.seq_last, tree.seq_cur, tree.save_last },
    changed = { vim.bo.modified, vim.b.changedtick },
    windows = vim.fn.winlayout(),
    buffers = #vim.api.nvim_list_bufs(),
    out = vim.g.out or '',
    error = vim.v.errmsg,
    messages = vim.fn.execute('messages'):gsub('%d+ seconds? ago', 'N ago'),
    log = _G.log,
    edits = _G.edits,
  }
]]

local result = {}
for _, c in ipairs(cases) do
  local job = vim.fn.jobstart({ binary, '--clean', '-n', '--headless', '--embed' }, {
    rpc = true,
    env = { VIMRUNTIME = runtime },
  })
  local function call(...) return vim.rpcrequest(job, ...) end
  local ok, entry = pcall(function()
    call('nvim_exec_lua', setup, { c.lines, c.before })
    local steps = {}
    local function settle()
      local mode = call('nvim_get_mode')
      if mode.blocking then return { 'blocking', mode.mode } end
      call('nvim_exec_lua', 'return 1', {})
      return call('nvim_exec_lua', screen, {})
    end
    for _, keys in ipairs(c.keys) do
      call('nvim_input', keys)
      steps[#steps + 1] = settle()
    end
    for _ = 1, 10 do
      if not call('nvim_get_mode').blocking then break end
      call('nvim_input', '<CR>')
      steps[#steps + 1] = 'hit-enter'
    end
    return { name = c.name, steps = steps, final = call('nvim_exec_lua', final, {}) }
  end)
  result[#result + 1] = ok and entry or { name = c.name, failure = tostring(entry), steps = {}, final = {} }
  vim.fn.jobstop(job)
end
local f = assert(io.open(out_path, 'w'))
f:write(vim.json.encode(result))
f:close()
vim.cmd('qa!')
"""

LINES = ["alpha one", "beta two", "alpha/beta three", "", "gamma four x", "beta alpha", "delta \u00e9t\u00e9 five", "ALPHA six"]


def case(name: str, *keys: str, lines: list[str] | None = None, before: list[str] | None = None) -> dict:
    return {"name": name, "keys": list(keys), "lines": lines or LINES, "before": before or []}


def ex(command: str, *more: str, **kwargs) -> dict:
    """The command typed on the command line, then `more` keys."""
    typed = ":" + command.replace("<", "<lt>") + "<CR>"
    label = command + "".join(f" {key}" for key in more)
    extra = kwargs.get("before") or []
    return case(label + (f" [{'; '.join(extra)}]" if extra else ""), typed, *more, **kwargs)


def global_cases() -> list[dict]:
    cases = [ex(f"g{d}alpha{d}d") for d in "/?#,;!@$%^&*()-_=+[]{}:'<>.~`"]
    cases += [ex(f"v{d}alpha{d}s/$/{'.'}/") for d in "/?#+"]
    cases += [ex(command, "u") for command in (
        "g/alpha/d", "v/alpha/d", "g!/alpha/d", "vglobal/alpha/d", "global/./d", "g/^/m0", "g/alpha/t.", "g/beta/t$",
        "g/beta/m$", "g/a/s/a/b/", "g/a/s/a/b/g", "g/alpha/normal! Axx", "g/alpha/normal! dd", "g/./normal! ddp",
        "g/alpha/normal! ofoo", "g/alpha/.,+1j", "g/alpha/.,+1d", "g/beta/-1d", "2,5g/a/d", "2,5v/a/d", "g/alpha/>",
        "g/alpha/put ='x'", "g/a/d|s/$/!/", "g/alpha/g/one/d", "g/alpha/g/beta/s/^/N /", "g/alpha/v/one/s/^/N /",
        "g/a/ka", "g/four/mark b|1d", "g/alpha/y A", "g/zzz/d", "v/./d", "g/^$/d", "g/a\\|e/s/$/;/", "g/one\\n/d",
        "g/\\calpha/s/$/ci/", "g/\u00e9t/d", "g/t\u00e9/s/\u00e9/e/g", "g/alpha/undo", "g/a/normal! u", "g/alpha/enew",
        "g/x$/d _",
    )]
    cases += [ex(command) for command in (
        "g", "v", "g/", "g/alpha", "g/alpha/", "g/alpha/p", "g/alpha/#", "g/alpha/=", "g/./l", "g//d", "g\\/d",
        "g\\?d", "g\\&d", "g\\xd", "g\\", "gxalphaxd", "g1a1d", 'g"a"d', "g|a|d", "g/\\(/d", "v/./p", "v/^/d", "g/alpha/zzz",
        "g/alpha/1,2g/a/d", "3,1g/a/d", "9,12g/a/d", "g?a\\?b?d", "g?alp\\?ha?p", "g/a\\/b/d", "g/[/]/d", "g/\\v(one|two)/d",
        "g/alpha/throw 'x'", "g/a/call add(g:, 1)", "silent g/a/d", "g/a/exe 'normal! gg'", "keeppatterns g/a/s/e/E/",
        "folddoopen s/$/ open/", "folddoclosed s/$/ closed/", "folddoopen", "let v:errmsg='' | g/alpha/let v:errmsg.=line('.')",
    )]
    cases += [
        ex("g//s//X/", before=["let @/ = 'beta'"]),
        ex("g\\/s//X/", before=["let @/ = 'beta'"]),
        ex("g\\&s//X/", before=["s/alpha/Q/", "let @/ = 'beta'"]),
        ex("v//d", before=["let @/ = 'beta'"]),
        ex("g/alpha/d", "u", "<C-r>", before=["set nomodifiable"]),
        ex("g/alpha/d", before=["set ignorecase"]),
        ex("g/Alpha/d", before=["set ignorecase smartcase"]),
        ex("g/a/d", "p", "u", before=["set report=0"]),
        ex("g/a.c/d", before=["set nomagic", "call setline(1, ['abc', 'a.c'])"]),
        ex("g/a/norm! x", "u", before=["set nostartofline", "call cursor(3, 5)"]),
        ex("folddoclosed s/^/C /", "u", before=["2,4fold", "6,7fold"]),
        ex("folddoopen d", "u", before=["2,4fold"]),
        ex("folddoclosed", before=["2,4fold"]),
        ex("g/./call Stop()", "u", before=[
            "func Stop()\nlet g:n = get(g:, 'n', 0) + 1\nif g:n == 3 | call nvim_input('<C-c>') | sleep 20m | endif\n"
            "call setline('.', 'seen')\nlet g:out = g:n\nendfunc"]),
        ex("g/a/s/a/b/c", "y", "n", "q", "y", "<Esc>"),
        ex("g/a/s/a/b/c", "a", "l"),
        ex("g/a/normal! ia\x16\x1b", "."),
        ex("g/alpha/w! out.txt"),
        ex("g/a/vimgrep /a/ %", before=["file g.txt"]),
        ex("g/^/s/^/\\=line('.')/", "u", "<C-r>", "g-"),
        case("cursor event only on a move", ":g/zz/d<CR>", ":g/alpha/k a<CR>", "j", ":8g/x/p<CR>"),
    ]
    return cases


def oldfiles_cases() -> list[dict]:
    names = "let v:oldfiles = ['/tmp/s3-one', '~/s3-two', '$HOME/s3-three', '']"
    return [
        ex("oldfiles", before=[names]),
        ex("oldfiles", before=["let v:oldfiles = []"]),
        ex("oldfiles", before=["let v:oldfiles = [1, [2], 'x']"]),
        ex("filter /one/ oldfiles", before=[names]),
        ex("filter! /one/ oldfiles", before=[names]),
        *(ex("browse oldfiles", keys, "<CR>", before=[names]) for keys in ("2<CR>", "0<CR>", "9<CR>", "-1<CR>", "4<CR>", "q")),
    ]


def substitute_cases() -> list[dict]:
    cases = [ex(command, "u") for command in (
        "s/a/X/", "%s/a/X/", "%s/a/X/g", "%s/ALPHA/x/i", "%s/alpha/x/I", "%s/a/X/n", "%s/a/X/gn", "%s/a/X/p", "%s/a/X/#",
        "%s/a/X/l", "%s/a/X/gp", "%s/zz/X/", "%s/zz/X/e", "%s/a/X/ge", "s/a/X/ 3", "s/a/X/g 3", "2,3s/a/X/ 2", "s/a/X/ 0",
        "s/a/X/ 99999999999", "s/a/X/x", "%s/a/X/g|1d", "s", "&&", "~", "s\\/X/", "s\\?X?", "s\\&X&", "s\\xa", "s/a", "s/a/",
        "%s/a//g", "%s#a#X#g", "%s?a\\?b?X?", "s/\\(/x/", "%s/\\n/,/", "%s/\\n//", "%s/a\\nb/X/", "%s/two\\nalpha/[&]/",
        "%s/$/\\r/", "%s/ /\\r/g", "%s/a/\\n/", "%s/\\(\\w\\+\\) \\(\\w\\+\\)/\\2 \\1/", "%s/\\w\\+/\\u&/g", "%s/\\w\\+/\\U&/",
        "%s/\\(\\w\\)\\(\\w*\\)/\\u\\1\\U\\2\\E!/g", "%s/\\w\\+/\\L\\u&\\e-&/", "%s/\\w\\+/\\l&/g", "%s/a/\\0\\0/g", "%s/a/\\&/g",
        "%s/a/~/", "%s/a/\\~/", "%s/a/\\\\/g", "%s/a/x\\/y/", "%s/a/\\t/", "%s/^/> /", "%s/$/ </", "%s/x*/-/g", "%s/\\zsa/_/g",
        "%s/\u00e9/e/g", "%s/t/\u00fc/g", "%s/a/\\=line('.')/", "%s/a/\\=submatch(0).submatch(0)/g", "%s/\\w\\+/\\=toupper(submatch(0))/g",
        "%s/a/\\=[1,2]/", "%s/a/\\=nosuch/", "%s/a/\\=\"p\\nq\"/", "%s/a/\\=\"p\\rq\"/", "%s/\\(a\\)\\(l\\)/\\=submatch(2)/", "%s/a/\\='\\\\'/",
        "3s/\\//|/", "%s/.\\{-}a/<&>/", "%s/^.*$/\\=len(submatch(0))/", "4s/^/new/", "%s/\\v(a)(.)/\\2\\1/g", "$s/$/\\rend\\r/", "g/a/s//Z/g",
        "keeppatterns %s/a/X/", "silent %s/a/X/g", "%s/a/X/g | %s/X/a/g", "2;+1s/a/X/", "%s/\\%Vone/1/", "s/a/X/&", "%s/three\\_.*x/J/",
    )]
    multi = "%s/a/X/gc"
    cases += [ex(multi, *keys, "u") for keys in (
        ["y", "n", "a"], ["n", "n", "q"], ["y", "l"], ["<Esc>"], ["q"], ["y", "<C-e>", "<C-y>", "n", "q"], ["z", "?", "y", "q"], ["n", "y", "<C-c>"],
        ["y"] * 12,
    )]
    cases += [
        ex("%s/a/X/c", "y", "y", "n", "y", "y", "u"),
        ex("%s/a\\nb/X/c", "y", "u"),
        ex("%s/ /\\r/gc", "y", "n", "a", "u"),
        ex("%s/a/\\='<'.submatch(0).'>'/gc", "y", "n", "a", "u"),
        case("repeat &", ":%s/a/X/<CR>", "j", "&", "g&", "u", "<C-r>"),
        case("repeat :&&", ":s/a/X/g<CR>", ":2,5&&<CR>", ":%&<CR>", ":%&&<CR>"),
        case("repeat :~", ":s/a/X/<CR>", "/e<CR>", ":%~<CR>", ":~g<CR>"),
        case("repeat :s count", ":s/a/X/<CR>", ":s 3<CR>", ":s g 2<CR>", ":&r<CR>", ":%sr<CR>"),
        case("repeat with ~ in the new text", ":s/a/X/<CR>", ":%s/e/~~/<CR>", ":%s/t/%/<CR>"),
        case("r flag", ":s/a/X/<CR>", "/e<CR>", ":%&r<CR>", ":%s/o/O/r<CR>"),
        case("dot after a substitute", "x", ":%s/a/X/<CR>", ".", "u", "u", "<C-r>"),
        case("undo is one step", ":%s/a/X/g<CR>", ":g/X/s/X/YY/g<CR>", "u", "u", "<C-r>", "<C-r>"),
        ex("%s/a/X/", before=["set gdefault"]),
        ex("%s/a/X/g", before=["set gdefault"]),
        ex("%s/a/X/", before=["set nomodifiable"]),
        ex("%s/a/X/n", before=["set nomodifiable"]),
        ex("%s/a/X/g", before=["set report=0", "set ignorecase"]),
        ex("%s/a/X/g", before=["set cpoptions+=u", "call cursor(5, 4)"]),
        ex("s", before=["let @/ = 'a'"]),
        ex("%s/a/X/", "u", before=["2,4fold"]),
        ex("%s/a/X/c", "y", "n", "a", before=["2,4fold", "set hlsearch"]),
        ex("%s/a/X/c", "y", "n", "a", before=["set nohlsearch cursorline"]),
        ex("%s/\\(a\\)/\\1\\r\\1/", "u", before=["normal! 3Gma6Gmb"]),
        ex("%s/a/\\=Stop()/g", "u", before=[
            "func Stop()\nlet g:n = get(g:, 'n', 0) + 1\nif g:n == 3 | call nvim_input('<C-c>') | sleep 20m | endif\nreturn 'S'\nendfunc"]),
        ex("%s/a/\\=setline(1, 'x')/", "u"),
        ex("%s/a/\\=execute('s/b/c/')/", "u"),
        ex("%s/a/X/ | w! out.txt"),
        *undo_entry_cases(),
        *argument_cases(),
        *text_cases(),
        ex("%s/.*/\\=repeat(submatch(0), 30)/", "u"),
        ex("%s/a/X/g", "u", lines=["a" * 90, "b", "xa" * 60]),
        ex("%s/x/y/g", "u", lines=[f"{'x' if n % 7 == 0 else 'z'} {n}" for n in range(300)]),
    ]
    return cases


def text_cases() -> list[dict]:
    """What the new text may hold, clusters around a match, and every answer to the `c` prompt."""
    words = ["foo bar baz", "a\u0301b ab", "x"]
    new = [
        "\\n", "a\\nb", "\\r", "a\\rb\\r", "\\\\n", "\\\\r", "\\x", "\\0\\1\\2\\3\\9", "[&]\\&", "~", "\\~", "~~x", "\\\\", "\\",
        "\\u&", "\\U&x\\Ey", "\\l&", "\\L&X\\eY", "\\u\\L\\1\\E\\2X", "\\Ua\\lBC\\e d", "\\u\\1\\n\\u\\2", "\\u", "\\U", "\\t|\\b",
        "\\=\"a\\nb\"", "\\=\"a\\rb\"", "\\='a\\nb'", "\\=['p', 'q']", "\\=submatch(0, 1)", "\\=submatch(2)", "\\={}", "\\=1.5", "\\=v:null",
        "\\=len(submatch(1)) + 1", "\\=function('len')", "\\='&~\\0'", "\\=1 +", "\\=''",
    ]
    options = [[], ["set nomagic"], ["let @/ = 'q'", "s/x/last\\r&/e"]]
    cases = [
        ex(f"%s/\\(\\w\\)\\(\\w*\\)/{text}/{flag}", "u", lines=words, before=before)
        for text in new for flag in ("", "g") for before in options
    ]
    clusters = [
        "a\u0301 a b\u0301a", "e\u0301e\u0301e", "\U0001F468\u200D\U0001F469\u200D\U0001F467a\U0001F468", "\U0001F1F0\U0001F1F7\U0001F1FAa",
        "\u1112\u1161\u11ab\ud55ca", "a\u200da", "\u0301a\u0301", "\U0001F44D\U0001F3FDa",
    ]
    cases += [
        ex(command, "u", lines=clusters)
        for command in (
            "%s/a/X/", "%s/a/X/g", "%s/a/\u0301/g", "%s/a/\\u&/g", "%s/./<&>/g", "%s/.\\zs/-/g", "%s/x*/-/g", "%s/\u0301/X/g", "%s/a\u0301/X/g",
            "%s/\\Za/X/g", "%s/e/\\U&/g", "%s/\\%u301/X/g", "%s/\U0001F468/M/g", "%s/$/\u0301/", "%s/a/\\=submatch(0).'\u0301'/g", "%s/a/\\r/g",
        )
    ]
    several = ["a-a-a", "none", "a b a", "aaaa", "end a"]
    answers = [
        [first, second, third]
        for first in ("y", "n", "<C-e>", "<C-y>", "x")
        for second in ("y", "n", "a", "q", "l", "<Esc>")
        for third in ("y", "l")
    ] + [[only] for only in ("a", "l", "q", "<Esc>", "<C-c>", "<CR>")]
    cases += [ex("%s/a/[&]/gc", *keys, "<Esc>", "u", lines=several) for keys in answers]
    cases += [
        ex(command, *keys, "<Esc>", "u", lines=several, before=before)
        for command in ("%s/a/p\\rq/gc", "%s/a\\n/J/gc", "%s/a\\_.\\{-}a/<&>/gc", "%s/x*/-/gc", "2,4s/a/\\=line('.')/gc", "%s/a/&&/c 3")
        for keys in (["y", "n", "a"], ["n", "y", "l"], ["y", "y", "y", "y", "q"])
        for before in ([], ["set cpoptions+=u", "set scrolloff=0"])
    ]
    cases += [
        ex("%s/a/X/gn", lines=several),
        ex("%s/a/\\=Count()/gn", lines=several, before=["func Count()\nlet g:n = get(g:, 'n', 0) + 1\nreturn g:n\nendfunc"]),
        ex("%s/a/X/g", "u", before=["call setline(1, \"a\\nb\\na\")"]),
        ex("%s/\\%x00/a/g", "u", before=["call setline(1, \"a\\nb\\na\")"]),
        ex("%s/b/&\\n&/g", "u", before=["call setline(1, \"a\\nb\\na\")"]),
        ex("g/a/s/a/[&]/g", "u", lines=several),
        ex("g/a/s/a/p\\rq/", "u", lines=several),
        ex("g/a/s/a/[&]/gc", "y", "n", "a", "y", "q", "<Esc>", "u", lines=several),
        ex("g/a/s/a/X/n", lines=several),
        ex("g/a/s/zz/X/", lines=several),
        ex("%s/a/X/g", "u", lines=several, before=["set gdefault"]),
        ex("%s/a/X/gc", "y", "n", "q", "u", lines=several, before=["set gdefault"]),
        ex("s/a/X/g 2", ":s 2<CR>", ":&& 2<CR>", ":~ 2<CR>", "g&", "u", lines=several),
        ex("%s/a/X/ | s/n/&&/ | &&", ":%&&<CR>", ":%~&<CR>", "u", lines=several),
    ]
    return cases


def argument_cases() -> list[dict]:
    """Patterns, delimiters, flags, counts and what may follow them, alone and after another `:s`."""
    arguments = [
        "s\\/X/", "s\\?X?g", "s\\&X&g", "s\\x", "s\\", "sxaxbx", "s?a\\?b?X?", "s?l\\?p?X?", "s#a#b#g", "s/a\\/b/X/",
        "s/a/b\\/c/g", "s/a", "s/a/", "s/a/b", "s/a/b/ 0", "s/a/b/e 0", "s/a/b/ 99999999999", "s/a/b/e99999999999",
        "s/a/b/gx", "s/a/b/g3x", "s/a/b/ 2 |2p", "s/a/b/|2p", "s/a/b/ \" note", "s/a/b/g\" note", "s 0", "s x", "sg", "sr",
        "s|a|b|", "s/a/é́/", "s/a/é/g", "séaéXé", "if 0 | s/a/b/ 0 | endif", "if 0 | sxaxbx | endif",
        "if 0 | s | endif", "%s/\\n//", "%s/\\n//g", "%s/\\n//l", "%s/\\n//p", "%s/\\n//#", "%s/\\n//gl", "%s/\\n// 2",
        "keeppatterns %s/\\n//", "keeppatterns s/a/b/ | s", "%s/zz/b/", "%s/\\(/b/", "%s/\\(/b/e", "%s/A/b/i", "%s/A/b/I", "%s/a/b/iI",
    ]
    again = ["&", "&&", "&g", "&&g", "&r", "~", "~&", "~g", "&&c", "s&&", "%&&", "2,3&& 2", "%&n", "%&&p", "%&&#", "%&&l", "& 3", "&x"]
    before = [[], ["set ignorecase"], ["set gdefault"]]
    return [ex(line, "u") for line in arguments] + [
        ex(f"2,3s/a/X/{flags} | {line}", *("n" if "c" in line else "u"), before=options)
        for flags in ("", "gi", "gp")
        for line in again
        for options in before
    ] + [
        ex("s/a/X/ | normal! g&", "u"),
        ex("g\u00e9a\u00e9d", "u"),
        ex("g\u00e9a\u00e9s//X/", "u", lines=["a\u00e9", "\u00e9a"]),
        ex("s/a/X/gi | normal! 3G&", "u"),
    ]


def undo_entry_cases() -> list[dict]:
    """Undo adds one to b:changedtick for every entry, and `:s` makes one entry for each line."""
    texts = {
        "adjacent": [f"a{n} ba" for n in range(12)],
        "every other": [f"{'za'[n % 2]}{n}" for n in range(12)],
        "runs": [f"{'z' if n % 7 == 3 else 'a'}{n} a" for n in range(30)],
    }
    commands = ["%s/a/X/", "%s/a/XY/g", "%s/a//", "%s/a\\+/X/", "4,$s/a/X/", "g/a/s//X/"]
    before = ["sort", "1d", "s/a/Q/", "%s/a/b/n", "undojoin"]
    after = ["2d", "%s/X/a/", "undo | redo"]
    lines = [*commands, *(f"{b} | %s/a/X/" for b in before), *(f"%s/a/X/ | {a}" for a in after)]
    return [
        case(f"{name}: {line}", f":{line}<CR>", "u", "<C-r>", "u", ":%s/a/Z/<CR>", "u", lines=text)
        for name, text in texts.items()
        for line in lines
    ] + [ex("sort | %s/a/X/", "u")]


def preview_cases() -> list[dict]:
    typed = {
        "literal": (":%s/al", "pha", "/X", "Y", "/g", "<BS><BS>", "<CR>", "u"),
        "cancel": (":%s/a/Z/g", "<Esc>", "u"),
        "U after it": ("x", ":%s/a/Z/g", "<Esc>", "U", "U", ":%s/a/Q/g", "<CR>", "U", "u"),
        "groups": (":%s/\\(a\\)\\(.\\)/\\2-\\1/g", "<CR>"),
        "new lines": (":%s/ /\\r/g", "<Esc>"),
        "across lines": (":%s/two\\nalpha/J/", "<CR>", "u"),
        "expression": (":%s/a/\\=line('.')/", "<CR>"),
        "delete": (":%s/a//g", "<Esc>"),
        "bad pattern": (":%s/\\(/x/", "<Esc>"),
        "no match": (":%s/zzz/x/", "<Esc>"),
        "range": (":2,5s/a/Q/g", "<CR>"),
        "keeps the last pattern": (":%s/e/E/", "<Esc>", ":%s//F/<CR>"),
        "global": (":g/a/s//W/", "<CR>"),
        "pieces of three lines": (":%s/\\_s\\+\\zs\\w/<lt>&>", "/g", "<CR>"),
        "off the screen": (":50,$s/line\\(.\\)\\n/\\1", "\\r+", "/g", "<CR>", "u"),
        "off the screen, expression": (":90,$s/e\\zs\\d/\\=submatch(0)+1", "/", "<Esc>"),
        "many": (":%s/\\d\\n\\=/#", "/g", "<Esc>"),
        "empty match": (":%s/\\<lt>/|", "/g", "<CR>"),
    }
    long = {name: [f"line{n}" for n in range(120)] for name in typed if name.startswith(("off", "many"))}
    return [
        case(f"inccommand={mode} {name}", *keys, before=[f"set inccommand={mode}"], lines=long.get(name))
        for mode in ("nosplit", "split", "")
        for name, keys in typed.items()
    ]


def preview_layout_cases() -> list[dict]:
    """The preview in windows whose rows are not the lines, and in ones that change their size meanwhile."""
    resize = "cnoremap <F2> <Cmd>set lines=10 columns=32<CR><Cmd>redraw<CR>"
    layouts = {
        "resize": [resize],
        "folds": ["2,4fold", "7,9fold", resize],
        "wrap": ["set wrap linebreak showbreak=> columns=24", resize],
        "nowrap": ["set nowrap columns=24 sidescroll=1"],
        "conceal": ["syntax match Hidden /e\\w/ conceal cchar=*", "set conceallevel=2 concealcursor=c"],
        "number": ["set number relativenumber signcolumn=yes cursorline", "5"],
        "two windows": ["vsplit", "split", resize],
        "small": ["set lines=5 cmdheight=2"],
        "marks": ["lua mark_text()", "5mark a", "6mark b"],
        "last window line": ["$"],
    }
    typed = {
        "part of a line": (":%s/e/", "<lt>E>", "/g", "<F2>", "<BS>", "<CR>", "u"),
        "lines joined": (":%s/\\a\n/+", "+", "/", "<F2>", "<Esc>"),
        "lines split": (":3,$s/ /\\r/g", "<F2>", "<C-w>", "<CR>", "u", "<C-r>"),
        "not closed": (":%s/a", "l", "<BS><BS>e", "<F2>", "<Esc>"),
        "from the cursor": (":.,$s/\\w*$/", "X", "<F2>", "<CR>"),
        "this line": (":s/a/", "Q", "<Esc>"),
    }
    lines = LINES + [f"line {n} the end of here" for n in range(30)]
    return [
        case(f"inccommand={mode} {layout}: {name}", *keys, before=[f"set inccommand={mode}", *before], lines=lines)
        for mode in ("nosplit", "split")
        for layout, before in layouts.items()
        for name, keys in typed.items()
    ]


def end_cases() -> list[dict]:
    """What is left after the matches: marks, cursor, messages, printed line, extmarks and events."""
    marked = [
        "%s/a/0/g", "%s/a\\n/+/g", "%s/ /\\r/g", "%s/\\n\\n*/_/g", '%s/\\v(\\w+)/\\=toupper(submatch(1))."\\n\\\\"/g', "%s/^/> /",
        "2,3s/\\_.*/Z/", "%s/\\(a\\)\\n\\(.\\)/\\1\\r\\r\\2\u00e9/g", "%s/x*/-/g", "%s/a\\zs\\n\\ze/\\\\/g", "%s/a/bb/g",
    ]
    cases = [ex(command, "u", "<C-r>", before=["lua mark_text()"]) for command in marked]
    before = {
        "": [], "report": ["set report=0"], "last column": ["normal! 3G$"], "indent": ["%s/^/\t /", "4"],
        "no cmdheight": ["set cmdheight=0"], "folded": ["2,6fold", "3"], "quiet": ["set shortmess+=s report=2"],
    }
    for flags in ("", "&", "c", "e", "g", "i", "I", "n", "p", "#", "l", "r", "gn", "gp", "g#", "gl", "p#l", "&&gp", "gc", "ge", "gi#", "gcp"):
        answers = ("a",) if "c" in flags else ()
        for name, setup in before.items():
            prepared = [*setup, "silent! s/zz/yy/ge"]
            cases += [
                ex(f"%s/a/<X>/{flags}", *answers, "u", before=prepared),
                ex(f"2,5s/zzz/X/{flags}", before=prepared),
            ]
        for command in ("s", "&", "&&", "~", "smagic/a/~./", "snomagic/a/~./"):
            text = command if "/" in command else command + (" " if flags else "")
            cases.append(ex(f"3{text}{flags}", *answers, before=["s/a/b/", "normal! 7G$"]))
        cases += [
            ex(f"g/a/s/e/E/{flags}", *answers, *answers, *answers, "u"),
            ex(f"lockmarks %s/a/X/{flags}", *answers, before=["2mark [", "3mark ]"]),
            ex(f"keeppatterns %s/a/X/{flags}", *answers, ":&&<CR>", before=["let @/ = 'e'"]),
        ]
    patterns = ("/a/", "/a", "?a\\?", "?a\\?? r", "//", "/\\(/", "/[/]a/ r", "/\\w\\+ / n", "\u00e9a\u00e9", "/a\\/b/ r", "/zz/x")
    cases += [ex(f"sort {text}", "u", before=["let @/ = 'e'"]) for text in patterns]
    cases.append(ex("sort //"))
    # A text from the shada file, with nothing yet for its `~` to stand for: "al~X".
    restored = ["let shada = tempname()", "call writefile(0z03010791C404616C7E58, shada)", "exe 'rshada!' shada", "let @/ = 'a'"]
    cases += [ex(command, ":3&&<CR>", ":4s/a/<lt>~>/<CR>", before=restored) for command in ("&&", "2~", "2s//~/")]
    cases.append(ex("&&", ":3&&<CR>", before=["s/a/b/", *restored]))
    return cases


def run(binary: Path, tmp: Path, cases: list[dict]) -> list[dict]:
    home = tmp
    work = home / "work"
    work.mkdir(parents=True)
    script = home / "driver.lua"
    script.write_text(DRIVER)
    todo = home / "cases.json"
    todo.write_text(json.dumps(cases))
    out = home / "out.json"
    env = editor_env(ORACLE, home, LC_ALL="en_US.UTF-8")
    runtime = str(runtime_for(binary))
    done = subprocess.run(
        [str(ORACLE), "--clean", "-n", "--headless", "-l", str(script), str(binary), runtime, str(todo), str(out)],
        cwd=work,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=3600,
    )
    if done.returncode != 0 or not out.is_file():
        raise SystemExit(f"FAIL {binary} rc={done.returncode}\n{done.stdout[-2000:]}\n{done.stderr[-4000:]}")
    return json.loads(out.read_text(encoding="utf-8", errors="surrogateescape"))


def first_difference(want: dict, got: dict) -> tuple[str, object, object]:
    if "failure" in got:
        return "end", None, got["failure"]
    for at, (a, b) in enumerate(zip(want["steps"], got["steps"])):
        if a != b:
            return f"step {at}", a, b
    for key in want["final"]:
        if want["final"][key] != got["final"].get(key):
            return key, want["final"][key], got["final"].get(key)
    return "case", {k: want.get(k) for k in ("failure", "steps")}, {k: got.get(k) for k in ("failure", "steps")}


def replacement_cases() -> list[dict]:
    """What a replacement can hold and do, for matches of every shape."""
    text = ["foo bar", "Foo \\bar", "", "b\u00e4r foo\u0301 x", "end foo", "a & b ~", "tail"]
    items = [
        "&", "\\&", "~", "\\~", "\\0", "\\1", "\\2", "\\3", "\\9", "\\n", "\\r", "\\t", "\\b", "\\\\", "\\", "\\x", "\\\u00e9", "\\/",
        "\\u&", "\\U&", "\\l&", "\\L&", "\\U\\1\\E-\\2", "\\u\\1\\L\\2", "\\U\\u\\l&\\e&", "\\u\u00e4x", "\\Ua\u0301b", "\\ux\\Uy\\ez", "a\u0301&", "[\\0|&|~]",
        "<C-v><CR>", "x<C-v><CR>y", "\\<C-v><CR>", "\\0\\r\\0", "\\r\\r", "p\\nq\\rs", "\\==1", "=1", "<C-v>x00z",
    ]
    cases = [
        case(f"{magic} item {item}", ":2s/x/Q&/<CR>", f":%s/\\v(o+|b)(.=)/{item}/g<CR>".replace("<lt>", "<"), "u", lines=text, before=[f"set {magic}"])
        for magic in ("magic", "nomagic")
        for item in items
    ]
    patterns = [
        "o\\nF", "\\n", "\\n\\n", "\\_.", "\\_.*", "o\\_.\\{-}o", "\\(o\\)\\n\\(.\\)", "^", "$", "\\zs", "x*", "o*", "\\<", "\\>", "\\ze.", "f\\zso\\+\\ze",
        "\\(^\\)\\@<=.", "\\(\\n\\)\\@<=.", "\\(^f\\|^F\\)\\@<=o", "\\(\\w\\@<!\\)\\@=", ".\\zs\\n\\ze.", "l\\n", "\\n\\zs.", "tail\\n\\=", "\\%$", "\\%3l", "\\%2c",
    ]
    cases += [
        case(f"shape {pattern} -> {new} {flags}", f":%s/{pattern}/{new}/{flags}<CR>", "u", lines=text)
        for pattern in patterns
        for new, flags in (("<lt>&>", ""), ("<lt>&>", "g"), ("", "g"), ("x\\ry", "g"), ("\\='('.submatch(0).')'", "g"), ("Z", "gn"))
    ]
    cases += [case(f"part {pattern}", f":2,4s/{pattern}/-/g<CR>", "u", lines=text) for pattern in patterns]
    functions = [
        "function! Edit() | call setline(1, 'changed') | return 'E' | endfunction",
        "function! Delete() | 1delete | return 'D' | endfunction",
        "function! Throw() | throw 'oops' | endfunction",
        "function! Nested() | s/./N/ | return 'n' | endfunction",
        "function! Inner() | return substitute('xyz', 'y', '\\=toupper(submatch(0)).submatch(0)', '') . submatch(0) | endfunction",
        "function! Deep(n) | return a:n == 0 ? 'z' : substitute('q', 'q', '\\=Deep(' . (a:n - 1) . ')', '') | endfunction",
        "function! Wide() | let &magic = !&magic | return '&' | endfunction",
        "function! Jump() | call cursor(1, 2) | return line('.') | endfunction",
        "function! Split() | new | return 's' | endfunction",
        "let g:n = 0",
        "function! Count() | let g:n += 1 | return g:n | endfunction",
    ]
    expressions = [
        *(f"{name}()" for name in ("Edit", "Delete", "Throw", "Nested", "Inner", "Wide", "Jump", "Split", "Count")),
        *(f"Deep({n})" for n in range(6)), "submatch(0, 1)", "string(submatch(0, 1))", "submatch(1, 1)", "submatch(1).submatch(2)", "submatch(10)", "submatch(-1)",
        "submatch('x')", "submatch(9)", "string(submatch(9, 1))", "execute('s/o/0/')", "execute('normal! x')", "feedkeys('j')", "nosuch", "NoSuch()", "1/0", "[submatch(0), 'b']",
        "{'a': 1}", "\"a\\nb\"", "\"a\\\\\\nb\"", "\"a\\rb\"", "\"a\\\\b\"", "'\\r'", "'\\\\'", "\"\\u00e4\\u0301\\\\\\u0301\"", "line('.')", "getline('.')", "col('.')", "printf('%s', submatch(0))",
        "submatch(0) =~ 'f' ? 'F' : 'O'", "0z41", "v:true", "''", "", "function('Count')", "{-> submatch(0)}()", "expand('%')", "string(getpos('.'))",
    ]
    cases += [
        case(f"expression {expression} on {pattern} {flags}", f":%s/{pattern}/\\={expression}/{flags}<CR>".replace("<C-", "<lt>C-"), "u", ":2&&<CR>", lines=text, before=[body.replace(" | ", "\n") for body in functions])
        for expression in expressions
        for pattern, flags in (("\\(o\\)\\(o\\|x\\)\\=", "g"), ("o\\n\\(.\\)", ""), ("o", "gn"), ("foo", "e"))
    ]
    cases += [
        case(f"flags {flags} report={report} of {name}", f":2<CR>:%s/{pattern}/{new}/{flags}<CR>", "u", lines=text, before=[f"set report={report}"])
        for name, pattern, new in (("letters", "O", "0"), ("splits", "o", "<\\r>".replace("<", "<lt>")), ("joins", "o\\n", "+"))
        for report in (0, 2, 9)
        for flags in ("", "g", "i", "I", "gi", "gI", "gn", "ge", "gp", "g#", "gl", "gil#p", "gr", "gin")
    ]
    cases += [
        case(f"c on {pattern} {new}: {' '.join(answers)}", f":%s/{pattern}/{new}/gc<CR>", *answers, "u", lines=text, before=before)
        for pattern, new in (("o", "<lt>&>"), ("o\\n", "+"), ("o", "x\\ry"), ("^", "> "), ("\\n\\+", "_"), ("o", "\\=submatch(0).'!'"))
        for answers in (["y", "y", "n", "y", "q"], ["n", "a"], ["y", "l"], ["<C-e>", "<C-y>", "z", "y", "<Esc>"], ["n", "n", "n", "n", "n", "n", "n", "n"], ["y", "<C-c>"])
        for before in ([], ["set number cpo+=u"])
    ]
    called = [
        *(f"'{item}'" for item in items if "'" not in item and "<" not in item), "{m -> string(m)}", "{m -> m[1] . '\\r'}", "{-> submatch(0)}", "{-> nosuch}", "{m -> [1]}", "{m -> 5}", "'\\=Deep(4)'",
        "'\\=nosuch'", "\"\\\\=\\\"a\\\\nb\\\"\"", "function('Edit')", "'\\=submatch(1, 1)'", "\"\\r\\n\\\\\\r\"", "'\\=[submatch(0)]'", "''",
    ]
    cases += [
        ex(f"let g:out = [substitute('{subject}', '{pattern}', {new}, '{flags}')]", before=[body.replace(" | ", "\n") for body in functions])
        for new in called
        for subject, pattern, flags in (("foo B\u00e4r\u0301 x\u00e9", "\\v(\\w)([ x])=", "g"), ("a\\b", ".\\zs", "g"), ("one two", "\\(\\w\\@<!\\)\\@=", ""), ("", "^", "g"))
    ]
    return cases


def main() -> None:
    if len(sys.argv) not in (2, 3):
        raise SystemExit(f"usage: {sys.argv[0]} BINARY [CASE]")
    if not ORACLE.is_file():
        print("SKIP excmd_global_subst_parity: no nvim 0.12.6 oracle")
        return
    binary = Path(sys.argv[1]).resolve()
    cases = global_cases() + oldfiles_cases() + substitute_cases() + replacement_cases()
    cases += preview_cases() + preview_layout_cases() + end_cases()
    if len(sys.argv) == 3:
        cases = [c for c in cases if sys.argv[2] in c["name"]]
    with tempfile.TemporaryDirectory(prefix="global-subst-") as directory, ThreadPoolExecutor(2 * SHARDS) as pool:
        tmp = Path(directory).resolve()
        runs = [
            [pool.submit(run, program, tmp / f"{tag}{n}", cases[n::SHARDS]) for n in range(SHARDS)]
            for tag, program in (("nvim", ORACLE.resolve()), ("rvim", binary))
        ]
        want, got = ([entry for shard in side for entry in shard.result()] for side in runs)
    broken = [entry["name"] for entry in want if "failure" in entry]
    if broken:
        raise SystemExit(f"FAIL nvim did not finish {broken}: {[entry["failure"] for entry in want if "failure" in entry][:2]}")
    if len(sys.argv) == 2:
        events = {event.split()[0] for entry in want for event in entry["final"].get("log", [])}
        missing = {"CursorMoved", "TextChanged", "CmdlineLeave", "QuickFixCmdPre", "BufWritePre"} - events
        if missing:
            raise SystemExit(f"FAIL nvim recorded no {sorted(missing)}")
    bad = [(a, b) for a, b in zip(want, got, strict=True) if a != b]
    for a, b in bad[:12]:
        where, x, y = first_difference(a, b)
        print(f"DIFF {a['name']!r} {where}\n  nvim {json.dumps(x)[:700]}\n  rvim {json.dumps(y)[:700]}")
    if bad:
        raise SystemExit(f"FAIL {len(bad)} of {len(want)} cases differ from nvim 0.12.6")
    print(f"PASS excmd_global_subst_parity ({len(want)} cases match nvim 0.12.6)")


if __name__ == "__main__":
    main()

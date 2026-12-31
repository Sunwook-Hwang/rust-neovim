#!/usr/bin/env python3
"""Regression parity test for ProgCache warm-hit vs cold-miss side effects (P0 #13 / R289).

Verifies exact parity with Neovim for reentrant `:s/\\=.../g` + `nvim_buf_call()` + `search()`
and cold/warm regex compilation across multiple buffers, engines (NFA/BT), `submatch()`,
`substitute()`, and `matchstr()`.

Usage:
  python3 tests/regex_cache_reentrancy_parity.py [path/to/rvi]
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RVI = ROOT / "target/release/rvi"


def find_nvim() -> str | None:
    pinned = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
    if pinned.is_file():
        return str(pinned)
    return oracle_path()


LUA_SUITE = r"""
local out_path = vim.env.R289_OUT
local results = {}

-- Case 1: R289 minimal repro — :s/\=.../g + nvim_buf_call(b2, search("HELLO"))
-- 1st call is cold cache miss, 2nd-4th calls are warm ProgCache hits; all must match nvim.
do
  local b1 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(b1)
  vim.api.nvim_buf_set_lines(b1, 0, -1, false, { "foo123 bar456", "baz789 qux012" })
  local b2 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b2, 0, -1, false, { "HELLO world", "TEST case" })

  local trace = {}
  _G.R289_case1 = function()
    local before = { vim.fn.submatch(1), vim.fn.submatch(2) }
    vim.api.nvim_buf_call(b2, function()
      vim.fn.search("HELLO")
    end)
    local after = { vim.fn.submatch(1), vim.fn.submatch(2) }
    table.insert(trace, { before = before, after = after })
    return after[1] .. "[" .. after[2] .. "]"
  end

  vim.cmd([[%s/\(\a\+\)\(\d\+\)/\=v:lua.R289_case1()/g]])
  results.case1_r289_nfa = {
    lines = vim.api.nvim_buf_get_lines(b1, 0, -1, false),
    trace = trace,
  }
end

-- Case 2: Pre-warmed ProgCache BEFORE :s/\=.../g (even 1st call is warm hit!)
do
  local b1 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(b1)
  vim.api.nvim_buf_set_lines(b1, 0, -1, false, { "alpha11 beta22", "gamma33 delta44" })
  local b2 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b2, 0, -1, false, { "WARM_HIT line1", "WARM_HIT line2" })

  -- Pre-warm "WARM_HIT" in ProgCache
  vim.fn.matchstr("WARM_HIT", "WARM_HIT")

  local trace = {}
  _G.R289_case2 = function()
    local before = { vim.fn.submatch(1), vim.fn.submatch(2) }
    vim.api.nvim_buf_call(b2, function()
      vim.fn.search("WARM_HIT")
    end)
    local after = { vim.fn.submatch(1), vim.fn.submatch(2) }
    table.insert(trace, { before = before, after = after })
    return after[1] .. ":" .. after[2]
  end

  vim.cmd([[%s/\(\a\+\)\(\d\+\)/\=v:lua.R289_case2()/g]])
  results.case2_prewarmed = {
    lines = vim.api.nvim_buf_get_lines(b1, 0, -1, false),
    trace = trace,
  }
end

-- Case 3: BT engine (regexpengine=1) cold vs warm reentrancy
do
  vim.o.regexpengine = 1
  local b1 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(b1)
  vim.api.nvim_buf_set_lines(b1, 0, -1, false, { "aa11 bb22", "cc33 dd44" })
  local b2 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b2, 0, -1, false, { "BT_ENGINE_TEST", "SECOND_LINE" })

  local trace = {}
  _G.R289_case3 = function()
    vim.api.nvim_buf_call(b2, function()
      vim.fn.search("BT_ENGINE")
    end)
    local after = { vim.fn.submatch(1), vim.fn.submatch(2) }
    table.insert(trace, after)
    return after[1] .. "/" .. after[2]
  end

  vim.cmd([[%s/\(\a\+\)\(\d\+\)/\=v:lua.R289_case3()/g]])
  results.case3_bt_engine = {
    lines = vim.api.nvim_buf_get_lines(b1, 0, -1, false),
    trace = trace,
  }
  vim.o.regexpengine = 0
end

-- Case 4: Alternating 3 buffers (b1 -> b2 -> b3) inside :s/\=.../g
do
  local b1 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(b1)
  vim.api.nvim_buf_set_lines(b1, 0, -1, false, { "x1 y2 z3 w4" })
  local b2 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b2, 0, -1, false, { "BUF2_DATA_HERE" })
  local b3 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b3, 0, -1, false, { "BUF3_TEXT_HERE" })

  local n = 0
  _G.R289_case4 = function()
    n = n + 1
    local target = (n % 2 == 1) and b2 or b3
    vim.api.nvim_buf_call(target, function()
      vim.fn.search("HERE")
    end)
    return vim.fn.submatch(1) .. "-" .. vim.fn.submatch(2)
  end

  vim.cmd([[%s/\(\a\)\(\d\)/\=v:lua.R289_case4()/g]])
  results.case4_alternating_3buf = vim.api.nvim_buf_get_lines(b1, 0, -1, false)
end

-- Case 5: Nested substitute() using same pattern (ProgCache in_use reentrancy)
do
  _G.R289_case5 = function()
    return vim.fn.substitute(vim.fn.submatch(0), [[\d\+]], "N", "g")
  end
  results.case5_nested_substitute = vim.fn.substitute("a12 b34 c56", [[\a\d\+]], [[\=v:lua.R289_case5()]], "g")
end

-- Case 6: Reentrant search with `re_has_z` / `~` interleaved with cached pattern
do
  local b1 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(b1)
  vim.api.nvim_buf_set_lines(b1, 0, -1, false, { "one1 two2 three3" })
  local b2 = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b2, 0, -1, false, { "INTERLEAVED_LINE" })
  local btmp = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(btmp, 0, -1, false, { "abc" })
  vim.api.nvim_buf_call(btmp, function()
    vim.cmd([[s/abc/REPL/]])
  end)
  vim.fn.matchstr("REPL", "~") -- uncached (`uses_prev_sub = true`)
  _G.R289_case6 = function()
    vim.api.nvim_buf_call(b2, function()
      vim.fn.search("INTERLEAVED")
    end)
    return vim.fn.submatch(1)
  end
  vim.cmd([[%s/\(\a\+\)\d/\=v:lua.R289_case6()/g]])
  results.case6_interleaved_tilde = vim.api.nvim_buf_get_lines(b1, 0, -1, false)
end

-- Case 7: every use of a pattern inside of `\=` leaves the match outside of it alone: a string, a
-- replacement with its own submatch(), a pattern that goes over to the other engine, another
-- buffer. Groups over two lines, as a text and as a list.
do
  results.case7_nested = {}
  for engine = 0, 2 do
    vim.o.regexpengine = engine
    local b1 = vim.api.nvim_create_buf(true, false)
    vim.api.nvim_set_current_buf(b1)
    vim.api.nvim_buf_set_lines(b1, 0, -1, false, { "one ab12", "cd34 two", "ef56 gh78", "end" })
    local b2 = vim.api.nvim_create_buf(true, false)
    vim.api.nvim_buf_set_lines(b2, 0, -1, false, { "first line that is long", "second line, long too" })
    local uses = {
      function() return vim.fn.matchlist("xy99 zz", [[\(\a\+\)\(\d\+\)\@<=\s\(z\)]]) end,
      function() return vim.fn.substitute("k1l2", [[\(\a\)\(\d\)]], [[\=submatch(2) . submatch(1, 1)[0] ]], "g") end,
      function() return vim.fn.matchstr("foobar", [[\(foo\)\@<=\(bar\)\{,1}]]) end,
      function() return vim.fn.search([[\(e\|c\)\(f\|d\)\_s*]], "nw") end,
      function()
        return vim.api.nvim_buf_call(b2, function() return vim.fn.search([[l\(o\)ng]], "n") end)
      end,
    }
    local trace = {}
    _G.R289_case7 = function()
      for _, use in ipairs(uses) do
        local ok, value = pcall(use)
        table.insert(trace, {
          ok, ok and value or "",
          vim.fn.submatch(1), vim.fn.submatch(2), vim.fn.submatch(1, 1), vim.fn.submatch(3, 1),
        })
      end
      return "<" .. vim.fn.submatch(2) .. ">"
    end
    vim.cmd([[silent! %s/\(\a\+\)\(\d\+\)\(\_s\+\)/\=v:lua.R289_case7()/g]])
    table.insert(results.case7_nested, { trace, vim.api.nvim_buf_get_lines(b1, 0, -1, false) })
  end
  vim.o.regexpengine = 0
end

-- Case 8: patterns whose execution goes to another line and back (look-behind, line breaks,
-- back-references over lines), or asks for what reads the buffer (marks, screen columns, a
-- blockwise Visual area) in the middle of a step.
do
  results.case8_lines = {}
  local text = {
    "\tab\tcd ab", "ab", "", "xaby. Next one (in 가나 cafe\u{301}) ab", "foo bar", "foo bar", "",
    "e\u{301}e e\u{302} \u{0644}\u{0627} end", "aXbXc", "\tlast\tline",
  }
  local patterns = {
    [[\(ab\n\)\@<=.]], [[\(ab\_s*\)\@3<=x]], [[\(^\n\)\@<!^\S\+]], [[\(b\)\@1<=\n]], [[\(가\)\@<=나]],
    [[\(foo\n\=\)\@<!bar\n]], [[\(\S\+ \S\+\)\n\1]], [[\(ab\)\n\=\1\=]], [[ab\_.\{-}ab]],
    [[\%V.]], [[\%V\S\+\%V]], [[\%>'a.\%<'b]], [[\%'a\S\+]], [[\%')]], [[\%'}\_s*\S]],
    [[\%>9v.\%<14v]], [[\%9v.]], [[\%17v]], [[\%>3c\a\%<8c]], [[\%4l.\{-}\%>6l\a]], [[\<.]], [[.\>]],
    [[e\Z]], [[e\%u301]], [[[e\u0301]\+]], [[\k\+\(\n\k\)\@=]], [[\(\(foo\)\@=.\)\+]], [[\%^\_s*\S]],
    [[\S\%$]], [[\(\n\)\@>\%(\S\)\@=]], [[\(x\|X\)\@<=\(a\|b\)\(X\)\@=]], [[\vfoo \zsbar\ze\nfoo]],
  }
  for engine = 1, 2 do
    vim.o.regexpengine = engine
    for _, ic in ipairs({ false, true }) do
      vim.o.ignorecase = ic
      for _, pattern in ipairs(patterns) do
        local buf = vim.api.nvim_create_buf(true, false)
        vim.api.nvim_set_current_buf(buf)
        vim.api.nvim_buf_set_lines(buf, 0, -1, false, text)
        vim.api.nvim_buf_set_mark(buf, "a", 4, 6, {})
        vim.api.nvim_buf_set_mark(buf, "b", 6, 3, {})
        vim.api.nvim_win_set_cursor(0, { 4, 3 })
        vim.cmd("normal! \22jj3l\27")
        vim.api.nvim_win_set_cursor(0, { 4, 3 })
        local found = vim.fn.searchpos(pattern, "nw")
        local ok = pcall(vim.cmd, "silent! %s/" .. pattern .. "/<&>/ge")
        table.insert(results.case8_lines, {
          engine, ic, pattern, found, ok, vim.api.nvim_buf_get_lines(buf, 0, -1, false),
          vim.fn.matchstrpos("ab\nab foo bar", pattern),
        })
        vim.cmd("bwipe!")
      end
    end
  end
  vim.o.regexpengine = 0
  vim.o.ignorecase = false
end

-- Case 9: a mark in a pattern for a string is compared with the line where the last match or
-- replacement in a buffer started. The other atoms that ask for a line know that it is no line.
do
  results.case9_last_line = {}
  local patterns = {}
  for _, mark in ipairs({ "'a", "'b", "'}", "'<", "'>", "'x", "." }) do
    for _, how in ipairs({ "", "<", ">" }) do
      for _, what in ipairs({ mark, mark .. "l", mark .. "v", mark .. "c" }) do
        table.insert(patterns, "\\%" .. how .. what .. "\\S")
      end
    end
  end
  vim.list_extend(patterns, {
    [[\%V\S]], [[\%#\S]], [[\%4l\S]], [[\%>2l\S]], [[\%<9l\S]], [[\%^\S]], [[\S\%$]], [[\%>2v\S]], [[\(\n\)\@<=\%>'a.]],
  })
  local function ask()
    local answers = {}
    for _, pattern in ipairs(patterns) do
      local ok, found = pcall(function()
        return { vim.fn.matchstrpos("ab\n\tcd efg", pattern), vim.fn.substitute("ab cd", pattern, "<&>", "g") }
      end)
      table.insert(answers, { pattern, ok, ok and found or "" })
    end
    return answers
  end
  for engine = 0, 2 do
    vim.o.regexpengine = engine
    local other = vim.api.nvim_create_buf(true, false)
    vim.api.nvim_buf_set_lines(other, 0, -1, false, { "one", "two", "three" })
    local buf = vim.api.nvim_create_buf(true, false)
    vim.api.nvim_set_current_buf(buf)
    local lines = {}
    for i = 1, 12 do lines[i] = i % 5 == 0 and "" or ("ab cd line " .. i) end
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
    vim.api.nvim_buf_set_mark(buf, "a", 4, 1, {})
    vim.api.nvim_buf_set_mark(buf, "b", 7, 3, {})
    vim.api.nvim_win_set_cursor(0, { 6, 2 })
    vim.cmd("normal! Vj\27")
    vim.fn.setpos("'>", { 0, 7, vim.v.maxcol, 0 })
    local steps = {
      function() vim.fn.search([[line 4]], "nw") end,
      function() vim.fn.search([[line 7]], "nw") end,
      function() vim.cmd([[4,8s/ab/&/]]) end,
      function() vim.cmd([[silent! 7s/ab/\=submatch(0)/]]) end,
      function() vim.api.nvim_buf_call(other, function() vim.fn.search("three", "nw") end) end,
      function() vim.fn.matchbufline(buf, "line", 7, 7) end,
      -- Fewer lines than that match had.
      function() vim.fn.search([[line 12]], "nw"); vim.cmd("silent 8,$d") end,
    }
    for n, step in ipairs(steps) do
      step()
      table.insert(results.case9_last_line, { engine, n, ask(), ask() })
    end
    -- What is matched while a replacement is made does not count behind it, and it has its own line.
    local inside = {}
    _G.R289_case9 = function()
      table.insert(inside, ask())
      vim.fn.search("line 1", "nw")
      table.insert(inside, ask())
      vim.fn.substitute("ab", "a", function() table.insert(inside, ask()) return "" end, "")
      return "x"
    end
    vim.cmd([[silent! 4,7s/cd/\=v:lua.R289_case9()/]])
    table.insert(results.case9_last_line, { engine, inside, ask() })
    vim.cmd("bwipe!")
  end
  vim.o.regexpengine = 0
end

-- Case 10: a match that goes over lines and back: repeats, look-behind, groups in other lines,
-- marks and the Visual block, with both engines, in lines and in a string.
do
  results.case10_over_lines = {}
  local lines = {
    "foo bar", "foo bar", "", "aaa", "aab", "x\u{e9}\u{e9}\u{301}y \u{212a}el\u{17f}", "\tab  cd", "FOO Bar", "foo", "bar foo",
    "bar baz", "\u{5d0}\u{5b8}b \u{fb2f}b", "end\\", "ss s\u{17f} \u{17f}s", "",
  }
  local patterns = {
    [[\(foo bar\)\n\1]], [[\(foo\nbar\) \1]], [[\(foo\nbar foo\)\_.\{-}\1]], [[\(\w\+\)\_s\+\1]], [[\(a\+\)\n\1]],
    [[\(.\)\_.\{-1,}\1]], [[\(\_.\)\_.\1]], [[\(\(a\)\|b\)*\n\2]], [[\%(\(a\)\|\1b\)*]], [[\(b\|\1a\)*]],
    [[\_.\{-}end]], [[\_.*a]], [[\_.\{3,20}b]], [[\_.\{-3,20}b]], [[\_[a-f]\+o]], [[\_[^x]\{4,}x]], [[\_[^x]\{-4,}x]],
    [[\_s\+\S]], [[\_s\{-}F]], [[\_w*\n\_w\+]], [[\_k\+]], [[\_K\+]], [[\_i\+]], [[\_f\+]], [[\_p\+]], [[\_P\+]],
    [[\_d*\_u\+]], [[\_a\{2,}]], [[\_S\+]], [[\n\+\S]], [[\n*x]], [[a\{-1,}\n]], [[a\{2}]], [[a\{-,2}b]], [[\(a\n\?\)\{3,5}]],
    [[\(a\n\?\)\{-3,5}b]], [[\(foo\_s\)\@<=bar]], [[\(bar\n\)\@<=\S]], [[\(bar\n\)\@<!foo]], [[\(\_.\{3}\)\@<=a]],
    [[\(o\n\)\@3<=b]], [[\(\n\)\@1<=a]], [[\(foo.*\)\@4<!bar]], [[\(\(b\)ar\n\+\)\@<=.*\2]], [[\(a\@<=a\)\@<=b]],
    [[\(\(x\)\@<!a\n\)\@<=a]], [[\(foo\)\@=\_.\{5}]], [[\(foo\)\@!\_.\{4}]], [[\(foo\_.*\)\@>r]], [[\%'a\_.]],
    [[\%<'a\S]], [[\%>'a\_.]], [[\%<'b\S\_.\%>'a]], [[\%V\_.]], [[\%V\S\+]], [[\%#\_.*]], [[\%5l\_.\{4}]], [[\%>2c\S\n]],
    [[\%4v\S]], [[\%>5v\S]], [[\%$]], [[\_.\%$]], [[\%^\_.\{9}]], [[\<\S\+\>\n]], [[\<\K]], [[\k\>]], [[\u{e9}\+]], [[\u{e9}\u{301}]],
    [[x\u{e9}*]], [[\u{e9}\{-1,}y]], [[[\u{e9}]\+]], [[\%C\u{e9}\+]], [[\%u301]], [[kel]], [[kels]], [[ss]], [[\(s\)\1]],
    [[\(\k\)\1]], [[sf\|\Zss]], [[\Z\u{5d0}b]], [[\Zb\_.*\u{5d1}b]], [[\Z\(\u{e9}\)\1]], [[end\\]], [[[\\]\n]], [[\zs\n\zebar]],
    [[o\zs\_s*\zeb]], [[\_^b\_$\?]], [[foo\&.*\_$]], [[f\%[oo bar]\n]], [[\~\|~\|$]], [[\_.\{-}\(b\)\_.\{-}\1ar]],
  }
  for i, pattern in ipairs(patterns) do
    -- `\u{...}` stands for the character here.
    patterns[i] = pattern:gsub("\\u{(%x+)}", function(code) return vim.fn.nr2char(tonumber(code, 16)) end)
  end
  local buf = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_set_current_buf(buf)
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  vim.api.nvim_buf_set_mark(buf, "a", 4, 1, {})
  vim.api.nvim_buf_set_mark(buf, "b", 8, 3, {})
  vim.api.nvim_win_set_cursor(0, { 7, 1 })
  vim.cmd("normal! \22jj2l\27")
  local text = table.concat(lines, "\n")
  for engine = 1, 2 do
    vim.o.regexpengine = engine
    for _, ic in ipairs({ false, true }) do
      vim.o.ignorecase = ic
      for _, pattern in ipairs(patterns) do
        local ok, found = pcall(function()
          local places = {}
          for row = 1, #lines do
            vim.fn.cursor(row, 1)
            vim.fn.setpos("''", { 0, row, 1, 0 })
            places[row] = { vim.fn.searchpos(pattern, "cnW"), vim.fn.searchpos(pattern, "cneW"), vim.fn.searchpos(pattern, "bnW") }
          end
          return { places, vim.fn.matchlist(text, pattern), vim.fn.split(text, pattern), vim.fn.substitute(text, pattern, "<&,\\1>", "g") }
        end)
        table.insert(results.case10_over_lines, { engine, ic, pattern, ok, ok and found or "" })
      end
    end
  end
  vim.o.regexpengine = 0
  vim.o.ignorecase = false
  vim.cmd("bwipe!")
end

local f = assert(io.open(out_path, "w"))
f:write(vim.json.encode(results))
f:close()
vim.cmd("qa!")
"""


def run_editor(bin_path: str, is_rvi: bool, workdir: Path) -> dict:
    script = workdir / "suite.lua"
    out = workdir / "out.json"
    script.write_text(LUA_SUITE, encoding="utf-8")
    env = editor_env(bin_path)
    env["R289_OUT"] = str(out)
    subprocess.run(
        [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(script), "+qa!"],
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
        check=True,
    )
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else str(DEFAULT_RVI)
    if not Path(rvi_bin).is_file():
        print(f"FAIL regex_cache_reentrancy_parity: missing rvi binary at {rvi_bin}", file=sys.stderr)
        return 1
    nvim_bin = find_nvim()
    if nvim_bin is None:
        print("FAIL regex_cache_reentrancy_parity: nvim binary not found", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory(prefix="regex_cache_reentrancy_") as tmp:
        p = Path(tmp)
        (p / "nv").mkdir()
        (p / "rv").mkdir()
        nv = run_editor(nvim_bin, False, p / "nv")
        rv = run_editor(rvi_bin, True, p / "rv")

    failures = 0
    for key in sorted(nv.keys()):
        if nv[key] != rv.get(key):
            failures += 1
            print(f"FAIL {key}:", file=sys.stderr)
            print(f"  nvim: {json.dumps(nv[key])}", file=sys.stderr)
            print(f"  rvi : {json.dumps(rv.get(key))}", file=sys.stderr)

    if failures:
        print(f"FAIL regex_cache_reentrancy_parity ({failures}/{len(nv)} cases mismatched)", file=sys.stderr)
        return 1

    print(f"PASS regex_cache_reentrancy_parity ({len(nv)}/{len(nv)} reentrancy/cache cases == nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

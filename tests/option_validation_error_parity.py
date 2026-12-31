#!/usr/bin/env python3
"""Option validation error-code & message parity against official nvim.

Verifies 1:1 parity of every option parser/validator in
`crates/options/src/options/parse.rs` (`comments`, `complete`, `commentstring`,
`foldmarker`, `helplang`, `lispoptions`, `shellpipe`, `shellredir`,
`mousescroll`, `statusline`/`tabline`/`winbar`/`rulerformat`/`statuscolumn`,
`signcolumn`, `cursorlineopt`, `vartabstop`/`varsofttabstop`,
`filetype`/`syntax`/`keymap`, `formatoptions`, and `backupext`/`patchmode`),
including full 94-ASCII single-character sweeps.

Regression guard for P0 #10/50 (`comments` E525 vs E539 precedence).

Usage: option_validation_error_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean, NVIM_APPNAME=nvim through lua_env)
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _mode_harness import lua_env  # noqa: E402
from _editor_env import oracle_path

PROBE = r"""
local out = os.getenv('OPTERR_OUT')
local results = {}

local function record(key, fn)
  local ok, err = pcall(fn)
  if ok then
    results[key] = "OK"
  else
    local s = tostring(err)
    results[key] = s:match("(E%d+:.*)$") or s
  end
end

local matrix = {
  { "comments", {
    "", ",", ",,,", "%", "a", "a,b,c", "x,", ":", "___INVALID___",
    "n", "z:foo", "b:#,:", "b:#,a", "b:#,x,", "b:#,n", "b:#,", "na",
    " ", "  ", "n:12345678901234567,a", "n:123456789012\\,34,a",
    "b:foo, b:bar", "0:x", "-:x", "s1:/*,mb:*,ex:*/,://,b:#",
  }},
  { "complete", {
    "", ".", "w", "w^5", "w^", "w^a", "wx", "wx^a", "k/tmp/a\\,b",
    "k/tmp/a^3", "k/tmp/a^x", "s/tmp/a", "Ffoo", "Ffoo^2", ",,", ".,",
    ",.", "z", ". ,w", "o^10",
  }},
  { "commentstring", { "", "%s", "/* %s */", "foo", "%", "%d", "%%s", "%s%s" } },
  { "foldmarker", { "", "{{{,}}}", "{{{", ",}}}", "{{{,", ",", "a,b,c" } },
  { "helplang", { "", "en", "en,ja", "e", "en,", ",en", "eng", "en,j", "en,ja," } },
  { "lispoptions", { "", "expr:0", "expr:1", "expr:2", "foo", "expr:0,expr:1" } },
  { "shellpipe", { "", ">", "%s", "%%", "%%%s", "%s%s", "%d", "%", "2>&1| tee %s", "2>&1| tee %% %s" } },
  { "shellredir", { "", ">", "%s", "%%", "%s%s", "%d", "%" } },
  { "mousescroll", {
    "", "ver:3,hor:6", "ver:0", "hor:0", "ver:", "hor:", "ver:a",
    "ver:-1", "ver:3,ver:4", "foo:1", "ver:99999999999", "ver:3,", ",ver:3",
  }},
  { "statusline", {
    "", "%f", "%%", "%<", "%=", "%(", "%)", "%(%f%)", "%(%f", "%f%)",
    "%-10.20f", "%10*foo%*", "%{%}", "%{foo}", "%{foo", "{%}",
    "%{%foo%}", "%{%foo}", "%{%foo", "%z", "%", "%10", "%-10.", "%10.20",
  }},
  { "signcolumn", {
    "", "no", "yes", "yes:1", "yes:9", "yes:0", "yes:10", "auto",
    "auto:1", "auto:9", "auto:1-2", "auto:2-2", "auto:3-2", "auto:0-2",
    "auto:8-9", "auto:9-9", "auto:1-9", "auto:a-b", "number", "bad",
  }},
  { "cursorlineopt", {
    "", "line", "number", "screenline", "both", "line,number",
    "screenline,number", "line,screenline", "both,screenline",
    "line,", ",line", "bad", "line,bad",
  }},
  { "vartabstop", { "", "4", "4,8", ",4", "4,,8", "4,", "4,a", "a", "0" } },
  { "varsofttabstop", { "", "4", "4,8", ",4", "4,,8", "4,", "4,a", "a", "0" } },
  { "filetype", { "", "rust", "c.doxygen", "a_b-c", "a/b", "a b", "a:b" } },
  { "syntax", { "a/b", "a:b", "a b" } },
  { "keymap", { "a/b", "a:b", "a b" } },
  { "formatoptions", { "", "tcq", "z", "tcqz", "1" } },
  { "backupext", { "~", ".bak", "bak", "a/b", "a\\b", "a*b", "a?b", "a[b", "a<b", "a>b" } },
}

for _, group in ipairs(matrix) do
  local opt, vals = group[1], group[2]
  for i, v in ipairs(vals) do
    record(string.format("matrix.%s[%d]:%q", opt, i, v), function()
      vim.o[opt] = v
    end)
  end
end

-- All 94 printable ASCII chars for single-char & 2-char boundary sweeps
for code = 33, 126 do
  local ch = string.char(code)
  record("ascii.comments_1:" .. code, function() vim.o.comments = ch end)
  record("ascii.comments_2:" .. code, function() vim.o.comments = ch .. "x" end)
  record("ascii.complete_1:" .. code, function() vim.o.complete = ch end)
  record("ascii.stl_pct:" .. code, function() vim.o.statusline = "%" .. ch end)
  record("ascii.fo_1:" .. code, function() vim.o.formatoptions = ch end)
end

-- Additional statusline-family options
for _, opt in ipairs({ "tabline", "winbar", "rulerformat", "statuscolumn" }) do
  for _, v in ipairs({ "%f", "%z", "%{foo", "%{%}", "%(%f", "%f%)" }) do
    record("stl_family." .. opt .. ":" .. v, function() vim.o[opt] = v end)
  end
end

-- Messages that a callback makes itself, cut to 80 bytes by `:set` and to 1025 by a direct value
local tail = string.rep("z", 1200)
local made = {
  { "langmap", { "a", "ab;", "ab;cd", "a;" .. tail, "ab;c" .. tail, "\226\130\172" } },
  { "shada", { "", "'", "'10", "'10x", "!,z", "!", "'10,:", "'10,\1" } },
  { "guicursor", { "n", "n:ver", "n:ver0", "n:foo", "x-y:block", "n:block-Foo", tail,
    "n:block-Bad$Name/Other,all", "n:block-Bad$Name,all", "n:Bad$A/Bad$B", "n:Bad$A/Other", "n:Other/Bad$B", "n:/x", "n:x/", "n:a/b/c",
    "a:block-Bad$A/x-blinkon", "n:x-/y", "n:x,i:Bad$/y,v" } },
  { "keymap", { "nosuchkeymap" } },
  { "spelllang", { "en", "e/n", "nosuchlang" } },
  { "spellcapcheck", { "", "\\(", "[a" } },
  { "colorcolumn", { "", "80", "+1", "x", "80,", ",80" } },
  { "listchars", { "tab:x", "tab:abcd", "eol:ab", "foo:x", "leadtab:ab", "eol:\1" } },
  { "fillchars", { "vert:ab", "foo:x", "fold:", "vert:\1" } },
  { "operatorfunc", { "Foo", "function('nosuch')", "{" } },
  { "findfunc", { "Foo", "function('nosuch')" } },
  { "tagfunc", { "Foo", "function('nosuch')" } },
  { "completefunc", { "Foo", "function('nosuch')" } },
  { "thesaurusfunc", { "Foo", "function('nosuch')" } },
  { "quickfixtextfunc", { "Foo", "function('nosuch')" } },
  { "cedit", { "", "<C-Y>", "a", "abc" } },
  { "whichwrap", { "\1", "q" } },
}
for _, group in ipairs(made) do
  for i, v in ipairs(group[2]) do
    local name = "made." .. group[1] .. "[" .. i .. "]"
    record(name .. " value", function() vim.o[group[1]] = v end)
    record(name .. " :set", function()
      vim.cmd("set " .. group[1] .. "=" .. vim.fn.escape(v, ' |\\"'))
    end)
    record(name .. " :let", function() vim.cmd("let &" .. group[1] .. " = " .. vim.fn.string(v)) end)
  end
end

-- backupext / patchmode equality check (E589)
record("pair.backup_patch_eq1", function()
  vim.o.backupext = ".bak"
  vim.o.patchmode = "bak"
end)
record("pair.backup_patch_eq2", function()
  vim.o.backupext = "bak"
  vim.o.patchmode = ".bak"
end)
record("pair.backup_patch_ne", function()
  vim.o.backupext = ".bak"
  vim.o.patchmode = ".orig"
end)

-- The place of a value, its type and its name through the API, the old functions too, and terminal options
do
  local api = vim.api
  local function value(key, fn, ...)
    results["api." .. key] = vim.inspect({ pcall(fn, ...) })
  end
  local other = api.nvim_create_buf(true, false)
  vim.cmd('vsplit | wincmd p')
  local win = vim.fn.win_getid(vim.fn.winnr('#'))
  local places = {
    {}, { buf = 0 }, { buf = other }, { win = 0 }, { win = win }, { scope = 'local' }, { scope = 'global' },
    { buf = other, scope = 'local' }, { win = win, scope = 'global' }, { buf = other, scope = 'global' },
    { buf = 999 }, { win = 999 }, { win = win, buf = other }, { filetype = 'python' }, { filetype = 'python', buf = 0 },
  }
  local values = { true, 5, 'x', 'a\0b', '', 1.5, {}, vim.NIL }
  _G.option_events = {}
  vim.cmd([[autocmd OptionSet * lua table.insert(option_events, {vim.fn.expand('<amatch>'), vim.v.option_new, vim.v.option_old, vim.v.option_type, vim.api.nvim_get_current_buf()})]])
  for _, name in ipairs({ 'number', 'tabstop', 'statusline', 'undolevels', 'autoread', 'cmdheight', 'fileencodings', 'none', '', 'tabstop\0x', 't_Co' }) do
    for i, place in ipairs(places) do
      value(('get %q %d'):format(name, i), api.nvim_get_option_value, name, place)
      if not place.filetype then
        value(('info %q %d'):format(name, i), api.nvim_get_option_info2, name, place)
        for j, new in ipairs(values) do
          value(('set %q %d %d'):format(name, i, j), api.nvim_set_option_value, name, new, place)
          value(('after %q %d %d'):format(name, i, j), api.nvim_get_option_value, name, place)
        end
      end
    end
    value(('old info %q'):format(name), api.nvim_get_option_info, name)
    for kind, id in pairs({ buf = other, win = win }) do
      value(('old get %q %s'):format(name, kind), api['nvim_' .. kind .. '_get_option'], id, name)
      for j, new in ipairs(values) do
        value(('old set %q %s %d'):format(name, kind, j), api['nvim_' .. kind .. '_set_option'], id, name, new)
      end
    end
    value(('old global %q'):format(name), api.nvim_get_option, name)
  end
  vim.cmd('autocmd! OptionSet')
  results['api.events'] = vim.inspect(_G.option_events)
  for _, name in ipairs({ 't_Co', 't_xx', 'term', 'ttytype', 'none', 'ts', 'l:stl', 'g:ts' }) do
    value('expression ' .. name, vim.fn.eval, '&' .. name)
    value('let ' .. name, vim.cmd, 'let &' .. name .. " = '3'")
    value('setbufvar ' .. name, vim.fn.setbufvar, other, '&' .. name, 3)
  end
end

local f = assert(io.open(out, 'w'))
f:write(vim.json.encode(results))
f:close()
"""


def find_nvim() -> str | None:
    pinned = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
    if pinned.exists():
        return str(pinned)
    return oracle_path()


def detect_vimruntime(nvim_bin: str) -> str:
    p = subprocess.run(
        [nvim_bin, "--clean", "--headless", "-u", "NONE", "-i", "NONE",
         "-c", "lua io.write(vim.env.VIMRUNTIME or '')", "-c", "qa!"],
        capture_output=True, text=True, timeout=30,
    )
    return p.stdout.strip() if p.returncode == 0 else ""


def run_probe(binary: str, vimruntime: str) -> dict:
    with tempfile.TemporaryDirectory() as tmp:
        out_path = Path(tmp) / "out.json"
        probe_path = Path(tmp) / "probe.lua"
        probe_path.write_text(PROBE, encoding="utf-8")
        env = lua_env()
        env["OPTERR_OUT"] = str(out_path)
        if vimruntime:
            env["VIMRUNTIME"] = vimruntime
        p = subprocess.run(
            [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE",
             "-c", f"luafile {probe_path}", "-c", "qa!"],
            capture_output=True, text=True, timeout=60, env=env,
        )
        if p.returncode != 0:
            raise AssertionError(f"{binary} failed (rc={p.returncode}): {p.stderr}")
        return json.loads(out_path.read_text(encoding="utf-8"))


def main() -> int:
    rvi_bin = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    nvim_bin = find_nvim()
    if not nvim_bin:
        print("SKIP: nvim not found")
        return 0

    vimruntime = detect_vimruntime(nvim_bin)
    nv = run_probe(nvim_bin, vimruntime)
    rv = run_probe(rvi_bin, vimruntime)

    failures = []
    for key in sorted(set(nv) | set(rv)):
        if nv.get(key) != rv.get(key):
            failures.append(f"{key}: nvim={nv.get(key)!r} rvi={rv.get(key)!r}")

    if failures:
        print(f"FAIL: option_validation_error_parity ({len(failures)}/{len(nv)} mismatches)", file=sys.stderr)
        for line in failures[:25]:
            print(f"  {line}", file=sys.stderr)
        return 1

    print(f"PASS: option_validation_error_parity ({len(nv)}/{len(nv)} cases matched 1:1)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

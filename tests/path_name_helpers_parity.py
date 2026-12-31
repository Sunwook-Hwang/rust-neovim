"""File name parts are what nvim 0.12.6 makes of them: tails, heads, shortened directories, names
relative to a directory, and separators, for ASCII, Hangul and combining text.

Usage: path_name_helpers_parity.py [rvi-binary]
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
PROBE = r"""
local ffi = require('ffi')
ffi.cdef [[
char *path_tail(const char *); char *path_tail_with_sep(char *); const char *gettail_dir(const char *);
const char *invocation_path_tail(const char *, size_t *); void shorten_dir(char *);
int path_fnamencmp(const char *, const char *, size_t); bool add_pathsep(char *);
char *path_shorten_fname(char *, char *); char *path_try_shorten_fname(char *);
int after_pathsep(const char *, const char *); bool path_is_absolute(const char *);
int path_is_url(const char *); int path_with_url(const char *); bool path_has_wildcard(const char *);
]]
local C, out = ffi.C, {}
local function put(...) out[#out + 1] = vim.inspect({ ... }, { newline = '', indent = '' }) end
local root = vim.fn.getcwd()
local parts = { '', '/', '//', 'a', '.a', '..', '~', '.config', '한글', '한', 'e\204\129x', '/\204\129b', 'a:b', 'a b', 'c.vim',
  'http://x', ':x', '*', '[a]', '$H', '`l`', '\\d', 'long name', '\128\255', root, 'F' }
math.randomseed(77)
local names = { '' }
for _, one in ipairs(parts) do
  names[#names + 1] = one
  for _, two in ipairs(parts) do names[#names + 1] = one .. '/' .. two end
end
for _ = 1, 900 do
  local t = {}
  for i = 1, math.random(2, 6) do t[i] = parts[math.random(#parts)] end
  names[#names + 1] = table.concat(t, math.random(4) == 1 and '' or '/')
end
local mods = { ':t', ':h', ':h:h', ':p', ':p:h', ':.', ':~', ':~:.', ':r', ':e', ':t:r', ':h:t', ':p:.', ':p:h:h:t' }
local function buffer(name) return ffi.new('char[4096]', name) end
for _, name in ipairs(names) do
  local row = { name }
  for _, m in ipairs(mods) do row[#row + 1] = vim.fn.fnamemodify(name, m) end
  for _, trim in ipairs { 1, 2, 5 } do row[#row + 1] = vim.fn.pathshorten(name, trim) end
  row[#row + 1] = vim.fn.isabsolutepath(name)
  local text, size = buffer(name), ffi.new('size_t[1]', 0)
  local function at(p) return p == nil and -1 or tonumber(ffi.cast('const char *', p) - ffi.cast('const char *', text)) end
  row[#row + 1] = at(C.path_tail(text))
  row[#row + 1] = at(C.path_tail_with_sep(text))
  row[#row + 1] = at(C.gettail_dir(text))
  row[#row + 1] = at(C.invocation_path_tail(text, size)) .. ':' .. tonumber(size[0])
  row[#row + 1] = at(C.path_try_shorten_fname(text))
  for _, dir in ipairs { root, '/', 'a', '한글', '' } do
    row[#row + 1] = at(C.path_shorten_fname(text, buffer(dir)))
    for _, n in ipairs { 0, 1, 3, 500 } do
      local order = C.path_fnamencmp(text, buffer(dir), n)
      row[#row + 1] = order == 0 and 0 or order < 0 and -1 or 1
    end
  end
  for i = 0, math.min(#name, 6) do row[#row + 1] = C.after_pathsep(text, text + i) end
  row[#row + 1] = C.path_is_absolute(text)
  row[#row + 1] = C.path_is_url(text)
  row[#row + 1] = C.path_with_url(text)
  row[#row + 1] = C.path_has_wildcard(text)
  C.shorten_dir(text)
  row[#row + 1] = ffi.string(text)
  row[#row + 1] = C.add_pathsep(text)
  row[#row + 1] = ffi.string(text)
  put(unpack(row))
end
put('null', ffi.string(C.path_tail(nil)), C.path_try_shorten_fname(nil) == nil)
for _, d in ipairs { 'sub/deep', 'sub/other', '한글/깊은', 'tail///' } do put('mkdir', d, pcall(vim.fn.mkdir, d, 'p')) end
for _, f in ipairs { 'sub/deep/same.txt', 'sub/other/same.txt', '한글/깊은/same.txt', 'same.txt', 'sub/one.txt' } do vim.fn.writefile({ 'x' }, f) end
for _, path in ipairs { '.,,', '**', 'sub/**', root .. '/sub,' .. root .. '/한글/**', './sub/*' } do
  vim.o.path = path
  for _, ic in ipairs { false, true } do
    vim.o.fileignorecase = ic
    for _, pat in ipairs { '', 'same', 'SAME', 's', '한' } do put('find', path, ic, pat, vim.fn.getcompletion(pat, 'file_in_path')) end
    for _, f in ipairs { 'same.txt', 'one.txt', 'none' } do put('findfile', f, vim.fn.findfile(f), vim.fn.findfile(f, path, -1)) end
  end
  vim.o.fileignorecase = false
end
vim.o.showtabline, vim.o.columns, vim.o.lines = 2, 60, 12
for _, f in ipairs { root .. '/sub/deep/same.txt', '한글/깊은/same.txt', '/usr/nothing/here/file' } do
  vim.cmd('silent tabedit ' .. vim.fn.fnameescape(f))
  for _, dir in ipairs { root .. '/sub', root .. '/한글', '/', root } do
    vim.cmd.cd(dir)
    put('name', f, dir, vim.fn.bufname(), vim.fn.expand('%'), vim.fn.expand('%:.'), vim.api.nvim_eval_statusline('%f|%t|%F', {}).str:gsub(vim.pesc(root), ''))
  end
  vim.cmd('redraw!')
  local row = {}
  for i = 1, 60 do row[i] = vim.fn.screenstring(1, i) end
  put('tabline', table.concat(row))
end
vim.fn.writefile({ 'word', '낱말' }, 'plain')
for _, target in ipairs { 'xx', 'my_xx', 'xx.utf-8.spl', 'xx.ascii.spl', 'sub/yy.add', 'no/dir/zz' } do
  put('mkspell', target, pcall(vim.cmd, 'silent mkspell! ' .. target .. ' plain'))
end
put('files', vim.fn.sort(vim.fn.glob('**', true, true)))
vim.o.spellfile = root .. '/new/spell/en.utf-8.add'
put('spellgood', pcall(vim.cmd, 'silent spellgood rvimword'))
put(vim.o.runtimepath:gsub(vim.pesc(vim.env.VIMRUNTIME), 'RT'):gsub('[^,]*/lib/nvim', 'LIB'))
io.open(vim.env.OUT, 'wb'):write((table.concat(out, '\n'):gsub(vim.pesc(root), 'ROOT')))
vim.cmd('qa!')
"""


def run(binary: str, area: Path) -> list[str]:
    work = area / "work"
    work.mkdir(parents=True)
    (area / "probe.lua").write_bytes(PROBE.encode("utf-8", "surrogateescape"))
    env = editor_env(binary, area / "state", OUT=str(area / "out"), LANG="en_US.UTF-8")
    result = subprocess.run(
        [binary, "--clean", "-n", "--headless", "-S", str(area / "probe.lua")],
        cwd=work, env=env, capture_output=True, timeout=120, stdin=subprocess.DEVNULL,
    )
    out = area / "out"
    assert out.exists(), (binary, result.returncode, result.stderr[-600:])
    return out.read_text("utf-8", "surrogateescape").split("\n")


def main() -> int:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve())
    with tempfile.TemporaryDirectory() as raw:
        area, rows = Path(raw).resolve() / "area", []
        for editor in (pinned_nvim(), binary):  # one after the other, under the same names
            rows.append(run(editor, area))
            shutil.rmtree(area)
    expected, actual = rows
    assert len(expected) > 1500, len(expected)
    differences = [(a, b) for a, b in zip(expected, actual) if a != b]
    for a, b in differences[:5]:
        print("nvim", a[:900], "\nrvim", b[:900])
    assert not differences and len(expected) == len(actual), (len(differences), len(expected), len(actual))
    print(f"file name parts are nvim's in {len(expected)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

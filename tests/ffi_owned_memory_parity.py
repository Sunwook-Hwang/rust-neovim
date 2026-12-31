#!/usr/bin/env python3
"""The C functions of nvim that hand memory to and fro do the same through LuaJIT's `ffi.C` in rvim and in nvim 0.12.6.

Growing arrays, hash tables, registers and texts have one owner in rvim; a plugin that declares the C names still sees
the layout of C, may hand over the address of a key that lies in the table, and frees with `xfree` what it gets.

usage: ffi_owned_memory_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local ffi = require('ffi')
ffi.cdef [[
typedef struct { int len, maxlen, itemsize, growsize; void *data; } t_garray;
void ga_init(t_garray *, int, int); void ga_grow(t_garray *, int); void ga_clear(t_garray *);
void ga_clear_strings(t_garray *); char *ga_concat_strings(const t_garray *, const char *);
void ga_concat(t_garray *, const char *); void ga_concat_len(t_garray *, const char *, size_t);
void ga_append(t_garray *, uint8_t); void *ga_append_via_ptr(t_garray *, size_t);
typedef struct { uint32_t n_buckets, size, n_occupied, upper_bound, n_keys, keys_capacity; uint32_t *hash; } t_hash;
typedef struct { char *data; size_t size; } t_string;
typedef struct { t_hash h; int *keys; } t_set_int;
typedef struct { t_set_int set; t_string *values; } t_map_int;
typedef struct { t_hash h; const char **keys; } t_set_cstr;
typedef struct { t_set_cstr set; int *values; } t_map_cstr;
typedef struct { t_hash h; t_string *keys; } t_set_string;
typedef struct { t_set_string set; int *values; } t_map_string;
uint32_t mh_get_int(t_set_int *, int); uint32_t mh_put_int(t_set_int *, int, int *); uint32_t mh_delete_int(t_set_int *, int *);
uint32_t mh_find_bucket_int(t_set_int *, int, bool); void mh_rehash_int(t_set_int *);
t_string *map_put_ref_int_String(t_map_int *, int, int **, bool *); t_string map_del_int_String(t_map_int *, int, int *);
int *map_put_ref_cstr_t_int(t_map_cstr *, const char *, const char ***, bool *);
int *map_ref_cstr_t_int(t_map_cstr *, const char *, const char ***); int map_del_cstr_t_int(t_map_cstr *, const char *, const char **);
int *map_put_ref_String_int(t_map_string *, t_string, t_string **, bool *);
int *map_ref_String_int(t_map_string *, t_string, t_string **); int map_del_String_int(t_map_string *, t_string, t_string *);
uint32_t mh_get_String(t_set_string *, t_string); uint32_t mh_delete_String(t_set_string *, t_string *);
void *xmalloc(size_t); void *xmallocz(size_t); void xfree(void *); void *xmemdup(const void *, size_t); void *xmemdupz(const void *, size_t);
char *xstrdup(const char *); void *alloc_block(void); void free_block(void *);
typedef struct { t_string *lines; size_t count; int type; int width; uint64_t time; void *extra; } t_register;
t_register *get_yank_register(int, int);
t_register *get_y_register(int); t_register *get_y_previous(void); t_register *copy_register(int);
bool yank_register_mline(int, t_register **); const t_register *op_reg_get(char); void free_register(t_register *);
void update_yankreg_width(t_register *); int insert_reg(int, t_register *, bool); void do_put(int, t_register *, int, int, int);
char *get_reg_contents(int, int); char *get_expr_line_src(void); void set_expr_line(char *);
const void *op_reg_iter(const void *, const t_register *, char *, t_register *, bool *);
const void *op_global_reg_iter(const void *, char *, t_register *, bool *);
char *concat_fnames_realloc(char *, const char *, bool); bool add_pathsep(char *);
char *add_char2buf(int, char *); unsigned trans_special(const char **, size_t, char *, int, bool, bool *);
void shorten_dir(char *); void path_fix_case(char *); void vim_unescape_ks(char *);
]]
local C = ffi.C
local function say(...) io.write(table.concat(vim.tbl_map(tostring, { ... }), ' '), '\n') end
local function owned(text) local s = ffi.string(text) C.xfree(text) return s end

local ga = ffi.new('t_garray')
C.ga_init(ga, 1, 5)
local function show(name) say(name, ga.len, ga.maxlen, ga.itemsize, ga.growsize, ga.data == nil and 'none' or vim.inspect(ffi.string(ga.data, ga.maxlen))) end
show('init')
C.ga_concat(ga, nil) C.ga_concat(ga, '') C.ga_concat_len(ga, 'x', 0) show('nothing')
C.ga_concat(ga, 'one') show('one') C.ga_append(ga, 33) C.ga_append(ga, 0) C.ga_concat_len(ga, 'a\0b', 3) show('three')
C.ga_grow(ga, 40) show('room') C.ga_grow(ga, 0) show('same') C.ga_grow(ga, -1) C.ga_grow(ga, -2147483648) show('negative')
C.ga_clear(ga) show('clear')
C.ga_init(ga, ffi.sizeof('char *'), 2)
for _, sep in ipairs { '', ', ' } do say('join0', vim.inspect(owned(C.ga_concat_strings(ga, sep)))) end
for i, text in ipairs { 'alpha', '', 'gamma', 'delta' } do
  ffi.cast('char **', C.ga_append_via_ptr(ga, ffi.sizeof('char *')))[0] = C.xstrdup(text)
  say('join', i, ga.len, ga.maxlen, vim.inspect(owned(C.ga_concat_strings(ga, '::'))))
end
C.ga_clear_strings(ga) show('strings')

local set, status, key = ffi.new('t_set_int'), ffi.new('int[1]'), ffi.new('int[1]')
say('empty', C.mh_get_int(set, 3), C.mh_delete_int(set, nil))
local function hash(h) say('hash', h.n_buckets, h.size, h.n_occupied, h.upper_bound, h.n_keys, h.keys_capacity) end
for i = 1, 60 do local at = C.mh_put_int(set, i * 16, status) say('put', at, status[0]) end
hash(set.h)
say('again', C.mh_put_int(set, 32, status), C.mh_get_int(set, 960), C.mh_get_int(set, 7), C.mh_find_bucket_int(set, 32, false))
key[0] = 32 say('delete', C.mh_delete_int(set, key), key[0], set.keys[1])
say('delete stored', C.mh_delete_int(set, set.keys + 5), set.keys[5], C.mh_get_int(set, 96))
key[0] = 7 say('missing', C.mh_delete_int(set, key), key[0]) hash(set.h)
for i = 1, 60 do key[0] = i * 16 C.mh_delete_int(set, key) end
hash(set.h) say('reuse', C.mh_put_int(set, 5, status), status[0]) hash(set.h)
C.xfree(set.keys) C.xfree(set.h.hash)

local map, new, where = ffi.new('t_map_int'), ffi.new('bool[1]'), ffi.new('int *[1]')
for i = 1, 20 do
  local value = C.map_put_ref_int_String(map, i, where, new)
  say('map', i, where[0][0], new[0], value.data == nil, tonumber(value.size)) value.size = i * 10
end
C.map_put_ref_int_String(map, 4, nil, new) say('old', new[0])
say('del', tonumber(C.map_del_int_String(map, 4, key).size), key[0], tonumber(map.values[3].size), tonumber(C.map_del_int_String(map, 4, nil).size))

local words, cmap, smap = { 'a', 'bb', '', 'dddd', 'a\0b', 'long enough to be hashed by fours' }, ffi.new('t_map_cstr'), ffi.new('t_map_string')
local function str(text) return ffi.new('t_string', ffi.cast('char *', text), #text) end
local ckey, skey, cat, sat = ffi.new('const char *[1]'), ffi.new('t_string[1]'), ffi.new('const char **[1]'), ffi.new('t_string *[1]')
for i, word in ipairs(words) do
  C.map_put_ref_cstr_t_int(cmap, word, cat, new)[0] = i say('cstr', ffi.string(cat[0][0]), new[0])
  C.map_put_ref_String_int(smap, str(word), sat, new)[0] = i say('String', ffi.string(sat[0].data, sat[0].size), new[0])
end
for _, word in ipairs { 'bb', '', 'none', 'a\0b', 'a' } do
  local c, s = C.map_ref_cstr_t_int(cmap, word, cat), C.map_ref_String_int(smap, str(word), nil)
  say('ref', c ~= nil and c[0], s ~= nil and s[0], C.mh_get_String(smap.set, str(word)))
  say('del', C.map_del_cstr_t_int(cmap, word, ckey), C.map_del_String_int(smap, str(word), skey), cmap.set.h.size, smap.set.h.size)
end
skey[0] = str('dddd') say('delete', C.mh_delete_String(smap.set, skey), ffi.string(skey[0].data, skey[0].size), smap.set.h.size)

say('dup', vim.inspect(ffi.string(C.xmemdupz('a\0bc', 4), 5)), vim.inspect(ffi.string(C.xmemdup('a\0bc', 4), 4)), C.xmemdupz(nil, 0) ~= nil, C.xmemdup(nil, 0) ~= nil)
say('mallocz', ffi.cast('char *', C.xmallocz(9))[9])
local block = ffi.cast('char *', C.alloc_block()) block[4095] = 1 C.free_block(block)

local function register(name)
  local reg = C.get_yank_register(name:byte(), 0)
  local lines = {}
  for i = 0, tonumber(reg.count) - 1 do lines[#lines + 1] = ffi.string(reg.lines[i].data, reg.lines[i].size + 1) end
  say('register', name, reg.lines == nil, reg.type, reg.width, vim.inspect(lines))
end
register('z') vim.fn.setreg('z', { 'one', '', 'th\nree' }, 'l') register('z') vim.fn.setreg('z', 'more', 'a') register('z')
vim.fn.setreg('y', { 'a', 'bcd' }, 'b') register('y') vim.fn.setreg('y', {}) register('y')

vim.fn.setreg('a', { 'first', 'second' }, 'l') vim.fn.setreg('-', 'small') vim.fn.setreg('5', { 'x', 'yy' }, 'b')
local array, reg, regname, unnamed = ffi.new('t_register[37]'), ffi.new('t_register[1]'), ffi.new('char[1]'), ffi.new('bool[1]')
local function visit(name, call)
  local iter = nil
  repeat
    regname[0], unnamed[0] = 1, false
    iter = call(iter)
    say(name, regname[0], unnamed[0], reg[0].type, reg[0].width, tonumber(reg[0].count), reg[0].time ~= 0,
      ffi.string(reg[0].lines[0].data, reg[0].lines[0].size), iter ~= nil)
  until iter == nil
end
visit('global', function(iter) return C.op_global_reg_iter(iter, regname, reg, unnamed) end)
reg[0].count = 9 say('none', C.op_reg_iter(nil, array, regname, reg, unnamed) == nil, regname[0], tonumber(reg[0].count))
array[0], array[36] = C.get_yank_register(97, 0)[0], C.get_yank_register(45, 0)[0]
visit('array', function(iter) return C.op_reg_iter(iter, array, regname, reg, unnamed) end)

-- C has the register itself: it sees later changes, and what it writes is in the register.
local function record(name, r)
  local lines = {}
  for i = 0, (r.lines == nil and 0 or tonumber(r.count)) - 1 do
    lines[#lines + 1] = r.lines[i].data == nil and 'NULL' or ffi.string(r.lines[i].data, r.lines[i].size + 1)
  end
  say(name, r.lines == nil, r.type, r.width, vim.inspect(lines))
end
local live, first, previous = C.get_y_register(10), C.get_y_register(1), ffi.new('t_register *[1]')
record('live', live) say('place', live - first, C.op_reg_get(97) == live, C.get_yank_register(97, 0) == live)
vim.fn.setreg('a', 'changed') record('live', live) vim.fn.setreg('A', ' twice') record('live', live)
vim.fn.setline(1, 'text') vim.cmd('silent normal! "ayy') say('previous', C.get_y_previous() == live, C.get_y_previous() == first)
live.type = 2 live.width = 0 say('type', vim.fn.getregtype('a'):byte(1, -1)) C.update_yankreg_width(live) record('width', live)
live.lines[0].data[0] = 88 say('written', vim.inspect(vim.fn.getreg('a', 1, true)))
say('mline', C.yank_register_mline(97, previous), previous[0] == live, C.yank_register_mline(95, previous), previous[0] == nil)
vim.fn.setline(1, { 'one', 'two', 'three', 'four' })
for i = 1, 3 do vim.cmd('silent 1delete') record('shift' .. i, first) end record('second', C.get_y_register(2)) record('third', C.get_y_register(3))
say('numbered', vim.inspect(vim.fn.getreg('1')), vim.inspect(vim.fn.getreg('3')), C.get_y_previous() == first)
local copy = C.copy_register(97) vim.fn.setreg('a', { 'p', 'q' }, 'l') record('copy', copy) C.free_register(copy) record('freed', copy) C.xfree(copy)
C.do_put(0, live, 1, 1, 0) say('put', vim.inspect(vim.fn.getline(1, '$')))
C.free_register(live) record('empty', live) say('empty', vim.inspect(vim.fn.getreg('a')), vim.inspect(vim.fn.getregtype('a')))
C.set_expr_line(C.xstrdup('1 + 2')) say('expr', owned(C.get_expr_line_src()), owned(C.get_reg_contents(61, 0)), C.get_reg_contents(97, 0) == nil)

for _, case in ipairs { { 'dir', 'file' }, { 'dir/', 'file' }, { '', 'file' }, { 'dir', '' } } do
  for _, sep in ipairs { true, false } do say('concat', owned(C.concat_fnames_realloc(C.xstrdup(case[1]), case[2], sep))) end
end
local function changed(name, text, call)
  local buffer = ffi.new('char[8192]', text) local result = call(buffer) say(name, vim.inspect(ffi.string(buffer)), result)
end
for _, path in ipairs { '', '/', 'a', 'a/', '/usr/local/bin/x', '~/.config/nvim', 'über/ähre/x' } do
  changed('add', path, C.add_pathsep) changed('shorten', path, C.shorten_dir)
end
for _, path in ipairs { 'mixedcase.txt', 'MixedCase.TXT', 'nothing here', '' } do changed('case', path, C.path_fix_case) end
for _, keys in ipairs { '', 'plain', 'a\128\254Xb', '\128\254X', 'a\128\253\7b\128\254Xc', '\128' } do changed('unescape', keys, C.vim_unescape_ks) end
for _, char in ipairs { 0, 65, 128, 0xe9, 0x20ac, 0x1f600, -20733 } do
  local buffer = ffi.new('char[64]') local count = C.add_char2buf(char, buffer) - buffer say('char', char, count, vim.inspect(ffi.string(buffer, count)))
end
for _, name in ipairs { '<C-a>', '<S-F3>x', '<M-é>', '<none>', 'a' } do
  local buffer, from, simplified = ffi.new('char[64]'), ffi.new('const char *[1]', ffi.cast('const char *', name)), ffi.new('bool[1]')
  local count = C.trans_special(from, #name, buffer, 1, true, simplified)
  say('special', name, count, vim.inspect(ffi.string(buffer, count)), ffi.string(from[0]), simplified[0])
end
"""


def run(binary, text):
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory).resolve()
        (root / "MixedCase.txt").touch()
        script = root / "calls.lua"
        script.write_text(text)
        done = subprocess.run(
            [binary, "--clean", "-i", "NONE", "-n", "-l", str(script)],
            env=editor_env(binary, root),
            cwd=root,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=60,
        )
    return done.returncode, done.stdout.decode(errors="backslashreplace").splitlines()


def main(text=SCRIPT, least=150):
    ours, theirs = run(os.path.abspath(sys.argv[1]), text), run(str(oracle_path()), text)
    if theirs[0] != 0 or len(theirs[1]) < least:
        print("FAIL: the script does not run in nvim:", theirs[0], *theirs[1][-5:], sep="\n  ")
        return 1
    wrong = [(a, b) for a, b in zip(ours[1], theirs[1]) if a != b]
    for mine, other in wrong[:10]:
        print(f"  nvim: {other}\n  rvim: {mine}")
    if wrong or ours[0] != theirs[0] or len(ours[1]) != len(theirs[1]):
        print(f"FAIL: {len(wrong)} lines differ, exit {ours[0]}, {len(ours[1])} of {len(theirs[1])} lines", *ours[1][-3:], sep="\n  ")
        return 1
    print(f"PASS {len(theirs[1])} lines of calls through ffi.C")
    return 0


if __name__ == "__main__":
    sys.exit(main())

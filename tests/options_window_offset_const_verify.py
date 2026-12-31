"""Verify Phase 3B Wave 2 (options / value-window): OptionHost and WindowHost offset/scalar
fields became compile-time consts.

The consts live in `options/consts.rs` and `value/window/consts.rs`. Each const `NAME` replaces
the host field `name` (the field name in upper case). Its doc comment is the C expression the
initializer used to note next to the literal.

(a) Each converted field is gone from the Rust struct, the initializer and the C fixture struct.
(b) Each const is defined once, is used by a kernel in the scope files, and nothing reads the
    old field (`.name` on the host) any more.
(c) A C translation unit `_Static_assert`s every const against its C expression (`offsetof`,
    `sizeof`, enum values and macros from the upstream headers and the build's generated
    enums). Macros that are local to a `.c` file are read from that file. The counts of Rust
    arrays are not C expressions; the arrays are typed with the const, so rustc checks them.
The Rust layout probes (`reovim_options_layout` / `reovim_window_layout`) and their C layout
tests were retired in Phase 6M: both hosts are Rust-only statics with no C reader left.
"""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT/'crates/core/src'
NVIM = ROOT/'upstream/neovim/src/nvim'
FIXTURES = ROOT/'tests/retired_headers/nvim'
OUT = ROOT/'build/options-window-offset-const'

HOSTS = {
    'OptionHost': dict(struct='options.rs', init='options/retired.rs', consts='options/consts.rs',
                       scope=['options.rs', 'options', 'completion.rs', 'completion/boundary.rs'],
                       start='pub static REOVIM_OPTION_HOST: SyncWrap<OptionHost> = SyncWrap(OptionHost {',
                       header='reovim_options_defs.h', c_name='ReovimOptionHost'),
    'WindowHost': dict(struct='value/window.rs', init='value/window/eval_retired.rs',
                       consts='value/window/consts.rs',
                       scope=['value/window.rs', 'value/window', 'options.rs', 'options',
                              'completion.rs', 'completion/boundary.rs'],
                       start='pub static REOVIM_WINDOW_HOST: SyncHost = SyncHost(WindowHost {',
                       header='reovim_window_defs.h', c_name='ReovimWindowHost'),
}
# Consts whose value is the length of a Rust array: the array type names the const.
RUST_ARRAY = {
    'STATUS_ERROR_CAPACITY': ('options/retired.rs', 'STATUS_OPTION_ERROR'),
    'STRING_OPTION_COUNT': ('options/retired.rs', 'STRING_OPTION_INDICES'),
    'LIST_CHAR_TABLE_COUNT': ('options/retired.rs', 'LCS_TAB'),
    'FILL_CHAR_TABLE_COUNT': ('options/retired.rs', 'FCS_TAB'),
    'BUFFER_STRINGS_BEFORE_CINO_COUNT': ('options/retired.rs', 'BUFFER_STRINGS_BEFORE_CINO'),
    'BUFFER_STRINGS_AFTER_CINO_COUNT': ('options/retired.rs', 'BUFFER_STRINGS_AFTER_CINO'),
    'FUZZY_BLOCKED_COUNT': ('options/retired.rs', 'FUZZY_BLOCKED_CONTEXTS'),
    'STAR_LITERAL_COUNT': ('options/retired.rs', 'STAR_LITERAL_CONTEXTS'),
    'CMDLINE_KEY_RULE_COUNT': ('options/retired.rs', 'CMDLINE_KEY_RULES'),
}
# Macros and enumerators that are local to a .c file: name -> file under src/nvim.
C_LOCAL = {'FRACTION_MULT': 'window.c', 'WEE_CURWIN_INVALID': 'window.c',
           'WEE_TRIGGER_ENTER_AUTOCMDS': 'window.c', 'WEE_TRIGGER_LEAVE_AUTOCMDS': 'window.c'}
C_HEADERS = [
    'nvim/vim_defs.h', 'nvim/macros_defs.h', 'nvim/pos_defs.h', 'nvim/types_defs.h',
    'nvim/buffer_defs.h', 'nvim/option_defs.h', 'nvim/option_vars.h', 'nvim/window.h',
    'nvim/eval/window.h', 'nvim/ex_getln_defs.h', 'nvim/autocmd.h', 'nvim/autocmd_defs.h',
    'nvim/os/fs_defs.h', 'nvim/os/os_defs.h', 'nvim/runtime_defs.h', 'nvim/undo_defs.h',
    'nvim/decoration_defs.h', 'nvim/arglist_defs.h', 'nvim/mark_defs.h', 'nvim/regexp_defs.h',
    'nvim/memfile_defs.h', 'nvim/eval/typval_defs.h', 'nvim/cmdexpand_defs.h',
    'nvim/ex_cmds_defs.h', 'nvim/grid_defs.h', 'nvim/keycodes.h', 'nvim/highlight_defs.h',
    'nvim/eval/vars.h', 'nvim/state_defs.h', 'nvim/buffer.h', 'nvim/fileio.h', 'nvim/memline_defs.h',
    'nvim/cmdexpand.h', 'nvim/drawscreen.h', 'nvim/globals.h', 'nvim/getchar_defs.h', 'nvim/option.h',
    'nvim/mbyte_defs.h', 'nvim/viml/parser/expressions.h', 'nvim/fuzzy.h',
]

# How the kernels named each host: `h` in its own module, `h` / `w` / `(*h.windows)` elsewhere.
OWN_RECEIVERS = {'OptionHost': r'h|self|host\(\)', 'WindowHost': r'h|w|self|host\(\)'}
FOREIGN_RECEIVERS = {'OptionHost': r'h|self', 'WindowHost': r'w|\(\*h\.windows\)|\(\*\(\*h\)\.windows\)'}

failures = []


def check(cond, message):
    if not cond:
        failures.append(message)


def read(rel):
    return (SRC/rel).read_text()


def scope_texts(spec):
    for entry in spec['scope']:
        path = SRC/entry
        for p in sorted(path.rglob('*.rs')) if path.is_dir() else [path]:
            yield p, p.read_text()


all_consts = {}
for host, spec in HOSTS.items():
    text = read(spec['struct'])
    body = text.split('pub struct %s {' % host, 1)[1].split('\n}', 1)[0]
    init = read(spec['init']).split(spec['start'], 1)[1].split('\n});', 1)[0]
    header = (FIXTURES/spec['header']).read_text()
    c_struct = header.split('typedef struct %s {' % spec['c_name'], 1)[1].split('} %s;' % spec['c_name'], 1)[0]
    consts = re.findall(r'^/// `(.+)`\npub\(crate\) const (\w+): (usize|u32|i32|i64|i16) = (-?\d+);$',
                        read(spec['consts']), re.M)
    check(len(consts) == len(re.findall(r'\bconst\b', read(spec['consts']))),
          '%s: every const needs a `/// `C expression`` doc comment' % spec['consts'])
    texts = list(scope_texts(spec))
    for expr, name, ty, value in consts:
        field = name.lower()
        check((host, name) not in all_consts, 'const %s defined twice' % name)
        all_consts[(host, name)] = (expr, int(value))
        # (a) the field is gone everywhere
        check(not re.search(r'^\s*pub %s:' % field, body, re.M), '%s.%s still declared' % (host, field))
        check(not re.search(r'^\s*%s:' % field, init, re.M), 'initializer still fills %s.%s' % (host, field))
        check(not re.search(r'\b%s\b' % field, c_struct), '%s fixture keeps %s' % (spec['c_name'], field))
        # (b) used, and no reader of the old field is left in the scope files
        uses = sum(len(re.findall(r'\b%s\b' % name, t)) for _, t in texts)
        check(uses >= 2, '%s is never used' % name)
        for p, t in texts:
            own = p.is_relative_to(SRC/spec['struct'].removesuffix('.rs')) or p == SRC/spec['struct']
            receivers = OWN_RECEIVERS[host] if own else FOREIGN_RECEIVERS[host]
            for m in re.finditer(r'(?<![\w.])(?:%s)\.%s\b' % (receivers, field), t):
                failures.append('%s still reads %s.%s' % (p.relative_to(ROOT), host, field))
    fields = re.findall(r'^    pub (\w+):', body, re.M)
    print('%s: %d fields -> consts, %d remaining fields' % (host, len(consts), len(fields)))

# (c) Rust array counts are tied to the array types
for name, (rel, array) in RUST_ARRAY.items():
    check(('OptionHost', name) in all_consts, 'missing const %s' % name)
    check(re.search(r'static (?:mut )?%s: (?:SyncWrap<)?\[[^;\]]+; %s\]' % (array, name), read(rel)),
          '%s is not typed with %s' % (array, name))

# (c) C constants
if not failures:
    lines = ['#include <stddef.h>', '#include <stdbool.h>']
    lines += ['#include "%s"' % h for h in C_HEADERS]
    for name, path in C_LOCAL.items():
        source = (NVIM/path).read_text()
        m = re.search(r'^#\s*define %s\s+(.+?)\s*$' % name, source, re.M) or \
            re.search(r'^\s*%s\s*=\s*([^,\n]+?),?\s*(?://.*)?$' % name, source, re.M)
        check(m is not None, '%s does not define %s' % (path, name))
        if m:
            lines.append('#define %s (%s)' % (name, m.group(1)))
    for (host, name), (expr, value) in all_consts.items():
        if host == 'OptionHost' and name in RUST_ARRAY:
            continue
        lines.append('_Static_assert((%s) == %d, "%s::%s != %s");' % (expr, value, host, name, expr.replace('"', '')))
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'consts.c').write_text('\n'.join(lines) + '\n')
    flags = ['cc', '-std=gnu11', '-fsyntax-only', '-ferror-limit=0', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src']]
    result = subprocess.run(flags + [str(OUT/'consts.c')], capture_output=True, text=True)
    check(result.returncode == 0, 'C const check failed:\n' + result.stderr)

if failures:
    print('\n'.join(failures))
    sys.exit(1)
print('options/window offset consts verified: %d consts (%d checked against C)'
      % (len(all_consts), len(all_consts) - len(RUST_ARRAY)))

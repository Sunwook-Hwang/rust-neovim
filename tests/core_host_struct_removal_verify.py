"""Verify boundary batch 21, group h2: the host fields of the drawscreen / autocmd / option /
window ports that only held an offset, a scalar or the address of a global are compile-time
consts now, and the autocmd hosts that became empty are deleted.

For every const of `screen/consts.rs`, `options/refs.rs`, `value/window/refs.rs` and the batch
21 sections of the autocmd kernel files (the const is the old field name in upper case, its doc
comment the C initializer expression of that field):

(a) the field is gone from the Rust struct, its initializer, the Rust layout probe, the C
    fixture struct (`tests/retired_headers`) and every `offsetof` list of `tests/*.c`;
(b) the const is defined once and used outside its definition;
(c) a scalar const (an integer, a literal array or a named Rust const) is `_Static_assert`ed
    against its C expression: one C file per retired source (its REOVIM_RUST_CORE=ON prologue,
    the upstream headers and the build's generated enums) compiled with `cc -fsyntax-only`;
(d) an address const names the object its C expression names (`&sym`, `sym`, `(T)&sym`,
    `&sym.member`): `sym` (or its Rust spelling without the `reovim_` / file prefix) is a path
    segment of the Rust expression;
(e) the seven deleted autocmd hosts have no struct, static, `unsafe impl`, layout probe or
    host parameter left, their fixture structs are empty, and the fields of other hosts that
    pointed at them are gone; `resize_event` and `getter` are direct calls.
"""
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
NVIM = ROOT / 'upstream/neovim/src/nvim'
FIXTURES = ROOT / 'tests/retired_headers/nvim'
MARK = 'batch 21 h2'

AUTOCMD = {
    'MetadataHost': ('autocmd.rs', 'reovim_autocmd_metadata_defs.h'),
    'RegistryHost': ('autocmd/registry.rs', 'reovim_autocmd_registry_defs.h'),
    'GroupHost': ('autocmd/groups.rs', 'reovim_autocmd_groups_defs.h'),
    'RegistrationHost': ('autocmd/registration.rs', 'reovim_autocmd_registration_defs.h'),
    'ContextHost': ('autocmd/context.rs', 'reovim_autocmd_context_defs.h'),
    'EngineHost': ('autocmd/engine.rs', 'reovim_autocmd_engine_defs.h'),
    'ExecutionHost': ('autocmd/execution.rs', 'reovim_autocmd_execution_defs.h'),
    'DispatchHost': ('autocmd/dispatch.rs', 'reovim_autocmd_dispatch_defs.h'),
    'CommandHost': ('autocmd/commands.rs', 'reovim_autocmd_commands_defs.h'),
    'TriggerHost': ('autocmd/triggers.rs', 'reovim_autocmd_trigger_defs.h'),
}
DELETED = {'MetadataHost': 'reovim_autocmd_metadata_host', 'RegistryHost': 'reovim_autocmd_registry_host',
           'GroupHost': 'reovim_autocmd_group_host',
           'RegistrationHost': 'reovim_autocmd_registration_host',
           'ExecutionHost': 'reovim_autocmd_execution_host',
           'CommandHost': 'reovim_autocmd_command_host', 'TriggerHost': 'reovim_autocmd_trigger_host'}
DELETED_LAYOUTS = ['reovim_autocmd_groups_layout', 'reovim_autocmd_execution_layout',
                   'reovim_autocmd_commands_layout', 'reovim_autocmd_trigger_layout']
# Fields that pointed at a deleted host: dropped with it.
DROPPED = {'DispatchHost': ['groups'], 'RegistrationHost': ['groups'],
           'CommandHost': ['registration'], 'ExecutionHost': ['registration'],
           'EngineHost': ['execution'], 'ContextHost': ['command_host']}
# Consts renamed because the module already had an item of that name.
RENAMED = {'GROUP_DELETED': 'deleted'}

failures = []


def check(cond, message):
    if not cond:
        failures.append(message)


def read(rel):
    return (SRC / rel).read_text()


def struct_body(text, name):
    m = re.search(r'pub struct ' + name + r' \{\n(.*?)\n?\}', text, re.S)
    return m.group(1) if m else None


def static_body(text, start):
    i = text.find(start)
    if i < 0:
        return None
    return text[i:text.index('\n});' if start.endswith('(') or 'Sync' in start else '\n};', i)]


def consts_of(text):
    """[(doc, name, type, expr)] of the `pub(crate) const`s in `text` (cfg pairs: first)."""
    out, seen = [], set()
    for m in re.finditer(r'^/// `(.+?)`[^\n]*\n(?:#\[cfg\([^\n]*\]\n)?pub\(crate\) const (\w+): '
                         r'(.+?) =\s*(.*?);\n', text, re.M | re.S):
        if m.group(2) not in seen:
            seen.add(m.group(2))
            out.append((m.group(1), m.group(2), m.group(3), ' '.join(m.group(4).split())))
    return out


def c_fixture(header, c_name):
    text = (FIXTURES / header).read_text()
    m = (re.search(r'typedef struct ' + c_name + r' \{(.*?)\} ' + c_name + ';', text, re.S)
         or re.search(r'typedef struct \{((?:[^{}])*)\}\s*' + c_name + r'\s*;', text, re.S)
         or re.search(r'struct ' + c_name + r' \{(.*?)\};', text, re.S))
    body = re.sub(r'//[^\n]*|/\*.*?\*/', '', m.group(1), flags=re.S)
    names = set(re.findall(r'\(\s*\*\s*(\w+)\s*\)\s*\(', body))
    body = re.sub(r'\([^()]*\([^()]*\)\s*\)\s*\([^;]*\)', '', body)
    for decl in body.split(';'):
        for part in decl.split(','):
            mm = re.search(r'(\w+)\s*(?:\[[^\]]*\])?\s*$', part.strip())
            if mm and part.strip():
                names.add(mm.group(1))
    return names


C_TESTS = {p.name: p.read_text() for p in (ROOT / 'tests').glob('*.c')}


def on_build(path):
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(path)],
                          capture_output=True, text=True, check=True).stdout


def rust_value(expr, typ):
    """Integer value(s) of a scalar const expression, or None when it is not a scalar."""
    expr = expr.strip()
    if re.fullmatch(r'-?(0x[0-9a-fA-F]+|\d+)', expr):
        return [int(expr, 0)]
    if expr.startswith('[') and typ.startswith('['):
        return [int(x, 0) for x in re.findall(r'-?(?:0x[0-9a-fA-F]+|\d+)', expr)]
    m = re.fullmatch(r'(crate(?:::\w+)+)::(\w+)(?: as \w+)?', expr)
    if m and not typ.startswith('*') and typ != 'bool':
        rel = m.group(1)[len('crate::'):].replace('::', '/')
        path = SRC / (rel + '.rs')
        text = path.read_text()
        values = platform_consts(text)
        if m.group(2) in values:
            return [values[m.group(2)]]
        mm = re.search(r'const ' + m.group(2) + r': \w+ = (-?(?:0x[0-9a-fA-F]+|\d+));', text)
        return [int(mm.group(1), 0)] if mm else None
    return None


def platform_consts(text):
    """The `open_flags` consts of value/window/eval_retired.rs for this platform."""
    blocks = re.findall(r'#\[cfg\(any\(([^\n]*)\)\)\]\nmod open_flags \{(.*?)\n\}', text, re.S)
    want = 'macos' if sys.platform == 'darwin' else 'linux'
    values = {}
    for cfg, body in blocks:
        if want in cfg:
            for line in re.split(r'\n', body):
                mm = re.search(r'pub const (\w+): i32 = (-?(?:0x[0-9a-fA-F]+|0o[0-7]+|\d+));', line)
                if mm and mm.group(1) not in values:
                    values[mm.group(1)] = int(mm.group(2), 0)
    if values:
        values['O_WRONLY'] = 1
        values['BACKUP_PROBE_OPEN_FLAGS'] = (values['O_CREAT'] | values['O_WRONLY']
                                             | values['O_EXCL'] | values['O_NOFOLLOW'])
        values['PATCH_OPEN_FLAGS'] = values['O_CREAT'] | values['O_EXCL'] | values['O_NOFOLLOW']
    return values


def split_top(text):
    items, depth, cur = [], 0, ''
    for ch in text:
        depth += ch in '(['
        depth -= ch in ')]'
        if ch == ',' and depth == 0:
            items.append(cur.strip())
            cur = ''
        else:
            cur += ch
    return items + [cur.strip()]


def c_symbol(doc):
    """The object an address expression names (`&sym`, `sym`, `(T)&sym`, `&sym.member`)."""
    doc = re.sub(r'^\([^()]*\)\s*', '', doc.strip())
    m = re.fullmatch(r'&?\s*(\w+)((?:\.\w+)*)(?:\[\w+\])?', doc)
    if m and m.group(1).endswith('_host') and m.group(2):
        return m.group(2).rsplit('.', 1)[1]  # a field of another host table: its object
    return m.group(1) if m else None


def names_object(sym, expr):
    segments = {s.lower() for s in re.findall(r'\w+', expr)}
    words = sym.lower().split('_')
    variants = {'_'.join(words[i:]) for i in range(len(words)) if len(words) - i >= 2 or i == 0}
    return any(seg == v or (seg.endswith(v) and len(v) > 8) for seg in segments for v in variants)


HOSTS = [
    # struct, struct file, init file, init start, const texts, C fixture, C name, C source, marker
    ('ScreenHost', 'screen.rs', 'screen/retired.rs', 'pub static reovim_screen_host: ScreenHost',
     ['screen/consts.rs'], 'reovim_screen_defs.h', 'ReovimScreenHost', 'drawscreen.c',
     '#include "nvim/reovim_match_defs.h"\n'),
    ('OptionHost', 'options.rs', 'options/retired.rs',
     'pub static REOVIM_OPTION_HOST: SyncWrap<OptionHost> = SyncWrap(', ['options/refs.rs'],
     'reovim_options_defs.h', 'ReovimOptionHost', None, None),
    ('WindowHost', 'value/window.rs', 'value/window/eval_retired.rs',
     'pub static REOVIM_WINDOW_HOST: SyncHost = SyncHost(', ['value/window/refs.rs'],
     'reovim_window_defs.h', 'ReovimWindowHost', 'eval/window.c', None),
] + [(s, f, 'autocmd/retired.rs', 'pub static %s: %s' % (DELETED.get(s, 'reovim_autocmd_' + s[:-4].lower() + '_host'), s),
      [f], h, 'ReovimAutocmd' + s, 'autocmd.c', '#include "auevents_name_map.generated.h"\n')
     for s, (f, h) in AUTOCMD.items()]


def batch_consts(rel, struct):
    text = read(rel)
    if rel.startswith('autocmd'):
        marker = 'replaced `%s` fields (%s)' % (struct, MARK)
        if marker not in text:
            return []
        text = text.split(marker, 1)[1]
        text = text.split('\n// Compile-time values that replaced', 1)[0]
    return consts_of(text)


all_src = {p: p.read_text() for p in SRC.rglob('*.rs')}
asserts = {}       # C source -> [assert lines]
counts = {'fields': 0, 'scalar': 0, 'address': 0}
for struct, sf, init_file, start, const_files, header, c_name, c_source, _ in HOSTS:
    text = read(sf)
    body = struct_body(text, struct)
    init = static_body(read(init_file), start)
    fixture = c_fixture(header, c_name)
    consts = [c for rel in const_files for c in batch_consts(rel, struct)]
    check(consts or struct in ('ContextHost',), '%s: no batch 21 consts found' % struct)
    for doc, name, typ, expr in consts:
        field = RENAMED.get(name, name.lower())
        counts['fields'] += 1
        # (a) the field is gone everywhere
        if body is not None:
            check(not re.search(r'^\s*pub %s:' % field, body, re.M), '%s.%s still declared' % (struct, field))
        if init is not None:
            check(not re.search(r'^\s*%s\s*[:,]' % field, init, re.M), '%s.%s still initialized' % (struct, field))
        check('offset_of!(%s, %s)' % (struct, field) not in text, '%s probe reports %s' % (struct, field))
        check(field not in fixture, '%s.%s still in %s' % (c_name, field, header))
        for c, ct in C_TESTS.items():
            check(not re.search(r'offsetof\(\s*%s\s*,\s*%s\s*\)' % (c_name, field), ct),
                  '%s checks %s.%s' % (c, c_name, field))
        # (b) defined once, used
        own = ''.join(read(rel) for rel in const_files)
        defs = len(re.findall(r'pub\(crate\) const %s:' % name, own))
        uses = sum(len(re.findall(r'\b%s\b' % name, t)) for t in all_src.values())
        check(defs == (2 if name == 'SHELLSLASH' else 1), '%s defined %d times' % (name, defs))
        check(uses > defs, '%s is never used' % name)
        # (c) scalars against C, (d) addresses against the C object
        values = rust_value(expr, typ)
        if values is not None and c_source:
            items = split_top(doc[1:-1]) if doc.startswith('{') else [doc]
            check(len(items) == len(values), '%s: %d C items, %d values' % (name, len(items), len(values)))
            for i, (c, v) in enumerate(zip(items, values)):
                asserts.setdefault(c_source, []).append(
                    '_Static_assert((long long)(%s) == %dLL, "%s::%s[%d]");' % (c, v, struct, name, i))
            counts['scalar'] += 1
        elif typ.startswith('*') or typ.startswith('unsafe'):
            sym = c_symbol(doc)
            check(sym is not None and names_object(sym, expr),
                  '%s: `%s` does not name the object of `%s`' % (name, expr[:80], doc))
            counts['address'] += 1
        elif typ == 'bool':
            check(name == 'HAS_FILE_XATTR' and 'HAS_FILE_XATTR' in expr, '%s: unexpected bool' % name)
        else:
            check(c_source is None and values is not None, '%s: unchecked scalar `%s`' % (name, expr))
    for field in DROPPED.get(struct, []):
        if body is not None:
            check(not re.search(r'^\s*pub %s:' % field, body, re.M), '%s.%s still declared' % (struct, field))
        check(field not in fixture, '%s.%s still in %s' % (c_name, field, header))

# (c) compile the static asserts
prologues = {}
for _, _, _, _, _, _, _, c_source, marker in HOSTS:
    if c_source and c_source not in prologues:
        source = on_build(NVIM / c_source)
        if marker:
            prologue = source[:source.index(marker) + (len(marker) if 'match_defs' in marker else 0)]
        else:
            prologue = source[:source.index('#include "nvim/reovim_window_defs.h"')]
        prologue = ''.join(l for l in prologue.splitlines(keepends=True)
                           if 'generated.h' not in l and 'nvim/reovim_autocmd_' not in l)
        if c_source == 'autocmd.c':
            prologue += marker + ''.join('#include "nvim/%s"\n' % h for h in [
                'autocmd.h', 'map_defs.h', 'runtime_defs.h', 'cmdexpand_defs.h', 'event/loop.h',
                'grid_defs.h', 'eval/vars.h', 'eval.h', 'getchar_defs.h', 'eval/userfunc.h',
                'ex_docmd.h', 'api/private/defs.h', 'lua/executor.h', 'os/time_defs.h'])
        if c_source == 'eval/window.c':
            prologue += '#include <fcntl.h>\n#include <uv.h>\n'
        prologues[c_source] = prologue
flags = ['cc', '-std=gnu11', '-fsyntax-only', '-w', '-I/opt/homebrew/include',
         '-I/opt/homebrew/include/luajit-2.1']
flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                         'build/reovim/cmake.config', 'upstream/neovim/src',
                                         'tests/retired_headers']]
checked = 0
for c_source, lines in asserts.items():
    with tempfile.NamedTemporaryFile('w', suffix='.c', dir=ROOT / 'build', delete=False) as f:
        f.write(prologues[c_source] + '\n' + '\n'.join(lines) + '\n')
        path = f.name
    run = subprocess.run(flags + [path], capture_output=True, text=True)
    if run.returncode == 0:
        Path(path).unlink()
    errors = [l for l in run.stderr.splitlines() if 'error' in l]
    check(run.returncode == 0, '%s: %s' % (c_source, '\n'.join(errors[:10]) or run.stderr[-2000:]))
    checked += len(lines)

# (e) deleted autocmd hosts
autocmd_text = re.sub(r'//[^\n]*', '', ''.join(t for p, t in all_src.items() if 'autocmd' in p.as_posix()))
everything = ''.join(all_src.values())
for struct, static in DELETED.items():
    check(not re.search(r'\bstruct %s\b' % struct, autocmd_text), '%s still defined' % struct)
    check(not re.search(r'\bautocmd::\w+::%s\b|\b%s\b' % (struct, struct), autocmd_text),
          '%s still named in autocmd' % struct)
    check(not re.search(r'\b%s\b' % static, everything), '%s still referenced' % static)
    header = AUTOCMD[struct][1]
    check(not c_fixture(header, 'ReovimAutocmd' + struct), '%s fixture struct not empty' % struct)
for name in DELETED_LAYOUTS:
    check(name not in everything, '%s still exported' % name)
check('ui_call_grid_resize(1, width as i64, height as i64)' in read('screen.rs'),
      'screen_resize no longer calls ui_call_grid_resize directly')
check('execution::HandlerSource::new(' in read('autocmd/engine.rs'),
      'the engine no longer reads the handlers directly')

if failures:
    print('\n'.join(failures[:60]))
    sys.exit(1)
print('batch 21 h2 host removal verified: %d fields -> consts (%d scalar, %d address), '
      '%d C static asserts, %d deleted hosts' % (counts['fields'], counts['scalar'],
                                                  counts['address'], checked, len(DELETED)))

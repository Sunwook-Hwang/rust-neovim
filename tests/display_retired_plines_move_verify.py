"""Verify plines.c and move.c retirement under REOVIM_RUST_CORE (display batch 7, group y2).

(a) plines.c.o and move.c.o are absent from build/reovim and present in build/baseline.
(b) A C driver links the Rust host statics `reovim_plines_host`, `reovim_viewport_host`
    and `reovim_scroll_host` against libreovim_core.a and checks them field by field
    against the original C initializers (parsed from the REOVIM_RUST_CORE branch of the C
    files, field names from the reovim_*_defs.h headers): every scalar against its C
    expression (offsetof), every pointer against the address of the C symbol it named.
    Static callbacks that only forwarded to a C function of the same type are replaced
    by that function; the two that adapted a signature point to the Rust ports listed by
    `reovim_plines_native_callbacks` / `reovim_move_native_callbacks`. The file-scope
    cursorbind state is Rust-owned (non-null, distinct). The driver also re-checks the
    C files' constant assertions and the `pagescroll` scratch layout.
(c) Every function plines.c and move.c exported and every Rust table is defined by
    libreovim_core.a.

nvim/reovim_{viewport,scroll,mouse}_defs.h were deleted by the bridge-header removals
(PRs #381/#392), and nvim/reovim_plines_defs.h by #402 (Phase 2I Wave 3); `DELETED_HEADERS`
holds the last definitions of the plines, viewport and scroll host types (still the layout of
the Rust hosts), with pointers to host types whose headers went with them spelled
`const void *`.
"""
from pathlib import Path
import json
import re
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import link, nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / 'upstream/neovim/src/nvim'
LIBRARY = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/display-retired-plines-move'
FILES = ['plines.c', 'move.c']
HOSTS = {
    'reovim_plines_host': ('plines.c', 'ReovimPlinesHost', 'reovim_plines_defs.h'),
    'reovim_viewport_host': ('move.c', 'ReovimViewportHost', 'reovim_viewport_defs.h'),
    'reovim_scroll_host': ('move.c', 'ReovimScrollHost', 'reovim_scroll_defs.h'),
}
DELETED_HEADERS = {'reovim_plines_defs.h': '''#include "nvim/reovim_window_defs.h"
#include "nvim/reovim_text_defs.h"
#include "nvim/mbyte.h"
typedef struct ReovimPlinesHost {
 const void * cursor;
 const ReovimWindowHost * windows;
 const void * decorations;
 const ReovimTextHost * text;
 ReovimWidthOptions (*width_options)(void);
 uint32_t (*property)(int);
 char *(*showbreak)(void *);
 int (*breakindent)(void *,char *);
 bool (*virtual_active)(void *);
 bool (*printable)(int);
 bool (*diff_filler)(void);
 int (*diff_fill)(void *,int);
 bool (*fold)(void *,int,int *,int *,bool);
 const char *breakat;
 size_t win_list;
 size_t win_tab1;
 size_t win_eol;
 size_t win_linebreak;
 size_t win_breakindent;
 size_t buf_tabstop;
 size_t buf_vartabs;
} ReovimPlinesHost;
extern const ReovimPlinesHost reovim_plines_host;
''',
                   'reovim_viewport_defs.h': '''typedef struct ReovimScrollHost ReovimScrollHost;
typedef struct ReovimViewportHost {
 const void * windows;
 const void * cursor;
 const ReovimPlinesHost * text;
 const void * screen;
 const void * options;
 const int64_t * scrolljump;
 const ReovimScrollHost *scroll;
 size_t win_number;
 size_t win_relative_number;
 size_t win_statuscolumn;
 size_t win_sign_width;
 size_t win_valid;
 size_t win_valid_cursor;
 size_t win_valid_leftcol;
 size_t win_valid_skipcol;
 size_t win_viewport_invalid;
 size_t win_lines_valid;
 size_t win_lines;
 size_t win_topline_set;
 size_t win_smoothscroll;
 size_t win_list;
 size_t win_precedes;
 size_t win_cursorcolumn;
 size_t win_cursorline;
 size_t win_cursorline_flags;
 size_t win_cline_height;
 size_t win_cline_folded;
 size_t win_cline_row;
 size_t win_empty_rows;
 size_t win_filler_rows;
 size_t buf_modified;
 size_t buf_modified_top;
} ReovimViewportHost;
extern const ReovimViewportHost reovim_viewport_host;
''',
                   'reovim_scroll_defs.h': '''typedef struct { int line,filler,height; } ReovimLineOffset;
typedef struct ReovimScrollHost {
 const ReovimViewportHost *viewport;
 const void *motion;
 size_t win_botfill;
 int *dollar_column;
 const int64_t *side_scroll;
 const void *options;
 void (*normal_screen_move)(void *,int,int,bool);
 void (*normal_home)(void *);
 const void *expression;
 const void *mouse;
 const char *invalid_line_error;
 const int *mouse_dragging;
 void (*fold_adjust)(void *);
 void **cursorbind_previous_window;
 pos_T *cursorbind_previous_position;
 bool *visual_select;
 int (*diff_line)(void *,int);
} ReovimScrollHost;
extern const ReovimScrollHost reovim_scroll_host;
''',
                   'reovim_mouse_defs.h': ''}


def header_text(name):
    return DELETED_HEADERS[name] if name in DELETED_HEADERS else (NATIVE / name).read_text()


# Static C callbacks: the C function they forwarded to, or the Rust port.
CALLBACKS = {
    'reovim_plines_width_options': 'reovim_width_options',
    'reovim_plines_showbreak': 'get_showbreak_value',
    'reovim_plines_breakindent': 'get_breakindent_win',
    'reovim_plines_virtual': 'virtual_active',
    'reovim_plines_diff_fill': 'diff_check_fill',
    'reovim_plines_fold': 'reovim_plines_native_callbacks[0]',
    'reovim_scroll_normal_screen_move': 'reovim_move_native_callbacks[0]',
    'reovim_scroll_normal_home': 'nv_g_home_m_cmd',
    'reovim_scroll_fold_adjust': 'foldAdjustCursor',
    'reovim_scroll_diff_line': 'diff_get_corresponding_line',
}
# File-scope C state now owned by Rust.
STATE = {'reovim_cursorbind_previous_window', 'reovim_cursorbind_previous_position'}


def on_source(name):
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / name)],
                          check=True, capture_output=True, text=True).stdout


def split_top(text, sep=','):
    parts, depth, cur = [], 0, ''
    for c in text:
        if c in '({':
            depth += 1
        elif c in ')}':
            depth -= 1
        if c == sep and depth == 0:
            parts.append(cur.strip())
            cur = ''
        else:
            cur += c
    if cur.strip():
        parts.append(cur.strip())
    return parts


def struct_fields(header, kind):
    """[(field, is_pointer)] of a struct."""
    m = re.search(r'typedef struct ' + kind + r'\s*\{(.*?)\}\s*' + kind + ';', header, re.S)
    assert m, kind
    fields = []
    for decl in split_top(m[1], ';'):
        if '(*' in decl:
            fields += [(n, True) for n in re.findall(r'\(\*(\w+)\)', decl)]
            continue
        stars, name = re.fullmatch(r'.*?(\**)\s*(\w+)', ' '.join(decl.split())).groups()
        fields.append((name, bool(stars)))
    return fields


def initializers(sources):
    result = {}
    for symbol, (file, kind, header) in HOSTS.items():
        m = re.search(r'const ' + kind + r' ' + symbol + r'\s*=\s*\{(.*?)\};', sources[file], re.S)
        assert m, symbol
        values = {}
        for item in split_top(' '.join(m[1].split())):
            field, value = re.fullmatch(r'\.(\w+)\s*=\s*(.*)', item).groups()
            values[field] = value.strip()
        fields = struct_fields(header_text(header), kind)
        assert set(f for f, _ in fields) == set(values), (symbol, {f for f, _ in fields} ^ set(values))
        result[symbol] = [(f, p, values[f]) for f, p in fields]
    return result


def preamble(sources):
    includes = []
    for source in sources.values():
        includes += [line for line in source.splitlines()
                     if line.startswith('#include') and 'generated' not in line
                     and line not in includes]
    lineoff = re.search(r'typedef struct \{[^{}]*\} lineoff_T;', sources['move.c'], re.S)
    assert lineoff
    # The constant assertions the retired files made about values the Rust owners hardcode.
    asserts = re.findall(r'^(?:_Static_assert|typedef char reovim_plines_constants).*?;$',
                         '\n'.join(sources.values()), re.M | re.S)
    assert len(asserts) == 5, asserts
    lines = [i for i in includes if 'reovim_' not in i]
    lines.append(lineoff[0])
    for i in includes:
        if 'reovim_' in i:
            name = i.split('"')[1].split('/')[-1]
            lines.append(DELETED_HEADERS[name] if name in DELETED_HEADERS else i)
    # Hosts the initializers point at whose declarations went with the deleted headers.
    lines += [f'extern const char {n};' for n in
              ('reovim_screen_host', 'reovim_option_host', 'reovim_insert_motion_host',
               'reovim_option_lifecycle_host', 'reovim_mouse_host', 'reovim_decoration_host')]
    return '\n'.join(lines + asserts) + '\n'


def driver(sources, hosts):
    checks, state, used = [], {}, set()
    scalar = pointer = 0
    for symbol, fields in hosts.items():
        for field, is_pointer, value in fields:
            if not is_pointer:
                scalar += 1
                checks.append(f'CK({symbol},{field},{value})')
                continue
            pointer += 1
            name = re.sub(r'^\(\w+ \*+\)', '', value).lstrip('&')
            if name in STATE:
                state.setdefault(name, []).append(f'(const void *){symbol}.{field}')
                continue
            if name in CALLBACKS:
                used.add(name)
                value = CALLBACKS[name]
            checks.append(f'CP({symbol},{field},{value})')
    assert used == set(CALLBACKS), set(CALLBACKS) ^ used
    assert set(state) == STATE, STATE ^ set(state)
    for name, uses in state.items():
        checks.append(f'if(!{uses[0]}){{fprintf(stderr,"{name}: NULL\\n");bad++;}}')
    first = [uses[0] for uses in state.values()]
    checks.append(f'if({first[0]}=={first[1]}){{fprintf(stderr,"state aliasing\\n");bad++;}}')
    layout = ['sizeof(oparg_T)', '_Alignof(oparg_T)', 'sizeof(cmdarg_T)', '_Alignof(cmdarg_T)',
              'offsetof(cmdarg_T,oap)']
    checks += [f'CL({i},{e})' for i, e in enumerate(layout)]
    code = preamble(sources) + '#include <stdio.h>\n'
    code += ('extern const void *const reovim_plines_native_callbacks[1];\n'
             'extern const void *const reovim_move_native_callbacks[1];\n'
             'extern const size_t reovim_move_scratch_layout[5];\n')
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((unsigned long long)(H).F!=(unsigned long long)(E))'
             '{fprintf(stderr,"%s.%s: %llu != %s = %llu\\n",#H,#F,(unsigned long long)(H).F,#E,'
             '(unsigned long long)(E));bad++;}\n'
             '#define CL(I,E) if(reovim_move_scratch_layout[I]!=(E))'
             '{fprintf(stderr,"scratch layout %d != %s\\n",I,#E);bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += '\n'.join(checks)
    code += '\nif(!bad)puts("retired plines/move host values matched");return bad!=0;}\n'
    return code, scalar, pointer, sorted(state)


def exported_functions():
    names = []
    for file in FILES:
        header = ROOT / f'build/reovim/include/{file[:-2]}.h.generated.h'
        names += [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
                  if line.startswith('DLLEXPORT ')]
    return names


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for file in FILES:
        assert not list((ROOT / 'build/reovim').rglob(file + '.o')), f'{file} is still compiled'
        assert list((ROOT / 'build/baseline').rglob(file + '.o')), f'build/baseline lost {file}.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 24 + 41, len(functions)
    extra = ['reovim_plines_native_callbacks', 'reovim_move_native_callbacks',
             'reovim_move_scratch_layout']
    missing = [f for f in functions + list(HOSTS) + extra if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    sources = {file: on_source(file) for file in FILES}
    code, scalar, pointer, state = driver(sources, initializers(sources))
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src', 'tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    report = {'retired': FILES, 'functions': len(functions), 'hosts': len(HOSTS),
              'scalar_fields': scalar, 'pointer_fields': pointer, 'rust_state': state,
              'callbacks': len(CALLBACKS)}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

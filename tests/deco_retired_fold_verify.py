"""Verify fold.c retirement under REOVIM_RUST_CORE (decoration batch 3, group d1).

(a) fold.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links the four remaining Rust host statics `reovim_fold{,_control,_query,
    _mutation}_host` against libreovim_core.a and checks them field by field against the
    original C initializers (parsed from the REOVIM_RUST_CORE branch of fold.c, field names
    from `FOLD_HOST_TYPES`): every scalar against its C expression (offsetof, UPD_*,
    MODE_INSERT, FORWARD), every pointer against the address of the C symbol it named.
    Fields that named static C callbacks point to the Rust ports (listed by
    `reovim_fold_native_callbacks`); fields that named file-scope C state point to Rust
    state, pairwise distinct.
(c) Every function fold.c exported, every remaining host table and the callback list are
    defined by libreovim_core.a.

The bridge-header removals (PRs #381/#392) deleted nvim/reovim_fold{,_text}_defs.h and the
Rust-only `reovim_fold_{text,engine,marker}_host` tables (checked absent in (c));
`reovim_fold_finish_host` is now only a one-byte address placeholder (checked present).
Their fields no longer exist, so they are not compared. `FOLD_HOST_TYPES` is the last
definition of the four remaining host types from the deleted header, which is still the
layout Rust exports.
(d) A fold script (manual, indent, marker folds, fold errors, 'foldtext', :mkview)
    gives the same results in the Rust-core editor and the C baseline.
"""
from pathlib import Path
import json
import os
import re
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import link, nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / 'upstream/neovim/src/nvim'
LIBRARY = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/deco-retired-fold'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOSTS = {
    'reovim_fold_mutation_host': 'ReovimFoldMutationHost',
    'reovim_fold_query_host': 'ReovimFoldQueryHost',
    'reovim_fold_control_host': 'ReovimFoldControlHost',
    'reovim_fold_host': 'ReovimFoldHost',
}
RETIRED_HOSTS = ['reovim_fold_text_host', 'reovim_fold_engine_host', 'reovim_fold_marker_host']
PLACEHOLDER_HOSTS = ['reovim_fold_finish_host']
FOLD_HOST_TYPES = '''typedef struct {
 const ReovimArrayHost *arrays;
 bool *changed;const int *state;int insert_mode;
 size_t folds,manual,invalid,method,enabled,buffer,terminal;
} ReovimFoldHost;
extern const ReovimFoldHost reovim_fold_host;

typedef struct {
 const ReovimFoldHost *tree;
 win_T *const *current;char *const *foldclose;
 const linenr_T *invalid_top,*invalid_bottom,*previous_line;const int *previous_level;
 size_t foldlevel,minimum,cursor_line;
 void (*update)(win_T *,linenr_T,linenr_T);
 void (*changed_window)(win_T *);
 int (*screen_lines)(win_T *,linenr_T);
 void (*nofold_error)(void);
} ReovimFoldControlHost;
extern const ReovimFoldControlHost reovim_fold_control_host;

typedef struct ReovimFoldQueryHost {
 const ReovimFoldControlHost *control;
 win_T *const *first_window;
 size_t lines,lines_valid,line_count,next_window,scrollbind;
 linenr_T (*diff_line)(linenr_T,win_T *);
 void (*redraw)(int);
 int inverted;
} ReovimFoldQueryHost;
extern const ReovimFoldQueryHost reovim_fold_query_host;

typedef struct ReovimFoldMutationHost {
 const ReovimFoldQueryHost *query;
 const int *disabled;const bool *diff_redraw;bool *interrupted;
 void (*create_markers)(win_T *,pos_T,pos_T);
 void (*parse_markers)(win_T *);
 void (*delete_markers)(win_T *,fold_T *,bool,linenr_T);
 void (*update_engine)(win_T *,linenr_T,linenr_T);
 void (*redraw_window)(win_T *,int);
 void (*redraw_buffer)(buf_T *,int);
 void (*cursor_column)(win_T *);
 void (*changed_lines)(buf_T *,linenr_T,colnr_T,linenr_T,linenr_T,bool);
 void (*notify_lines)(buf_T *,linenr_T,int64_t,int64_t);
 void (*manual_error)(bool);
 void (*mark_cursor)(void);
 int not_valid,forward;
} ReovimFoldMutationHost;
extern const ReovimFoldMutationHost reovim_fold_mutation_host;
void reovim_fold_native_update(win_T *,linenr_T,linenr_T);
void reovim_fold_native_create_markers(win_T *,pos_T,pos_T);
void reovim_fold_native_parse_markers(win_T *);
void reovim_fold_native_delete_markers(win_T *,fold_T *,bool,linenr_T);
void reovim_fold_native_engine(win_T *,linenr_T,linenr_T);
'''
# Static C callbacks of fold.c and their Rust ports; the ports are listed, in this order,
# by the Rust static `reovim_fold_native_callbacks`.
CALLBACKS = {
    'reovim_fold_text_number': 0,
    'reovim_fold_text_string': 1,
    'reovim_fold_text_plural': 2,
    'reovim_fold_set_number': 3,
    'reovim_fold_marker_error': 4,
    'reovim_fold_manual_error': 5,
    'reovim_fold_nofold_error': 6,
    'foldlevelIndent': 7,
    'foldlevelExpr': 8,
    'foldlevelMarker': 9,
    'foldlevelSyntax': 10,
    'foldlevelDiff': 11,
}
# Callbacks only the retired hosts named.
RETIRED_CALLBACKS = {'reovim_fold_text_number', 'reovim_fold_text_string',
                     'reovim_fold_text_plural', 'reovim_fold_set_number',
                     'reovim_fold_marker_error', 'foldlevelIndent', 'foldlevelExpr',
                     'foldlevelMarker', 'foldlevelSyntax', 'foldlevelDiff'}
# File-scope C state now owned by Rust (foldstartmarkerlen, foldendmarker, foldendmarkerlen
# and reovim_fold_text_state were only named by the retired hosts).
STATE = {'fold_changed', 'invalid_top', 'invalid_bot', 'prev_lnum', 'prev_lnum_lvl'}


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'fold.c')],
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
    """[(field, is_pointer)] of a struct; array fields expand to one entry per element."""
    m = (re.search(r'struct ' + kind + r'\s*\{(.*?)\}', header, re.S)
         or re.search(r'typedef struct\s*\{([^{}]*?)\}\s*' + kind + ';', header, re.S))
    assert m, kind
    fields = []
    for decl in split_top(m[1], ';'):
        if '(*' in decl:
            fields += [(n, True) for n in re.findall(r'\(\*(\w+)\)', decl)]
            continue
        first, *rest = split_top(decl)
        typedef_pointer = first.split()[0] == 'LevelGetter'
        array = re.fullmatch(r'.*?(\w+)\[(\d+)\]', first)
        if array:
            fields += [(f'{array[1]}[{i}]', False) for i in range(int(array[2]))]
            continue
        stars, name = re.fullmatch(r'.*?(\**)\s*(\w+)', first).groups()
        fields.append((name, bool(stars) or typedef_pointer))
        for item in rest:
            stars, name = re.fullmatch(r'(\**)\s*(\w+)', item).groups()
            fields.append((name, bool(stars) or typedef_pointer))
    return fields


def initializers(source):
    header = FOLD_HOST_TYPES
    result = {}
    for symbol, kind in HOSTS.items():
        m = re.search(r'const ' + kind + r' ' + symbol + r'\s*=\s*\{(.*?)\};', source, re.S)
        assert m, symbol
        values = []
        for value in split_top(' '.join(m[1].split())):
            if value.startswith('{'):
                values += split_top(value[1:-1])
            else:
                values.append(value)
        fields = struct_fields(header, kind)
        assert len(values) == len(fields), (symbol, len(values), len(fields))
        result[symbol] = [(f, p, v) for (f, p), v in zip(fields, values)]
    return result


def local_types(source):
    """fold.c's own typedefs that reovim_fold_defs.h depends on."""
    found = [re.search(r'typedef struct \{[^{}]*\} fold_T;', source, re.S),
             re.search(r'typedef struct \{[^{}]*\} fline_T;', source, re.S),
             re.search(r'typedef void \(\*LevelGetter\)\(fline_T \*\);', source)]
    assert all(found)
    return '\n'.join(m[0] for m in found) + '\n'


def driver(source, hosts):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line
                and 'reovim_fold' not in line]
    checks, state, used = [], {}, set()
    scalar = pointer = 0
    for symbol, fields in hosts.items():
        for field, is_pointer, value in fields:
            if not is_pointer:
                scalar += 1
                checks.append(f'CK({symbol},{field},{value})')
                continue
            pointer += 1
            name = value.lstrip('&')
            if name in STATE:
                state.setdefault(name, []).append(f'(const void *){symbol}.{field}')
                continue
            if name in CALLBACKS:
                used.add(name)
                value = f'reovim_fold_native_callbacks[{CALLBACKS[name]}]'
            checks.append(f'CP({symbol},{field},{value})')
    assert used == set(CALLBACKS) - RETIRED_CALLBACKS, set(CALLBACKS) ^ used
    assert set(state) == STATE, STATE ^ set(state)
    for name, uses in state.items():
        # Non-null, and every table that shared the C object shares the Rust one.
        checks.append(f'if(!{uses[0]}){{fprintf(stderr,"{name}: NULL\\n");bad++;}}')
        checks += [f'if({u}!={uses[0]}){{fprintf(stderr,"{name}: not shared\\n");bad++;}}'
                   for u in uses[1:]]
    distinct = [uses[0] for uses in state.values()]
    checks += [f'if({a}=={b}){{fprintf(stderr,"state aliasing\\n");bad++;}}'
               for i, a in enumerate(distinct) for b in distinct[i + 1:]]
    code = '\n'.join(includes) + '\n#include <stdio.h>\n' + local_types(source)
    code += FOLD_HOST_TYPES
    code += f'extern const void *const reovim_fold_native_callbacks[{len(CALLBACKS)}];\n'
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((unsigned long long)(H).F!=(unsigned long long)(E))'
             '{fprintf(stderr,"%s.%s: %llu != %s = %llu\\n",#H,#F,(unsigned long long)(H).F,#E,'
             '(unsigned long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += '\n'.join(checks) + '\nif(!bad)puts("retired fold host values matched");return bad!=0;}\n'
    return code, scalar, pointer, sorted(state)


def exported_functions():
    header = ROOT / 'build/reovim/include/fold.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
function! s:err(cmd) abort
  let v:errmsg = ''
  silent! execute a:cmd
  return v:errmsg
endfunction
let r = []
execute 'edit ' . $FOLD_DIR . '/f.txt'
call setline(1, map(range(1, 30), '"line " . v:val'))
3,8fold
call add(r, [foldclosed(5), foldclosedend(5), foldlevel(5), foldtextresult(5)])
normal! 5Gzo
call add(r, [foldclosed(5), foldlevel(5)])
4,6fold
call add(r, [foldlevel(5), foldclosed(5), foldclosedend(5)])
normal! zR
call add(r, s:err('normal! 1Gzd'))
call add(r, s:err('normal! 5GzD'))
call add(r, [foldlevel(5), foldclosed(5)])
set foldmethod=indent shiftwidth=2
call setline(10, '  a')
call setline(11, '    b')
call setline(12, '    c')
call setline(13, '  d')
call add(r, map(range(9, 14), 'foldlevel(v:val)'))
call add(r, s:err('normal! 10Gzf2j'))
call add(r, s:err('normal! 10Gzd'))
normal! zM
call add(r, [foldclosed(11), foldclosedend(11), foldtextresult(11)])
set foldmethod=marker
call setline(15, 'x {{{1')
call setline(18, 'y }}}1')
call setline(20, 'z {{{')
call setline(22, '}}}')
call add(r, map(range(14, 23), 'foldlevel(v:val)'))
normal! zM
call add(r, [foldclosed(21), foldtextresult(15), foldtextresult(21)])
normal! zR
setlocal commentstring=#\ %s
normal! 25Gzf2j
call add(r, getline(24, 28))
normal! 25GzD
call add(r, getline(24, 28))
set foldtext=v:folddashes.'['.v:foldstart.'-'.v:foldend.':'.v:foldlevel.']'
normal! zM
call add(r, [foldtextresult(15), foldtextresult(21)])
set foldtext&
set foldmethod=expr foldexpr=getline(v:lnum)=~'line\ [12]'?1:0
call add(r, map(range(1, 30), 'foldlevel(v:val)'))
set foldmethod=manual
normal! zE
2,4fold
10,20fold
12,14fold
normal! 11Gzo
execute 'mkview! ' . $FOLD_DIR . '/view.vim'
call add(r, filter(readfile($FOLD_DIR . '/view.vim'), 'v:val =~# "fold\\|^\\d\\|normal"'))
normal! zE
call add(r, [foldlevel(3), foldlevel(12)])
execute 'source ' . $FOLD_DIR . '/view.vim'
call add(r, [foldlevel(3), foldlevel(12), foldclosed(3), foldclosed(11), foldclosed(13)])
normal! gg
call add(r, s:err('normal! zj'))
call add(r, line('.'))
normal! zk
call add(r, line('.'))
call writefile([json_encode(r)], $FOLD_OUT)
qa!
'''


def run_script():
    (OUT / 'folds.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), FOLD_DIR=str(directory),
                   FOLD_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S', str(OUT / 'folds.vim')],
                       env=env, check=True, timeout=60, capture_output=True)
        results[name] = json.loads((directory / 'out.json').read_text()
                                   .replace(str(directory), '<D>'))
    assert results['rust'] == results['c'], (results['rust'], results['c'])
    text = json.dumps(results['c'])
    assert 'E490' in text and 'E350' in text, text
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('fold.c.o')), 'fold.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('fold.c.o')), 'build/baseline lost fold.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 44, len(functions)
    missing = [f for f in functions + list(HOSTS) + PLACEHOLDER_HOSTS
               + ['reovim_fold_native_callbacks'] if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [h for h in RETIRED_HOSTS if h in defined]
    assert not revived, f'retired hosts defined again: {revived}'
    source = on_source()
    code, scalar, pointer, state = driver(source, initializers(source))
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    checks = run_script()
    report = {'retired': ['fold.c'], 'functions': len(functions), 'hosts': len(HOSTS),
              'scalar_fields': scalar, 'pointer_fields': pointer, 'rust_state': state,
              'callbacks': len(CALLBACKS), 'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

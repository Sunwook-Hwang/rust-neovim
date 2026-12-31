"""Verify eval/deprecated.c and eval/buffer.c retirement under REOVIM_RUST_CORE (batch 8, z1).

(a) eval/deprecated.c.o and eval/buffer.c.o are absent from build/reovim and present in
    build/baseline.
(b) A C driver links the Rust host static `reovim_buffer_host` against libreovim_core.a
    and checks it field by field against the original C initializer (parsed from the
    REOVIM_RUST_CORE branch of eval/buffer.c, field names from the host header): every
    scalar against its C expression (offsetof, sizeof), every pointer against the C
    expression it held. Fields that named static C callbacks point to the Rust ports
    (listed by `reovim_buffer_native_callbacks`). The driver repeats the files'
    compile-time checks and the constants the Rust ports hard-code.
(c) Every function the two files exported, the buffer host table and its callback list are
    defined by libreovim_core.a.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_{deprecated,buffer}_defs.h and
dropped `reovim_deprecated_host` / `reovim_deprecated_native_callbacks` from the Rust core
(checked absent in (c); the host fields no longer exist). `BUFFER_HOST_TYPE` is the last
`ReovimBufferHost` definition of the deleted header (still the layout of the Rust host),
with pointers to other host types spelled `const void *`.
(d) A script exercising the retired builtins gives the same results in the Rust-core
    editor and the C baseline.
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
OUT = ROOT / 'build/evalrpc-retired-z1'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
FILES = ['eval/deprecated.c', 'eval/buffer.c']
# symbol: (struct, header, retired file, callback list symbol, static C callbacks still in host)
HOSTS = {
    'reovim_buffer_host': (
        'ReovimBufferHost', 'reovim_buffer_defs.h', 'eval/buffer.c',
        'reovim_buffer_native_callbacks', []),
}
RETIRED = ['reovim_deprecated_host', 'reovim_deprecated_native_callbacks']
BUFFER_HOST_TYPE = '''typedef struct {
 const void * values;
 void * current_buf;
 void * first_buf;
 void * current_win;
 void * current_tab;
 void * first_tab;
 void * command_buf;
 bool * visual_active;
 int * swap_action;
 int * emsg_off;
 int * did_emsg;
 size_t buf_next;
 size_t buf_name;
 size_t buf_fullname;
 size_t buf_number;
 size_t buf_loaded;
 size_t buf_lines;
 size_t buf_listed;
 size_t buf_changed;
 size_t buf_nwindows;
 size_t buf_vars;
 size_t buf_last_used;
 size_t buf_wininfo_len;
 size_t buf_wininfo_data;
 size_t wininfo_window;
 size_t win_buffer;
 size_t win_next;
 size_t win_handle;
 size_t win_cursor_line;
 size_t tab_next;
 size_t tab_firstwin;
 void **first_win;
 size_t cob_window;
 size_t cob_aco;
 size_t cob_using;
 size_t cob_visual;
 size_t ref_buffer;
 size_t cob_size;
 const void *cursor;
 int *sync_once;
 const void *evaluator;
 const void *expression;
 size_t prompt_new_line,prompt_line,prompt_callback,prompt_interrupt;
 size_t prompt_text,prompt_column,win_cursor_column;
} ReovimBufferHost;
extern const ReovimBufferHost reovim_buffer_host;'''
BUFFER_HOST_TYPE += ('extern const char reovim_value_host, reovim_cursor_host, reovim_evaluator_host,'
                     ' reovim_expression_host;\n')
HEADERS = {'reovim_buffer_defs.h': BUFFER_HOST_TYPE}
# Constants the Rust ports hard-code.
CONSTANTS = [
    ('kChannelStdinPipe', 0), ('kChannelPartRpc', 3), ('kCallbackNone', 0),
    ('sizeof(Callback)', 16), ('sizeof(CallbackReader)', 64), ('sizeof(garray_T)', 24),
    ('offsetof(CallbackReader,self)', 16), ('offsetof(CallbackReader,buffer)', 24),
    ('offsetof(CallbackReader,eof)', 48), ('offsetof(CallbackReader,type)', 56),
    ('offsetof(garray_T,ga_growsize)', 12), ('ML_DEL_MESSAGE', 1), ('kExtmarkNoUndo', 2),
    ('offsetof(buf_T,changedtick_di.di_tv.vval.v_number)', 224), ('sizeof(cob_T)', 72),
]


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
    """{field: is_pointer} of a `typedef struct {...} kind;` (several declarators per line)."""
    m = re.search(r'typedef struct\s*\{([^{}]*?)\}\s*' + kind + ';', header, re.S)
    assert m, kind
    fields = {}
    for decl in split_top(m[1], ';'):
        for part in split_top(decl):
            if '(*' in part:
                fields.update((n, True) for n in re.findall(r'\(\*(\w+)\)', part))
                continue
            fields[re.search(r'(\w+)\s*$', part)[1]] = '*' in part
    return fields


def initializer(source, symbol, kind, header):
    m = re.search(r'const ' + kind + r' ' + symbol + r'\s*=\s*\{(.*?)\};', source, re.S)
    assert m, symbol
    values = {}
    for item in split_top(' '.join(m[1].split())):
        name, value = re.fullmatch(r'\.(\w+)\s*=\s*(.*)', item, re.S).groups()
        values[name] = value
    fields = struct_fields(HEADERS[header], kind)
    assert set(fields) <= set(values), (symbol, set(fields) - set(values))
    return [(f, p, values[f]) for f, p in fields.items()]


def driver(sources):
    includes, static_checks = [], []
    for source in sources.values():
        includes += [line for line in source.splitlines()
                     if line.startswith('#include') and 'generated' not in line
                     and line not in includes and 'reovim_deprecated_defs.h' not in line]
        static_checks += [line for line in source.splitlines()
                          if line.startswith('_Static_assert')]
    assert len(static_checks) == 3, static_checks
    cob = re.search(r'typedef struct \{[^{}]*\} cob_T;', sources['eval/buffer.c'], re.S)
    assert cob
    includes = [BUFFER_HOST_TYPE if 'reovim_buffer_defs.h' in line else line for line in includes]
    code = '\n'.join(includes) + '\n#include "nvim/channel.h"\n#include "nvim/memline.h"\n'
    code += '#include <stdio.h>\n' + cob[0] + '\n' + '\n'.join(static_checks) + '\n'
    checks = []
    scalar = pointer = 0
    for symbol, (kind, header, name, listed, callbacks) in HOSTS.items():
        if callbacks:
            code += f'extern const void *const {listed}[{len(callbacks)}];\n'
        used = set()
        for field, is_pointer, value in initializer(sources[name], symbol, kind, header):
            if not is_pointer:
                scalar += 1
                checks.append(f'CK({symbol},{field},{value})')
                continue
            pointer += 1
            if value in callbacks:
                used.add(value)
                value = f'{listed}[{callbacks.index(value)}]'
            checks.append(f'CP({symbol},{field},{value})')
        assert used == set(callbacks), set(callbacks) ^ used
    for expr, value in CONSTANTS:
        checks.append(f'if((long long)({expr})!={value}){{fprintf(stderr,"{expr} != {value}\\n");bad++;}}')
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((unsigned long long)(H).F!=(unsigned long long)(E))'
             '{fprintf(stderr,"%s.%s: %llu != %s = %llu\\n",#H,#F,(unsigned long long)(H).F,#E,'
             '(unsigned long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += '\n'.join(checks) + '\nif(!bad)puts("retired eval host values matched");return bad!=0;}\n'
    return code, scalar, pointer


def exported_functions():
    names = []
    for name in FILES:
        header = ROOT / 'build/reovim/include' / (name[:-2] + '.h.generated.h')
        names += [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
                  if line.startswith('DLLEXPORT ')]
    return names


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
let g:r = []
function! s:t(e) abort
  let v:errmsg = ''
  try
    let x = eval(a:e)
  catch
    let x = v:exception
  endtry
  call add(g:r, [a:e, x, v:errmsg])
endfunction
for e in ['last_buffer_nr()', 'rpcstop(9999)', 'rpcstop("x")', 'termopen("x", 1)',
      \ 'rpcstart("x", [1])', 'rpcstart(1)', 'rpcstart("")',
      \ 'bufexists(1)', 'buflisted(1)', 'bufloaded(1)', 'bufwinid(1)', 'bufwinnr(1)',
      \ 'bufadd("foo")', 'bufname(2)', 'bufloaded(2)', 'bufload(2)', 'bufloaded(2)',
      \ 'getbufoneline(1, 1)', 'setbufline(2, 1, ["p", "q", "r"])', 'getbufline(2, 1, "$")',
      \ 'appendbufline(2, 0, "z")', 'deletebufline(2, 2)', 'getbufline("foo", 1, "$")',
      \ 'getbufoneline(2, 3)', 'getbufinfo(2)[0].linecount', 'getbufinfo(2)[0].changed',
      \ 'getbufinfo({"buflisted": 1})->len()', 'bufnr("$")', 'bufnr("nosuch", 1)',
      \ 'setline(1, "k")', 'append(0, ["a", "b"])', 'getline(1, "$")', 'getline(99)',
      \ 'deletebufline(99, 1)', 'setbufline(99, 1, "x")', 'appendbufline(2, 99, "x")',
      \ 'deletebufline(2, 1, "$")', 'getbufline(2, 1, "$")', 'last_buffer_nr()']
  call s:t(e)
endfor
new | setlocal buftype=prompt
call prompt_setprompt('', '>> ')
call prompt_setcallback('', {t -> 0})
call prompt_setinterrupt('', {-> 0})
call add(g:r, [prompt_getprompt(''), getline(1, '$')])
call prompt_appendbuf('', ['hello', 'world'])
call add(g:r, getline(1, '$'))
call writefile([json_encode(g:r)], $Z1_OUT)
qa!
'''


def run_script():
    (OUT / 'builtins.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), Z1_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'builtins.vim')],
                       env=env, check=True, timeout=60, capture_output=True, cwd=directory)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], (results['rust'], results['c'])
    text = json.dumps(results['c'])
    assert 'E5010' in text and 'E903' in text and 'hello' in text, text
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name in FILES:
        obj = Path(name).name + '.o'
        assert not [p for p in (ROOT / 'build/reovim').rglob(obj) if 'eval' in p.parts], \
            f'{name} is still compiled'
        assert [p for p in (ROOT / 'build/baseline').rglob(obj) if 'eval' in p.parts], \
            f'build/baseline lost {name}.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 29, len(functions)
    lists = [v[3] for v in HOSTS.values()]
    missing = [f for f in functions + list(HOSTS) + lists if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [f for f in RETIRED if f in defined]
    assert not revived, f'retired symbols defined again: {revived}'
    sources = {name: on_source(name) for name in FILES}
    code, scalar, pointer = driver(sources)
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
    report = {'retired': FILES, 'functions': len(functions), 'hosts': len(HOSTS),
              'scalar_fields': scalar, 'pointer_fields': pointer,
              'callbacks': sum(len(v[4]) for v in HOSTS.values()),
              'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

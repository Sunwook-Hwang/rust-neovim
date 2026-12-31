"""Verify register.c retirement under REOVIM_RUST_CORE (boundary batch 12, group y3).

(a) register.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links the three Rust host statics (`reovim_register_host`,
    `reovim_register_controller_host`, `reovim_register_put_host`) against libreovim_core.a
    and checks them field by field against the original C initializers (parsed from the
    REOVIM_RUST_CORE branch of register.c, field names from the host headers): every scalar
    against its C expression (offsetof/EVENT_*/HLF_*), every pointer against the address of
    the C symbol it named, every string literal by content. Fields that named file-scope C
    state (`y_regs`, `y_previous`, `expr_line`, ...) point to distinct, zero-initialized Rust
    state. Batch 15 (v2) removed the controller/put headers from the patch (the driver
    reads them from tests/retired_headers) and three function pointers (REMOVED), whose
    targets the kernels now call directly. The driver repeats register.c's
    `_Static_assert`s and the yankreg_T size the Rust storage assumes.
(c) Every function register.c exported and every host table is defined by libreovim_core.a.
(d) A register script (yank/put of every motion type, append, numbered shift, black hole,
    recording, @-execution with line continuation, expression register, setreg()/getreg()/
    getregtype(), :put, :registers, CTRL-R, TextYankPost, errors) gives the same results in
    the Rust-core editor and the C baseline.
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
OUT = ROOT / 'build/input-retired-register'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOSTS = {
    'reovim_register_host': ('ReovimRegisterHost', 'reovim_input_register_defs.h'),
    'reovim_register_controller_host': ('ReovimRegisterControllerHost',
                                        'reovim_register_controller_defs.h'),
    'reovim_register_put_host': ('ReovimRegisterPutHost', 'reovim_register_put_defs.h'),
}
# Batch 15 (v2) deleted reovim_register_{controller,put}_defs.h from the patch (no compiled
# C file included them). Their last definitions live in tests/retired_headers, which
# tests/editing_input_layout.py checks against the Rust structs.
RETIRED_HEADERS = ROOT / 'tests/retired_headers'
# Function-pointer fields removed in batch 15 (v2) -> what register.c named. The kernels
# call those functions directly; (d) reaches each one (yank messages, CTRL-R / and
# CTRL-R CTRL-F on the command line).
REMOVED = {
    ('reovim_register_host', 'search_pattern'): 'last_search_pat',
    ('reovim_register_host', 'cursor_filename'): 'file_name_at_cursor',
    ('reovim_register_controller_host', 'plural'): 'reovim_register_plural',
}
# File-scope C state of register.c now owned by Rust: a zero object of its C type.
STATE = {'y_regs': 'yankreg_T zero[NUM_REGISTERS]', 'y_previous': 'yankreg_T *zero',
         'reovim_empty_register': 'yankreg_T zero', 'expr_line': 'char *zero',
         'reovim_register_expression_depth': 'int zero', 'execreg_lastc': 'int zero',
         'reovim_recording_name': 'int zero', 'reovim_yank_recursive': 'bool zero'}
CALLBACKS = set()
SCALAR = re.compile(r'offsetof\(.*\)|EVENT_\w+|HLF_\w+|\d+')


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'register.c')],
                          check=True, capture_output=True, text=True).stdout


def split_top(text, sep=','):
    parts, depth, cur, quoted = [], 0, '', False
    for c in text:
        if c == '"':
            quoted = not quoted
        elif not quoted and c in '({':
            depth += 1
        elif not quoted and c in ')}':
            depth -= 1
        if c == sep and depth == 0 and not quoted:
            parts.append(cur.strip())
            cur = ''
        else:
            cur += c
    if cur.strip():
        parts.append(cur.strip())
    return parts


def struct_fields(header, kind):
    """Field names of `typedef struct [tag] {...} kind;`, in order."""
    m = re.search(r'typedef struct\s*\w*\s*\{([^{}]*?)\}\s*' + kind + ';', header, re.S)
    assert m, kind
    names = []
    for decl in split_top(m[1], ';'):
        if '(*' in decl:
            names += re.findall(r'\(\*(\w+)\)', decl)
            continue
        names += [re.search(r'(\w+)\s*(\[\d+\])?\s*$', d)[1] for d in split_top(decl)]
    return names


def header_text(name):
    path = NATIVE / name
    return (path if path.exists() else RETIRED_HEADERS / 'nvim' / name).read_text()


def initializers(source):
    result = {}
    for symbol, (kind, header) in HOSTS.items():
        m = re.search(r'const ' + kind + r' ' + symbol + r'\s*=\s*\{(.*?)\n\};', source, re.S)
        assert m, symbol
        values = {}
        for item in split_top(' '.join(m[1].split())):
            name, value = re.fullmatch(r'\.(\w+)\s*=\s*(.*)', item, re.S).groups()
            values[name] = value
        for (owner, field), value in REMOVED.items():
            if owner == symbol:
                assert values.pop(field) == value, (symbol, field)
        fields = struct_fields(header_text(header), kind)
        assert set(values) == set(fields), (symbol, set(values) ^ set(fields))
        result[symbol] = [(f, values[f]) for f in fields]
    return result


def driver(source, hosts):
    # register.c's preamble: its includes and forward host declarations.
    preamble = source.split('static char *expr_line')[0]
    includes = [line for line in preamble.splitlines() if 'generated' not in line]
    static_checks = [line for line in source.splitlines() if line.startswith('_Static_assert')]
    assert len(static_checks) == 2, static_checks
    # File-scope `static const char x[] = N_("...")` messages are compared by content.
    literals = dict(re.findall(r'static const char (\w+)\[\]\s*=\s*N_\(("[^"]*")\);', source))
    assert len(literals) == 1, literals
    checks, state, used = [], {}, set()
    counts = {'scalar': 0, 'pointer': 0, 'string': 0}

    def field(symbol, name, value):
        value = literals.get(value, value)
        if value.startswith('{'):
            for i, item in enumerate(split_top(value[1:-1])):
                field(symbol, f'{name}[{i}]', item)
        elif value.startswith('"'):
            counts['string'] += 1
            checks.append(f'CS({symbol},{name},{value})')
        elif SCALAR.fullmatch(value):
            counts['scalar'] += 1
            checks.append(f'CK({symbol},{name},{value})')
        elif value.lstrip('&') in STATE:
            state.setdefault(value.lstrip('&'), []).append(f'(const void *){symbol}.{name}')
        elif value in CALLBACKS:
            used.add(value)
            checks.append(f'if({symbol}.{name}("1","n",1)[0]!=\'1\'||'
                          f'{symbol}.{name}("1","n",2)[0]!=\'n\'||'
                          f'{symbol}.{name}("1","n",0)[0]!=\'n\')'
                          f'{{fprintf(stderr,"{symbol}.{name}: plural\\n");bad++;}}')
        else:
            counts['pointer'] += 1
            checks.append(f'CP({symbol},{name},{value})')

    for symbol, fields in hosts.items():
        for name, value in fields:
            field(symbol, name, value)
    assert used == CALLBACKS, CALLBACKS ^ used
    assert set(state) == set(STATE), set(STATE) ^ set(state)
    addresses = []
    for name, uses in state.items():
        for use in uses[1:]:
            checks.append(f'if({uses[0]}!={use}){{fprintf(stderr,"{name}: aliases differ\\n");bad++;}}')
        checks.append(f'{{static const {STATE[name]}; if(!{uses[0]}||memcmp({uses[0]},&zero,'
                      f'sizeof zero)){{fprintf(stderr,"{name}: NULL or not zero\\n");bad++;}}}}')
        addresses.append(uses[0])
    for i, a in enumerate(addresses):
        for b in addresses[i + 1:]:
            checks.append(f'if({a}=={b}){{fprintf(stderr,"state overlaps\\n");bad++;}}')
    # The 39 registers must not overlap the other Rust state.
    regs = state['y_regs'][0]
    for name, uses in state.items():
        if name != 'y_regs':
            checks.append(f'if((const char *){uses[0]}>=(const char *){regs}&&(const char *){uses[0]}'
                          f'<(const char *){regs}+NUM_REGISTERS*sizeof(yankreg_T))'
                          f'{{fprintf(stderr,"{name} inside y_regs\\n");bad++;}}')
    code = '\n'.join(includes) + '\n#include <stdio.h>\n#include <string.h>\n'
    code += '\n'.join(static_checks) + '\n'
    code += ('_Static_assert(sizeof(yankreg_T)==40&&_Alignof(yankreg_T)==8&&NUM_REGISTERS==39,'
             '"Rust YankRegister storage");\n')
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((unsigned long long)(H).F!=(unsigned long long)(E))'
             '{fprintf(stderr,"%s.%s: %llu != %s = %llu\\n",#H,#F,(unsigned long long)(H).F,#E,'
             '(unsigned long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             '#define CS(H,F,E) if(!(H).F||strcmp((H).F,E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += '\n'.join(checks) + '\nif(!bad)puts("retired register host values matched");return bad!=0;}\n'
    return code, counts, sorted(state)


def exported_functions():
    header = ROOT / 'build/reovim/include/register.h.generated.h'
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
call add(r, [s:err('normal! @@'), s:err('@$'), s:err('@:')])
let g:yanked = []
autocmd TextYankPost * call add(g:yanked, [v:event.operator, v:event.regname,
      \ v:event.regtype, v:event.regcontents, v:event.inclusive])
call setline(1, ['alpha beta', 'gamma delta', 'epsilon', 'zeta eta theta', ''])
normal! gg"ayiw"Ayy"byj
call add(r, [getreg('a'), getregtype('a'), getreg('b', 1, 1), getregtype('b')])
execute "normal! gg0\<C-V>jl\"cy"
call add(r, [getreg('c', 1, 1), getregtype('c')])
normal! 3Gdd4Gdw
call add(r, map(range(1, 9), 'getreg(v:val)'))
call add(r, [getreg('-'), getreg('"'), getreg('0')])
normal! gg"_dd
call add(r, [getline(1, '$'), getreg('"')])
normal! gg"bp"cP
execute "normal! G\"ap"
call add(r, getline(1, '$'))
normal! gg3"bp
call add(r, getline(1, '$'))
call setreg('d', ['x', 'yy'], 'b3')
call add(r, [getregtype('d'), getreg('d', 1, 1)])
call setreg('e', "one\ntwo\n")
call setreg('E', 'three')
call add(r, [getreg('e'), getregtype('e')])
call setreg('f', 'v', 'al')
call add(r, getregtype('f'))
let @/ = 'gam'
call add(r, [@/, getreg('/'), getregtype('/')])
call add(r, s:err("call setreg('/', ['a', 'b'])"))
let @= = '6*7'
call add(r, [@=, getreg('=', 1)])
put ='expr'
call add(r, getline('.'))
call feedkeys('qgxq', 'xt')
call add(r, [getreg('g'), reg_recorded()])
call setreg('h', ["let g:h = 1", "\\ + 41"], 'l')
@h
call add(r, get(g:, 'h', 0))
call setreg('i', "Ainserted\<Esc>")
normal! gg@i
call add(r, getline(1))
normal! @@
call add(r, getline(1))
call feedkeys("O\<C-R>a\<C-R>\<C-R>e\<Esc>", 'xt')
call add(r, getline(1, 3))
call add(r, s:err('normal! "%p'))
call add(r, s:err('@q'))
call add(r, s:err('display'))
call add(r, s:err('normal! "$p'))
call add(r, split(execute('registers abcdefghi-'), "\n"))
call add(r, split(execute('display "'), "\n"))
let regs = []
for n in ['a', 'b', 'c', 'd', '"', '0', '1', '-', '/', '=', ':', '.']
  call add(regs, [n, getreginfo(n)])
endfor
call add(r, regs)
call setreg('a', {'regcontents': ['r1', 'r2'], 'regtype': 'V', 'isunnamed': v:true})
call add(r, [getreg('"'), getreginfo('a')])
2,3yank j
call add(r, [getreg('j', 1, 1), getregtype('j')])
call add(r, g:yanked)
call add(r, [getreg('#'), getreg('%') != '', getreg('_')])
autocmd! TextYankPost
set report=0
call add(r, [execute('normal! yy'), execute('normal! 2yy'), execute('2,3yank k')])
call setline(1, 'some/path.txt more')
normal! gg0
call feedkeys(":let g:cf = '\<C-R>\<C-F>'\<CR>", 'xt')
call feedkeys(":let g:sp = '\<C-R>/'\<CR>", 'xt')
call add(r, [g:cf, g:sp])
call writefile([json_encode(r)], $REGISTER_OUT)
qa!
'''


def run_script():
    (OUT / 'register.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'),
                   REGISTER_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'register.vim'), str(directory / 'r.txt')],
                       env=env, check=True, timeout=60, capture_output=True)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], (results['rust'], results['c'])
    text = json.dumps(results['c'])
    assert 'E883' in text and 'E748' in text and 'E354' in text, text
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('register.c.o')), 'register.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('register.c.o')), 'build/baseline lost register.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 40, len(functions)
    missing = [f for f in functions + list(HOSTS) if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    source = on_source()
    code, counts, state = driver(source, initializers(source))
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src',
                                             'tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    checks = run_script()
    report = {'retired': ['register.c'], 'functions': len(functions), 'hosts': len(HOSTS),
              'scalar_fields': counts['scalar'], 'pointer_fields': counts['pointer'],
              'string_fields': counts['string'], 'rust_state': state,
              'callbacks': len(CALLBACKS), 'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

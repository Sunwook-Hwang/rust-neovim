"""Verify textformat.c retirement under REOVIM_RUST_CORE (text batch 4, group t3).

(a) textformat.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links libreovim_core.a and checks the constants the ported callbacks pass to
    C (`reovim_textformat_native_constants`) against FORWARD, INDENT_SET, SIN_CHANGED,
    UPD_*, BL_*, kOptFormatexpr, OPT_LOCAL and VV_*.
(c) Every function textformat.c exported and the constant list are defined by
    libreovim_core.a; the retired host table and callback list are not.
(d) A formatting script (gq/gw, auto-wrap with comments and numbered lists, 'fo' a/2/n/w,
    'formatexpr', :join via auto-format) gives the same results in the Rust-core editor
    and the C baseline.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_textformat_defs.h and dropped
`reovim_textformat_host` / `reovim_textformat_native_callbacks` from the Rust core (the ports
call each other directly now), so there are no host fields or callback addresses left to
compare with the C initializer.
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
OUT = ROOT / 'build/text-retired-textformat'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
RETIRED = ['reovim_textformat_host', 'reovim_textformat_native_callbacks']
# C expressions of the constants, in the order of `reovim_textformat_native_constants`.
CONSTANTS = ['FORWARD', 'INDENT_SET', 'SIN_CHANGED', 'UPD_VALID', 'UPD_INVERTED',
             'BL_WHITE | BL_FIX', 'kOptFormatexpr', 'OPT_LOCAL', 'VV_LNUM', 'VV_COUNT', 'VV_CHAR']


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'textformat.c')],
                          check=True, capture_output=True, text=True).stdout


def driver(source):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line
                and ('"' not in line or (NATIVE.parent / line.split('"')[1]).exists())]
    checks = [f'CC({i},{expr})' for i, expr in enumerate(CONSTANTS)]
    code = '\n'.join(includes) + '\n#include <stdio.h>\n'
    code += f'extern const long long reovim_textformat_native_constants[{len(CONSTANTS)}];\n'
    code += ('static int bad;\n'
             '#define CC(I,E) if(reovim_textformat_native_constants[I]!=(long long)(E))'
             '{fprintf(stderr,"constant %d: %lld != %s = %lld\\n",I,'
             'reovim_textformat_native_constants[I],#E,(long long)(E));bad++;}\n'
             'int main(void){\n')
    code += '\n'.join(checks) + ('\nif(!bad)puts("retired textformat constants matched");'
                                 'return bad!=0;}\n')
    return code


def exported_functions():
    header = ROOT / 'build/reovim/include/textformat.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
let r = []
function! s:snap() abort
  call add(g:r, [getline(1, '$'), getpos('.')])
endfunction
let g:r = r
set textwidth=30
call setline(1, [repeat('alpha beta ', 8), '', 'one two three four five six seven eight nine ten eleven'])
normal! gggqG
call s:snap()
%delete _
setlocal formatoptions=tcqn2 autoindent
call setline(1, ['1. a numbered item that wraps over the textwidth of thirty', '   second line'])
normal! gqip
call s:snap()
%delete _
setlocal comments=:// formatoptions=tcq
call setline(1, '// a comment that is long enough to wrap after the textwidth')
normal! gqq
call s:snap()
%delete _
setlocal formatoptions=tcro
execute "normal! i// typed comment text that keeps going past the margin\<Esc>"
call s:snap()
%delete _
setlocal formatoptions=tw2
call setline(1, ['  first line of a para ', 'second line of it ', '', 'next'])
normal! ggwgap
call s:snap()
%delete _
setlocal formatoptions=ta
execute "normal! iauto formatted paragraph text that wraps\<Esc>"
execute "normal! 0iX\<Esc>"
call s:snap()
%delete _
function! Fex() abort
  call add(g:r, [v:lnum, v:count, v:char])
  call setline(v:lnum, toupper(getline(v:lnum)))
  return 0
endfunction
setlocal formatexpr=Fex() formatoptions=tcq
call setline(1, ['abc def', 'ghi'])
normal! gqj
call s:snap()
setlocal formatexpr=
setlocal textwidth=0 wrapmargin=0
call add(r, [&textwidth])
call setline(1, [repeat('x ', 60)])
normal! gqq
call s:snap()
setlocal paste
call add(r, execute('echo &formatoptions'))
setlocal nopaste
call writefile([json_encode(r)], $FMT_OUT)
qa!
'''


def run_script():
    (OUT / 'format.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), FMT_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S', str(OUT / 'format.vim')],
                       env=env, check=True, timeout=60, capture_output=True)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], (results['rust'], results['c'])
    assert len(results['c']) >= 10, results['c']
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('textformat.c.o')), \
        'textformat.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('textformat.c.o')), \
        'build/baseline lost textformat.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 9, functions
    missing = [f for f in functions + ['reovim_textformat_native_constants']
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [f for f in RETIRED if f in defined]
    assert not revived, f'retired symbols defined again: {revived}'
    code = driver(on_source())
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
    report = {'retired': ['textformat.c'], 'functions': len(functions),
              'retired_tables_absent': len(RETIRED), 'constants': len(CONSTANTS),
              'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

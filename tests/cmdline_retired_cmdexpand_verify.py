"""Verify cmdexpand.c retirement under REOVIM_RUST_CORE (batch 11, group x3).

(a) cmdexpand.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links libreovim_core.a and checks what reovim_option_host (optionstr.c) still
    reads from the retired file against the original C definitions:
    - `reovim_completion_generics`: every entry of the C `entries[]` table (parsed from the
      REOVIM_RUST_CORE branch of cmdexpand.c) in order: the `EXPAND_*` context, the two
      flags, and the getter (the address of the extern C getter, or, for the eight `static`
      getters of cmdexpand.c, their Rust port in `reovim_cmdexpand_native_getters`);
    - `reovim_completion_runtime`: `want_active`/`want_item`/`search_first` name
      `&pum_want.active`, `&pum_want.item`, `&search_first_line`; the six file-scope slots
      are distinct, non-null and start zeroed like the C statics;
    - the selector, search-origin and original-line accessors (distinct, zeroed state);
    - the host-independent getters (`:retab`, `:messages`, `:mapclear`) return the C words.
(c) Every non-static function cmdexpand.c defined and the six accessors are defined by
    libreovim_core.a.
(d) A completion script (getcompletion() for many contexts, wildmenu/wildmode cmdline
    completion through feedkeys, user-defined completion, getcmdcompltype) gives the same
    results in the Rust-core editor and the C baseline.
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
OUT = ROOT / 'build/cmdline-retired-cmdexpand'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
# `static` getters of cmdexpand.c, in the order of `reovim_cmdexpand_native_getters`.
GETTERS = ['get_filetypecmd_arg', 'get_breakadd_arg', 'get_scriptnames_arg', 'get_retab_arg',
           'get_messages_arg', 'get_mapclear_arg', 'get_healthcheck_names', 'get_lsp_arg']
# Accessors reovim_option_host names (the other five reovim_completion_* helpers of the C
# file had no remaining user and were dropped).
ACCESSORS = ['reovim_completion_selector', 'reovim_completion_runtime',
             'reovim_completion_generics', 'reovim_completion_search_origin',
             'reovim_completion_original_line', 'reovim_completion_original_slot']


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'cmdexpand.c')],
                          check=True, capture_output=True, text=True).stdout


def exported_functions(source):
    """Non-static functions defined at file scope, except the reovim_completion_* helpers."""
    names = re.findall(r'^(?!static\b)[A-Za-z_][\w \*]*?\b(\w+)\([^;{]*\)\s*(?:FUNC_ATTR\w*(?:\(\w*\))?\s*)*\{',
                       source, re.M)
    return [n for n in names if not n.startswith('reovim_')]


def generics(source):
    body = source[source.index('static const ReovimGenericCompletion entries[] = {'):]
    body = body[body.index('{') + 1:body.index('};')]
    return [tuple(x.strip() for x in m.split(','))
            for m in re.findall(r'\{([^{}]*)\}', body)]


def driver(source, entries):
    includes = [line for line in source.splitlines()
                if re.match(r'#\s*include', line) and 'generated' not in line]
    checks = []
    for i, (context, getter, icase, escaped) in enumerate(entries):
        target = (f'reovim_cmdexpand_native_getters[{GETTERS.index(getter)}]'
                  if getter in GETTERS else f'(CompleteListItemGetter){getter}')
        checks.append(f'CV(g[{i}].context,{context})CV(g[{i}].ignore_case,{icase})'
                      f'CV(g[{i}].escaped,{escaped})CP(g[{i}].callback,{target})')
    externs = sorted({e[1] for e in entries if e[1] not in GETTERS})
    code = '\n'.join(includes) + '\n#include "nvim/reovim_options_defs.h"\n'
    code += '#include <stdio.h>\n#include <string.h>\n'
    code += ''.join(f'extern char *{n}(expand_T *, int);\n' for n in externs)
    code += f'extern const CompleteListItemGetter reovim_cmdexpand_native_getters[{len(GETTERS)}];\n'
    code += ('static int bad;\n'
             '#define CV(A,E) if((long long)(A)!=(long long)(E))'
             '{fprintf(stderr,"%s = %lld != %s = %lld\\n",#A,(long long)(A),#E,(long long)(E));bad++;}\n'
             '#define CP(A,E) if((const void *)(A)!=(const void *)(E))'
             '{fprintf(stderr,"%s != %s\\n",#A,#E);bad++;}\n'
             '#define CT(C) if(!(C)){fprintf(stderr,"failed: %s\\n",#C);bad++;}\n'
             '#define CS(G,I,W) {char *s=reovim_cmdexpand_native_getters[G](NULL,I);'
             'if((W)==NULL?s!=NULL:(s==NULL||strcmp(s,(W)))){fprintf(stderr,"getter %d(%d)\\n",G,I);bad++;}}\n'
             'int main(void){\n')
    code += (f'size_t n=0;const ReovimGenericCompletion *g=reovim_completion_generics(&n);\n'
             f'CV(n,{len(entries)})\n' + '\n'.join(checks) + '\n')
    code += r'''
const ReovimCompletionRuntime *r=reovim_completion_runtime();
CP(r->want_active,&pum_want.active)CP(r->want_item,&pum_want.item)CP(r->search_first,&search_first_line)
const void *slots[]={r->matches,r->size,r->selected,r->column,r->show_tail,r->may_expand,
  reovim_completion_selector(0),reovim_completion_selector(1),reovim_completion_search_origin(),
  reovim_completion_original_slot()};
for(size_t i=0;i<sizeof slots/sizeof *slots;i++){CT(slots[i]!=NULL)
  for(size_t j=0;j<i;j++)CT(slots[i]!=slots[j])}
CT(*r->matches==NULL)CV(*r->size,0)CV(*r->selected,0)CV(*r->column,0)CV(*r->show_tail,0)CV(*r->may_expand,0)
CV(*reovim_completion_selector(0),0)CV(*reovim_completion_selector(1),0)
CP(reovim_completion_selector(0),reovim_completion_selector(0))
CP(reovim_completion_selector(2),reovim_completion_selector(1))
const pos_T *o=reovim_completion_search_origin();CV(o->lnum,0)CV(o->col,0)CV(o->coladd,0)
CT(*reovim_completion_original_slot()==NULL)CT(reovim_completion_original_line()==NULL)
*reovim_completion_original_slot()="x";CP(reovim_completion_original_line(),*reovim_completion_original_slot())
*reovim_completion_original_slot()=NULL;
CS(3,0,"-indentonly")CS(3,1,NULL)CS(4,0,"clear")CS(4,1,NULL)CS(5,0,"<buffer>")CS(5,1,NULL)
if(!bad)puts("retired cmdexpand state matched");return bad!=0;}
'''
    return code


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
let r = []
function! s:complete(line) abort
  call feedkeys(':' . a:line . "\<C-A>\<C-B>\"\<CR>", 'xt')
  return @:
endfunction
function! s:wild(line, keys) abort
  call feedkeys(':' . a:line . a:keys . "\<C-B>\"\<CR>", 'xt')
  return @:
endfunction
function! CustomList(A, L, P) abort
  return ['alpha', 'beta', 'gamma']
endfunction
function! Custom(A, L, P) abort
  return "one\ntwo\nthree"
endfunction
command! -nargs=1 -complete=customlist,CustomList CL echo
command! -nargs=1 -complete=custom,Custom CU echo
let g:some_var = 1
let $RVI_CMDEXPAND_ENV = 'x'
call mkdir('dir/sub', 'p')
call writefile([], 'dir/a.txt')
call writefile([], 'dir/b.vim')
call setline(1, ['foobar foobaz', 'fooqux'])
augroup RviGroup
augroup END
for [pat, type] in [['fil', 'command'], ['', 'filetypecmd'], ['', 'breakpoint'], ['', 'retab'],
      \ ['', 'messages'], ['', 'mapclear'], ['No', 'highlight'], ['Buf', 'event'], ['Rvi', 'augroup'],
      \ ['some', 'var'], ['str', 'function'], ['RVI_CMD', 'environment'], ['dir/', 'file'],
      \ ['dir/', 'dir'], ['h', 'history'], ['fold', 'option'], ['C', 'command'], ['', 'sign'],
      \ ['', 'syntime'], ['', 'scriptnames'], ['', 'profile'], ['', 'arglist'], ['', 'locale'],
      \ ['', 'checkhealth'], ['g:some', 'expression'], ['', 'customlist,CustomList'],
      \ ['t', 'custom,Custom'], ['', 'user'], ['Comment', 'syntax'], ['-', 'cmdline'],
      \ ['set ft', 'cmdline'], ['e dir/', 'cmdline'], ['call str', 'cmdline'], ['breakadd f', 'cmdline'],
      \ ['filetype plugin ', 'cmdline'], ['let g:so', 'cmdline'], ['unlet g:so', 'cmdline'],
      \ ['lang ', 'cmdline'], ['s/foo', 'cmdline'], ['g/x/', 'cmdline'], ['filter /x/ ec', 'cmdline'],
      \ ['match Err', 'cmdline'], ['scriptnames ', 'cmdline'], ['e ++', 'cmdline'], ['e ++ff=', 'cmdline']]
  try
    call add(r, [pat, type, getcompletion(pat, type)])
  catch
    call add(r, [pat, type, v:exception])
  endtry
endfor
call add(r, map(['set ft', 'e dir/', 'CL ', 'cmdline'], 'getcompletiontype(v:val)'))
for line in ['fil', 'set fold', 'e dir/', 'CL ', 'CU ', 'call str', 'echo g:so', 'au Buf', 'hi No']
  call add(r, s:complete(line))
endfor
set wildmenu wildmode=full
for [line, keys] in [['e dir/', "\<Tab>"], ['e dir/', "\<Tab>\<Tab>"], ['e dir/', "\<Tab>\<S-Tab>"],
      \ ['CL ', "\<Tab>\<Tab>\<Tab>"], ['set fold', "\<Tab>\<C-N>\<C-P>"], ['e dir/', "\<Tab>\<Down>"],
      \ ['e dir/', "\<Tab>\<Up>"], ['CL ', "\<Tab>\<C-E>"], ['CL ', "\<Tab>\<C-Y>"]]
  call add(r, s:wild(line, keys))
endfor
set wildmode=longest:full,full
call add(r, s:wild('CL a', "\<Tab>"))
call add(r, s:wild('set foldm', "\<Tab>\<Tab>"))
set wildoptions=pum,fuzzy
call add(r, s:wild('CL ga', "\<Tab>"))
call add(r, getcompletion('fdl', 'option'))
set wildoptions&
call add(r, s:wild('/foo', "\<C-L>"))
call writefile([json_encode(r)], $CMDEXPAND_OUT)
qa!
'''


def run_script():
    (OUT / 'cmdexpand.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'),
                   CMDEXPAND_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'cmdexpand.vim')],
                       env=env, check=True, timeout=60, capture_output=True, cwd=str(directory))
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], [
        (i, a, b) for i, (a, b) in enumerate(zip(results['rust'], results['c'])) if a != b]
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('cmdexpand.c.o')), 'cmdexpand.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('cmdexpand.c.o')), 'build/baseline lost cmdexpand.c.o'
    source = on_source()
    functions = exported_functions(source)
    assert len(functions) == 25, functions
    defined = defined_symbols()
    missing = [f for f in functions + ACCESSORS + ['reovim_cmdexpand_native_getters']
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    entries = generics(source)
    assert len(entries) == 33 and {e[1] for e in entries} >= set(GETTERS), entries
    c_file, binary = OUT / 'state.c', OUT / 'state'
    c_file.write_text(driver(source, entries))
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src', 'tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    checks = run_script()
    report = {'retired': ['cmdexpand.c'], 'functions': len(functions), 'accessors': len(ACCESSORS),
              'generic_entries': len(entries), 'native_getters': len(GETTERS),
              'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

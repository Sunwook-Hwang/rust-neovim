"""Verify digraph.c retirement under REOVIM_RUST_CORE (misc2 batch 6, group x3).

(a) digraph.c.o is absent from build/reovim and present in build/baseline.
(b) `reovim_digraph_host` is still exported (as an address placeholder).
(c) Every function digraph.c exported and the host table are defined by libreovim_core.a.
(d) A digraph/keymap script gives the same results in the Rust-core editor and the C
    baseline (including the whole default digraph table via digraph_getlist(1)).

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_input_digraph_defs.h and the
Rust `ReovimDigraphHost` struct: `reovim_digraph_host` is now a one-byte placeholder for the
C call sites, so there are no host fields left to compare with the C initializer, and the
Rust-owned statics it pointed at are no longer reachable from C. Their contents are covered
by the editor comparison in (d).
"""
from pathlib import Path
import json
import os
import re
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
LIBRARY = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/misc2-retired-digraph'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOST = 'reovim_digraph_host'


def exported_functions():
    header = ROOT / 'build/reovim/include/digraph.h.generated.h'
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
" The whole default table (digraphdefault[]) and lookups (digraph_get, getexactdigraph).
call add(r, ['all', digraph_getlist(1)])
for pair in ['a:', "e'", 'NU', 'SP', 'Eu', '=e', 'xx', 'aa', ':a', 'ff', 'st', '1c', 'b4']
  call add(r, ['get', pair, digraph_get(pair)])
endfor
" :digraphs listing with and without headers (listdigraphs, printdigraph, digraph_header).
call add(r, ['list', execute('digraphs')])
call add(r, ['list!', execute('digraphs!')])
" User digraphs (putdigraph, registerdigraph, digraph_set/setlist, get_digraph_chars).
digraphs xy 1234 zz 9731
call add(r, ['user', digraph_getlist(), digraph_get('xy'), digraph_get('zz')])
call add(r, ['set', digraph_set('aa', 'あ'), digraph_set('a:', 'Z'), digraph_getlist()])
call add(r, ['setlist', digraph_setlist([['b1', 'β'], ['c2', '©']]), digraph_getlist()])
call add(r, ['list user', execute('digraphs')])
call add(r, ['list! user', execute('digraphs!')])
for expr in ['digraph_get("abc")', 'digraph_get("a")', 'digraph_set("abc", "x")',
      \ 'digraph_set("ab", "xy")', 'digraph_setlist([1])', 'digraph_setlist(1)',
      \ 'digraph_setlist([["ab"]])', 'digraph_getlist("x")', 'digraph_set("a", "x")',
      \ 'execute("digraphs a")', 'execute("digraphs ab")', 'execute("digraphs ab x")',
      \ 'execute("digraphs \<Esc>a 65")']
  try
    call add(r, ['err', expr, eval(expr)])
  catch
    call add(r, ['err', expr, v:exception])
  endtry
endfor
" Insert/cmdline <C-K> (get_digraph), 'digraph' option (do_digraph), ga (get_digraph_for_char).
new
call feedkeys("i\<C-K>a:\<C-K>e'\<C-K>xy\<C-K>aa\<C-K>\<Esc>x\<Esc>", 'tx')
call add(r, ['insert', getline(1)])
set digraph
call feedkeys("o" . "a\<BS>:e\<BS>'c\<BS>2" . "\<Esc>", 'tx')
call add(r, ['dgopt', getline(2)])
set nodigraph
call feedkeys(":let g:cl = '\<C-K>o:\<C-K>b1'\<CR>", 'tx')
call add(r, ['cmdline', g:cl])
for ch in ['ä', 'é', 'あ', '©', 'β', 'q', 'Ӓ']
  call setline(3, ch)
  call cursor(3, 1)
  call add(r, ['ga', ch, execute('normal! ga')])
endfor
bwipe!
" 'keymap' (keymap_init, ex_loadkeymap, keymap_unload, get_keymap_str, keymap_ga_clear).
new
set keymap=accents
call add(r, ['km', &keymap, &iminsert, b:keymap_name, execute('lmap')])
call feedkeys("i'a`e:o^u\<Esc>", 'tx')
call add(r, ['km insert', getline(1)])
setlocal statusline=%k
call add(r, ['km status', nvim_eval_statusline('%k', {})])
unlet b:keymap_name
call add(r, ['km status2', nvim_eval_statusline('%k', {})])
set keymap=greek_utf-8
call add(r, ['km2', &keymap, b:keymap_name, len(execute('lmap'))])
set keymap=
call add(r, ['km off', &keymap, exists('b:keymap_name'), execute('lmap')])
try
  set keymap=nosuchkeymap
catch
  call add(r, ['km missing', v:exception])
endtry
try
  call execute('loadkeymap')
catch
  call add(r, ['loadkeymap', v:exception])
endtry
call writefile(['loadkeymap', '" comment', 'ab  X', '  cd Y extra', 'ef', '', 'gh Z'],
      \ $DIGRAPH_DIR . '/keymap/mine.vim')
let &runtimepath = $DIGRAPH_DIR . ',' . &runtimepath
set keymap=mine
call add(r, ['km mine', execute('lmap')])
bwipe!
call writefile([json_encode(r)], $DIGRAPH_DIR . '/out.json')
qa!
'''


def run_script():
    (OUT / 'digraph.vim').write_text(SCRIPT, encoding='utf-8')
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        (directory / 'keymap').mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), DIGRAPH_DIR=str(directory),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'digraph.vim')],
                       env=env, check=True, timeout=60, capture_output=True)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], [
        (a, b) for a, b in zip(results['rust'], results['c']) if a != b]
    return len(results['c']), len(results['c'][0][1])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('digraph.c.o')), 'digraph.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('digraph.c.o')), 'build/baseline lost digraph.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 16, len(functions)
    missing = [f for f in functions + [HOST] if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    checks, defaults = run_script()
    report = {'retired': ['digraph.c'], 'functions': len(functions), 'placeholder_hosts': 1,
              'default_digraphs_compared': defaults, 'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

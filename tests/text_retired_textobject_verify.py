"""Verify textobject.c retirement under REOVIM_RUST_CORE (text batch 4, group t4).

(a) textobject.c.o is absent from build/reovim and present in build/baseline.
(b) `reovim_textobject_host` is still exported (as an address placeholder).
(c) Every function textobject.c exported is defined by libreovim_core.a; the retired
    callback list is not.
(d) A motion and text-object script gives the same results in the Rust-core editor and
    the C baseline.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_textobject_defs.h, reduced
`reovim_textobject_host` to a one-byte placeholder for the C call sites and dropped
`reovim_textobject_native_callbacks`, so there are no host fields or callback addresses left
to compare with the C initializer; the behaviour is covered by the editor comparison in (d).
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
OUT = ROOT / 'build/text-retired-textobject'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOST = 'reovim_textobject_host'
RETIRED = ['reovim_textobject_native_callbacks']


def exported_functions():
    header = ROOT / 'build/reovim/include/textobject.h.generated.h'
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
let s:text = [
      \ 'First sentence here.  Second one (with a nested [pair] inside) ends!  Third?',
      \ 'foo_bar baz-qux "quoted \" text" and ''single'' `tick` end.',
      \ '',
      \ '<div class="x"><p>para <b>bold</b> text</p></div>',
      \ '{',
      \ '  if (a && (b || c)) { call(x, y); }',
      \ '}',
      \ '',
      \ '.SH SECTION',
      \ 'Para two line one.',
      \ 'Para two line two.  Last.',
      \ '',
      \ '',
      \ 'Para three.',
      \ ]
function! s:reset() abort
  %delete _
  call setline(1, s:text)
endfunction
" Cursor motions: [start, keys].
let s:motions = [[1, 1, 'w'], [1, 1, '3w'], [1, 1, 'W'], [1, 1, '5e'], [1, 1, '4E'],
      \ [2, 30, 'b'], [2, 30, '3B'], [2, 30, 'ge'], [2, 30, '2gE'], [1, 1, ')'],
      \ [1, 1, '3)'], [2, 10, '('], [11, 5, '2('], [1, 1, '}'], [1, 1, '3}'], [14, 1, '{'],
      \ [14, 1, '2{'], [1, 1, ']]'], [7, 1, '[['], [6, 10, '%'], [1, 1, '20w'], [14, 5, '9b'],
      \ [4, 20, 'e'], [1, 1, '99)'], [14, 1, '99('], [6, 20, 'dw'], [6, 20, 'cwZ'],
      \ [2, 1, 'd3w'], [10, 1, 'd)'], [1, 1, 'd}']]
for [l, c, keys] in s:motions
  call s:reset()
  call cursor(l, c)
  execute 'normal! ' . keys
  call add(r, [keys, getpos('.')[1:2], getline(l)])
endfor
" Text objects with operators, counts and in Visual mode.
let s:objects = [[1, 3, 'diw'], [1, 3, 'daw'], [1, 3, 'd2aw'], [2, 5, 'diW'], [2, 5, 'daW'],
      \ [1, 30, 'dis'], [1, 30, 'das'], [1, 30, 'd2as'], [10, 3, 'dip'], [10, 3, 'dap'],
      \ [10, 3, 'd2ap'], [1, 40, 'di('], [1, 40, 'da('], [1, 48, 'di['], [1, 48, 'da]'],
      \ [6, 20, 'di{'], [6, 20, 'da}'], [6, 12, '2di('], [6, 12, 'dib'], [5, 1, 'diB'],
      \ [2, 22, 'di"'], [2, 22, 'da"'], [2, 22, 'ci"X'], [2, 40, "di'"], [2, 40, "da'"],
      \ [2, 50, 'di`'], [2, 50, 'da`'], [2, 1, 'di"'], [4, 25, 'dit'], [4, 25, 'dat'],
      \ [4, 25, 'd2it'], [4, 25, 'd2at'], [4, 18, 'dit'], [1, 40, 'yi(:let @x=@"<CR>'],
      \ [1, 3, 'viwd'], [1, 3, 'vawawd'], [1, 3, 'viwiwiwd'], [1, 30, 'visd'],
      \ [1, 30, 'vasasd'], [10, 3, 'vipd'], [10, 3, 'vapapd'], [1, 40, 'vi(d'],
      \ [1, 40, 'vi(i(d'], [6, 20, 'va{a{d'], [2, 22, 'vi"d'], [2, 22, 'vi"i"d'],
      \ [2, 22, 'va"d'], [4, 25, 'vitd'], [4, 25, 'vititd'], [4, 25, 'vatatd'],
      \ [1, 3, 'Viwd'], [1, 3, 'vlliwd'], [1, 20, 'vhhhhawd'], [2, 1, 'v2i"d'],
      \ [1, 3, 'd3iw'], [2, 8, 'diw'], [3, 1, 'diw'], [3, 1, 'dap'], [12, 1, 'dip'],
      \ [12, 1, 'dap']]
for [l, c, keys] in s:objects
  call s:reset()
  call cursor(l, c)
  silent! execute "normal! " . substitute(keys, '<CR>', "\r", 'g')
  call add(r, [keys, getpos('.')[1:2], getline(1, '$')])
endfor
" 'selection' exclusive and 'cpoptions' J with sentences.
set selection=exclusive
for [l, c, keys] in [[1, 3, 'viwd'], [2, 22, 'vi"d'], [2, 22, 'va"d'], [1, 40, 'vi(d']]
  call s:reset()
  call cursor(l, c)
  execute 'normal! ' . keys
  call add(r, ['excl ' . keys, getpos('.')[1:2], getline(l)])
endfor
set selection&
set cpoptions+=J
for [l, c, keys] in [[1, 1, ')'], [1, 1, '2)'], [1, 30, 'das']]
  call s:reset()
  call cursor(l, c)
  execute 'normal! ' . keys
  call add(r, ['cpoJ ' . keys, getpos('.')[1:2], getline(l)])
endfor
set cpoptions&
" Folded paragraphs and nroff sections.
call s:reset()
10,11fold
call cursor(1, 1)
normal! 2}
call add(r, ['fold }', getpos('.')[1:2]])
set sections=SH paragraphs=
call cursor(1, 1)
normal! ]]
call add(r, ['nroff ]]', getpos('.')[1:2]])
normal! }
call add(r, ['nroff }', getpos('.')[1:2]])
call writefile([json_encode(r)], $TEXTOBJ_OUT)
qa!
'''


def run_script():
    (OUT / 'textobjects.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'),
                   TEXTOBJ_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'textobjects.vim')],
                       env=env, check=True, timeout=60, capture_output=True)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], [
        (a, b) for a, b in zip(results['rust'], results['c']) if a != b]
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('textobject.c.o')), \
        'textobject.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('textobject.c.o')), \
        'build/baseline lost textobject.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 13, len(functions)
    missing = [f for f in functions + [HOST] if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [f for f in RETIRED if f in defined]
    assert not revived, f'retired symbols defined again: {revived}'
    checks = run_script()
    report = {'retired': ['textobject.c'], 'functions': len(functions), 'placeholder_hosts': 1,
              'retired_tables_absent': len(RETIRED), 'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

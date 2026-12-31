"""Verify indent_c.c retirement under REOVIM_RUST_CORE (text batch 4, group t2).

(a) indent_c.c.o is absent from build/reovim and present in build/baseline.
(c) Every function indent_c.c exported is defined by libreovim_core.a; the retired host
    table and callback list are not.
(d) A cindent script ('cinoptions' parsing, `=`, cindent(), 'cinkeys' reindent while
    typing, 'indentexpr' reindent, comment/raw-string handling) gives the same results in
    the Rust-core editor and the C baseline.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_cindent_defs.h and dropped
`reovim_cindent_host` / `reovim_cindent_native_callbacks` from the Rust core (the ports call
each other directly now), so there are no host fields or callback addresses left to compare
with the C initializer; the behaviour is covered by the editor comparison in (d).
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
OUT = ROOT / 'build/text-retired-cindent'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
RETIRED = ['reovim_cindent_host', 'reovim_cindent_native_callbacks']


def exported_functions():
    header = ROOT / 'build/reovim/include/indent_c.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


C_TEXT = r'''int main(void)
{
if (a)
foo();
else {
bar(1,
2);
}
switch (x) {
case 1:
y = 2;
break;
default:
z();
}
/* comment
* more
*/
char *s = R"x(raw
string)x";
public:
int k = {
1, 2,
};
do
q();
while (r);
#ifdef FOO
label: m();
#endif
for (;;) { if (t)
u();
}
}
class A : public B,
C
{
};
'''

SCRIPT = r'''
let r = []
execute 'edit ' . $CIND_DIR . '/a.c'
setlocal cindent shiftwidth=4 tabstop=8 expandtab
for cino in ['', '>2,e-1,n-1,{1s,}0,^-1,:0,=2s,l1,b1,g0,h4,N-s,E-s,p2,t0,i4,+8,c0,C1,/2,(0,u0,U1,w1,W4,k2s,m1,M1,j1,J1,)50,*100,#1,P1', '(s,us,Ws,m0,l0,g2,ps,ts,is,+s,cs,/s', 'L0,:2,=0,b0,N0']
  execute 'setlocal cinoptions=' . escape(cino, ',\ ')
  normal! gg=G
  call add(r, [cino, getline(1, '$'), map(range(1, line('$')), 'cindent(v:val)')])
  silent! undo 0
endfor
setlocal cinoptions& cinwords=if,else,while,do,for,switch,case cinscopedecls=public,private
setlocal cinkeys=0{,0},0),0],:,0#,!^F,o,O,e
%delete
call setline(1, ['void f()', '{', 'if (x)'])
call feedkeys("Gox;\<CR>}\<CR>else\<CR>y;\<Esc>", 'xt')
call add(r, getline(1, '$'))
call add(r, [cindent(4), cindent(0), cindent(999)])
setlocal indentexpr=v:lnum*2 indentkeys=0{,0},o,O,!^F
call feedkeys("Go}\<Esc>", 'xt')
call add(r, getline(1, '$'))
setlocal indentexpr=
%delete _
call setline(1, ['x = "a /* b";', '/* c', 'd', ' */'])
normal! gg=G
call add(r, getline(1, '$'))
call writefile([json_encode(r)], $CIND_OUT)
qa!
'''


def run_script():
    (OUT / 'cindent.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        (directory / 'a.c').write_text(C_TEXT)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), CIND_DIR=str(directory),
                   CIND_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'cindent.vim')],
                       env=env, check=True, timeout=60, capture_output=True)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], (results['rust'], results['c'])
    # The option sets must actually change the layout, or the comparison proves little.
    layouts = {json.dumps(item[1]) for item in results['c'][:4]}
    assert len(layouts) == 4, 'cinoptions variants produced identical layouts'
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('indent_c.c.o')), 'indent_c.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('indent_c.c.o')), 'build/baseline lost indent_c.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 9, functions
    missing = [f for f in functions if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [f for f in RETIRED if f in defined]
    assert not revived, f'retired symbols defined again: {revived}'
    checks = run_script()
    report = {'retired': ['indent_c.c'], 'functions': functions,
              'retired_tables_absent': len(RETIRED), 'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

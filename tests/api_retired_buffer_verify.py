"""Verify api/{buffer,extmark,window,win_config}.c retirement under REOVIM_RUST_CORE.

(a) the four C objects are absent from build/reovim and present in build/baseline;
(b) the Rust scratch buffers match aco_save_T / win_execute_T;
(c) every non-static function of the ON build of those files is defined by
    libreovim_core.a.

The host tables these files used to initialize were retired from the Rust core by the
Wave 2 bridge-header removal (PR #392): `reovim_api_buffer_host` and
`reovim_api_extmark_host` no longer exist (checked absent below), and
`reovim_api_window_host` / `reovim_api_win_config_host` are kept only as one-byte
address placeholders for the C call sites, so there are no host fields left to compare
with the original C initializers.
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
OUT = ROOT / 'build/api-retired-buffer'
FILES = ('buffer', 'extmark', 'window', 'win_config')
# Host symbols the Rust core still exports as address placeholders, and the ones it
# dropped entirely (Wave 2, PR #392).
PLACEHOLDER_HOSTS = ['reovim_api_window_host', 'reovim_api_win_config_host']
RETIRED_HOSTS = ['reovim_api_buffer_host', 'reovim_api_extmark_host']


def on_source(name):
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / f'api/{name}.c')],
                          check=True, capture_output=True, text=True).stdout


TYPE_MACROS = {'ArrayOf', 'Dict', 'DictAs', 'DictOf', 'Tuple', 'Union', 'LuaRefOf'}


def exported_functions(name):
    header = ROOT / f'build/reovim/include/api/{name}.h.generated.h'
    names = []
    for line in header.read_text().splitlines():
        if line.startswith('DLLEXPORT '):
            names.append(next(n for n in re.findall(r'(\w+)\(', line)
                              if n not in TYPE_MACROS and not n.startswith('FUNC_')))
    return names


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


def includes():
    found = set()
    for name in FILES:
        found.update(l for l in on_source(name).splitlines()
                     if l.startswith('#include') and 'generated' not in l
                     and ('"' not in l or (NATIVE.parent / l.split('"')[1]).exists()))
    return sorted(found)


def driver():
    code = '\n'.join(includes()) + '\n#include <stdio.h>\n'
    code += ('extern const size_t reovim_api_retired_scratch_layout[4];\n'
             'static int bad;\n'
             'int main(void){\n')
    code += ('const size_t scratch[4]={sizeof(aco_save_T),_Alignof(aco_save_T),'
             'sizeof(win_execute_T),_Alignof(win_execute_T)};\n'
             'for(int i=0;i<4;i++)if(reovim_api_retired_scratch_layout[i]<scratch[i]||'
             '(i%2&&reovim_api_retired_scratch_layout[i]!=scratch[i]))'
             '{fprintf(stderr,"scratch %d: %zu vs %zu\\n",i,reovim_api_retired_scratch_layout[i],'
             'scratch[i]);bad++;}\n'
             'if(!bad)puts("retired API scratch layout matched");return bad!=0;}\n')
    return code


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name in FILES:
        retired = list((ROOT / 'build/reovim').rglob(f'api/{name}.c.o'))
        assert not retired, f'api/{name}.c is still compiled: {retired}'
        baseline = list((ROOT / 'build/baseline').rglob(f'api/{name}.c.o'))
        assert baseline, f'build/baseline lost api/{name}.c.o'
    defined = defined_symbols()
    functions = [f for name in FILES for f in exported_functions(name)]
    assert len(functions) == 68, len(functions)
    missing = [f for f in functions + PLACEHOLDER_HOSTS
               + ['reovim_api_retired_scratch_layout'] if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    revived = [h for h in RETIRED_HOSTS if h in defined]
    assert not revived, f'retired hosts defined again: {revived}'
    code = driver()
    source, binary = OUT / 'hosts.c', OUT / 'hosts'
    source.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src']]
    link(flags + [str(source), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    report = {'retired': [f'api/{n}.c' for n in FILES], 'functions': len(functions),
              'placeholder_hosts': len(PLACEHOLDER_HOSTS), 'retired_hosts': len(RETIRED_HOSTS)}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

"""Compare every new Native host size, alignment and field offset with Rust exports."""
from pathlib import Path
import json, re, subprocess
root = Path(__file__).resolve().parents[1]
entries = json.loads((root / 'tests/evaluator_final_layout.json').read_text())
out = root / 'build/evaluator-final-layout'
out.mkdir(parents=True, exist_ok=True)
# Declaration-only Wasm engine stub: checks the optional host ABI, not Wasmtime execution.
(out / 'wasm.h').write_text('typedef struct wasm_engine_t wasm_engine_t;\n')
program = '#include <stddef.h>\n#include <stdio.h>\n'
program += ''.join('#include "nvim/reovim_' + name + '_defs.h"\n' for name in dict.fromkeys(e['header'] for e in entries if 'header' in e))
program += '#include "xdiff/xdiff.h"\n#include "nvim/api/keysets_defs.h"\n'
for e in entries:
    if 'private_source' in e:
        text = (root/'upstream/neovim/src/nvim'/e['private_source']).read_text()
        if e['native'].startswith('struct '):
            match = re.search(r'struct '+e['native'].split()[1]+r' \{[^{}]*\};', text)
        else:
            match = re.search(r'typedef struct \{[^{}]*\} '+e['native']+r';', text)
        assert match, e['native']
        program += match.group()+'\n'
program += ''.join('extern size_t '+e['symbol']+'(size_t *,size_t);\n' for e in entries)
program += 'int main(void) { size_t total=0;\n'
for e in entries:
    fields = e.get('native_fields', e['fields'])
    expected = ['sizeof('+e['native']+')', '_Alignof('+e['native']+')'] + ['offsetof('+e['native']+','+f+')' for f in fields]
    size = str(len(expected))
    program += '{size_t expected[]={'+','.join(expected)+'},got['+size+']; if('+e['symbol']+'(got,'+size+')!='+size+') return 1; for(size_t i=0;i<'+size+';i++) {if(got[i]!=expected[i]){fprintf(stderr,"'+e['native']+'[%zu] Rust=%zu Native=%zu\\n",i,got[i],expected[i]);return 1;}} total+='+size+';}\n'
program += 'printf("Evaluator final Native ABI: %zu values passed\\n",total);return 0;}\n'
(out / 'layout.c').write_text(program)
command = ['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-DHAVE_WASMTIME','-I'+str(out),'-I/opt/homebrew/include','-I/opt/homebrew/include/luajit-2.1']
command += ['-I'+str(root/p) for p in ['build/reovim/src/nvim/auto','upstream/neovim/src','build/reovim/include','build/reovim/cmake.config']]
command += [str(out/'layout.c'),str(root/'build/reovim/rust/release/libreovim_core.a'),'-Wl,-dead_strip','-o',str(out/'layout')]
subprocess.run(command, check=True)
subprocess.run([str(out/'layout')], check=True)

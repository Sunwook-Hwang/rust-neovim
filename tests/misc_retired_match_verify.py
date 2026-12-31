"""Verify match.c retirement under REOVIM_RUST_CORE (misc batch 5, group m3).

(a) match.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links the Rust host static `reovim_match_host` against libreovim_core.a and
    checks it field by field against the original C initializer (parsed from the
    REOVIM_RUST_CORE branch of match.c, field kinds from reovim_match_defs.h): every
    scalar (each `offsets[]` entry, HLF_*, UPD_*) against its C expression, every pointer
    against the address of the C symbol it named. `folding` points to the Rust port of
    the static C callback (listed by `reovim_match_native_callbacks`), `error_texts` to
    the Rust table `reovim_match_error_texts` and `conceal_scratch` to Rust state of
    NUMBUFLEN bytes. Each error-text entry is compared with the original C entry: a
    string compare for the `N_()` literals, an address compare for the C error globals.
(c) Every function match.c exported, the host table, the error-text table and the
    callback list are defined by libreovim_core.a.
(d) A match script (matchadd/matchaddpos/:match/getmatches/setmatches/matcharg/
    matchdelete/clearmatches, every error path, 'hlsearch' and match screen attributes,
    conceal) gives the same results in the Rust-core editor and the C baseline.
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
OUT = ROOT / 'build/misc-retired-match'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOST, KIND = 'reovim_match_host', 'ReovimMatchHost'
# Static C callbacks of match.c and their index in `reovim_match_native_callbacks`.
CALLBACKS = {'reovim_match_folding': 0}
# File-scope C data now owned by Rust: the conceal scratch buffer (state) and the
# error-text table (checked entry by entry).
STATE = {'reovim_match_conceal_scratch'}
TEXTS = 'reovim_match_error_texts'


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'match.c')],
                          check=True, capture_output=True, text=True).stdout


def split_top(text):
    """Split on commas outside (), {} and string literals."""
    parts, depth, current, quoted = [], 0, '', False
    for i, ch in enumerate(text):
        if ch == '"' and text[i - 1] != '\\':
            quoted = not quoted
        elif not quoted and ch in '({':
            depth += 1
        elif not quoted and ch in ')}':
            depth -= 1
        if ch == ',' and depth == 0 and not quoted:
            parts.append(current.strip())
            current = ''
        else:
            current += ch
    if current.strip():
        parts.append(current.strip())
    return parts


def struct_fields(header):
    """{field: is_pointer} of ReovimMatchHost."""
    m = re.search(r'typedef struct ' + KIND + r'\s*\{(.*?)\}\s*' + KIND + ';', header, re.S)
    assert m, KIND
    fields = {}
    for decl in (d.strip() for d in m[1].split(';') if d.strip()):
        if '(*' in decl:
            fields[re.search(r'\(\*(\w+)\)', decl)[1]] = True
            continue
        first, *rest = decl.split(',')
        names = [re.fullmatch(r'.*?(\**)\s*(\w+(?:\[\d+\])?)', first.strip()).groups()]
        names += [re.fullmatch(r'\s*(\**)\s*(\w+(?:\[\d+\])?)', r).groups() for r in rest]
        for stars, name in names:
            fields[name] = bool(stars)
    return fields


def initializer(source):
    m = re.search(r'const ' + KIND + r' ' + HOST + r'\s*=\s*\{(.*?)\};', source, re.S)
    assert m, HOST
    values = dict(re.fullmatch(r'\.(\w+)\s*=\s*(.+)', v, re.S).groups()
                  for v in split_top(m[1]))
    kinds = struct_fields((ROOT / 'tests/retired_headers/nvim/reovim_match_defs.h').read_text())
    array = {k.split('[')[0]: int(k.split('[')[1][:-1]) for k in kinds if '[' in k}
    names = [k.split('[')[0] for k in kinds]
    assert sorted(names) == sorted(values), set(names) ^ set(values)
    fields = []
    for key, is_pointer in kinds.items():
        name = key.split('[')[0]
        value = values[name].strip()
        if name in array:
            items = split_top(value.strip()[1:-1])
            assert len(items) == array[name], (name, items)
            fields += [(f'{name}[{i}]', is_pointer, v) for i, v in enumerate(items)]
        else:
            fields.append((name, is_pointer, value))
    return fields


def error_texts(source):
    m = re.search(r'static const char \*const ' + TEXTS + r'\[\]\s*=\s*\{(.*?)\};', source, re.S)
    assert m, TEXTS
    return split_top(m[1])


def driver(source, fields):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line]
    checks, state, used = [], [], set()
    scalar = pointer = 0
    for field, is_pointer, value in fields:
        if not is_pointer:
            scalar += 1
            checks.append(f'CK({HOST},{field},{value})')
            continue
        pointer += 1
        name = re.sub(r'^\((?:void \*\*|const char \*const \*)\)', '', value).lstrip('&')
        if name in STATE:
            state.append((field, f'(const void *){HOST}.{field}'))
            continue
        if name in CALLBACKS:
            used.add(name)
            value = f'reovim_match_native_callbacks[{CALLBACKS[name]}]'
        elif name == TEXTS:
            used.add(name)
        checks.append(f'CP({HOST},{field},{value})')
    assert used == set(CALLBACKS) | {TEXTS}, used
    assert len(state) == len(STATE), state
    for field, expr in state:
        checks.append(f'if(!{expr}){{fprintf(stderr,"{field}: NULL\\n");bad++;}}')
    texts = error_texts(source)
    for i, text in enumerate(texts):
        if text.startswith('N_('):
            checks.append(f'if(strcmp({TEXTS}[{i}],{text})){{fprintf(stderr,'
                          f'"{TEXTS}[{i}]: %s != %s\\n",{TEXTS}[{i}],{text});bad++;}}')
        else:
            checks.append(f'if({TEXTS}[{i}]!={text}){{fprintf(stderr,"{TEXTS}[{i}] != {text}\\n");'
                          'bad++;}')
    code = '\n'.join(includes) + '\n#include <stdio.h>\n#include <string.h>\n'
    code += f'extern const void *const reovim_match_native_callbacks[{len(CALLBACKS)}];\n'
    code += f'extern const char *const {TEXTS}[{len(texts)}];\n'
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((unsigned long long)(H).F!=(unsigned long long)(E))'
             '{fprintf(stderr,"%s.%s: %llu != %s = %llu\\n",#H,#F,(unsigned long long)(H).F,#E,'
             '(unsigned long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += ('\n'.join(checks)
             + '\nif(!bad)puts("retired match host values matched");return bad!=0;}\n')
    return code, scalar, pointer, len(texts)


def exported_functions():
    header = ROOT / 'build/reovim/include/match.h.generated.h'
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
set lines=20 columns=60 nomore shortmess+=I
function! s:try(cmd) abort
  try
    execute a:cmd
    return 'ok'
  catch
    return v:exception
  endtry
endfunction
function! s:attrs(lnum, width) abort
  redraw!
  return map(range(1, a:width), 'screenattr(a:lnum, v:val) . screenchar(a:lnum, v:val)')
endfunction
call setline(1, ['foo bar foo baz', 'baz foo quux bar', 'x foo', repeat('foo ', 20)])
call add(r, matchadd('Search', 'foo'))
call add(r, matchadd('Error', 'ba.', 20))
call add(r, matchadd('Todo', 'quux', 5, 42))
call add(r, matchaddpos('DiffAdd', [[1, 5, 3], 2, [3, 1], [4, 9, 4]]))
call add(r, matchaddpos('DiffChange', [1], 10, -1, {'window': win_getid()}))
match Todo /baz/
2match Error /x/
3match Search /quux/
call add(r, [matcharg(1), matcharg(2), matcharg(3), matcharg(4)])
call add(r, getmatches())
call add(r, s:attrs(1, 16))
call add(r, s:attrs(2, 16))
call add(r, s:attrs(4, 40))
" 'hlsearch' together with matches, and the current-match highlight.
let @/ = 'ba'
set hlsearch
call cursor(2, 1)
call add(r, s:attrs(1, 16))
call add(r, s:attrs(2, 16))
set nohlsearch
" setmatches() round trip.
let saved = getmatches()
call clearmatches()
call add(r, getmatches())
call add(r, setmatches(saved))
call add(r, getmatches())
call add(r, s:attrs(1, 16))
" Conceal through matchadd().
setlocal conceallevel=2 concealcursor=n
call add(r, matchadd('Conceal', 'quux', 10, -1, {'conceal': 'Q'}))
call add(r, s:attrs(2, 16))
setlocal conceallevel=0
" Error texts, in reovim_match_error_texts order.
for cmd in ['call matchadd("Search", "x", 10, 0)', 'call matchadd("Search", "x", 10, 42)',
      \ 'call matchadd("Search", "x", 10, -1, 5)', 'call matchaddpos("Search", [[]])',
      \ 'call matchaddpos("Search", ["a"])', 'call matchdelete(0)', 'call matchdelete(77)',
      \ 'call matchadd("Search", "x", 10, -1, {"window": 999999})',
      \ 'call matchdelete(1, 999999)', 'call setmatches(1)', 'call setmatches([1])',
      \ 'call setmatches([{"group": "x"}])', 'call setmatches([{}])',
      \ 'call matchaddpos("Search", 1)', 'call matchadd("Search", "x", 10, 1)',
      \ 'call matchaddpos("Search", [1], 10, 3)', 'match', '4match Error /x/',
      \ 'match Error /x/ trailing', 'match Error', 'match Error x', 'call clearmatches(999999)',
      \ 'call getmatches(999999)', 'call matchaddpos("Search", [[1, 2, 3, 4]])',
      \ 'call matchaddpos("Search", [[1, -1]])', 'call matchdelete(4)']
  call add(r, [cmd, s:try(cmd)])
endfor
call add(r, getmatches())
call add(r, matchdelete(1))
call add(r, getmatches())
" Folded lines with a positional match.
call clearmatches()
2,3fold
call add(r, matchaddpos('Error', [2, 3]))
call add(r, s:attrs(2, 16))
call writefile([json_encode(r)], $MATCH_OUT)
qa!
'''


def run_script():
    (OUT / 'matches.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), MATCH_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        (directory / 'out.json').unlink(missing_ok=True)
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'matches.vim')], env=env, check=True, timeout=60,
                       capture_output=True, stdin=subprocess.DEVNULL)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], [
        (a, b) for a, b in zip(results['rust'], results['c']) if a != b]
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('match.c.o')), 'match.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('match.c.o')), 'build/baseline lost match.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 15, len(functions)
    missing = [f for f in functions + [HOST, TEXTS, 'reovim_match_native_callbacks']
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    source = on_source()
    code, scalar, pointer, texts = driver(source, initializer(source))
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src','tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    checks = run_script()
    report = {'retired': ['match.c'], 'functions': len(functions), 'hosts': 1,
              'scalar_fields': scalar, 'pointer_fields': pointer, 'error_texts': texts,
              'rust_state': sorted(STATE), 'callbacks': len(CALLBACKS),
              'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

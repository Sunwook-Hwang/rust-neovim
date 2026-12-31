"""Verify highlight.c retirement under REOVIM_RUST_CORE (render batch 10, group v2).

(a) highlight.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links the Rust host statics `reovim_highlight_core_host` and
    `reovim_highlight_dictionary_host` against libreovim_core.a and checks them field by
    field against the original C initializers (parsed from the REOVIM_RUST_CORE branch of
    highlight.c, field kinds from reovim_highlight_core_defs.h): every scalar (each
    `masks[]` KEYSET bit, HLF_*, MAX_TYPENR, each `window_offsets[]` offsetof) against its
    C expression, every pointer against the address of the C symbol it named. Callbacks
    that were static C functions, and the three `reovim_api_indirect_*` Rust functions
    (now reached through `C` ABI entries), point to the Rust entries listed by
    `reovim_highlight_native_callbacks`. The file-scope tables now owned by Rust must be zero at start,
    distinct and at least as large as the C type; `too_many_text` is compared as a string.
(c) Every function highlight.c exported and the two host tables are defined by
    libreovim_core.a.
(d) A highlight script (:highlight, nvim_set_hl/nvim_get_hl, namespaces, 'winhighlight',
    'winblend'/'pumblend' blending, combined attributes, error paths) gives the same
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
OUT = ROOT / 'build/render-retired-highlight'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOSTS = {'reovim_highlight_core_host': 'ReovimHighlightCoreHost',
         'reovim_highlight_dictionary_host': 'ReovimHighlightDictionaryHost'}
CALLBACK_LIST = 'reovim_highlight_native_callbacks'
# Static C callbacks of highlight.c and their index in `reovim_highlight_native_callbacks`.
# The three `reovim_api_indirect_*` fields named Rust `C-unwind` functions; their `C` ABI
# entries are listed there too.
CALLBACKS = {'reovim_hl_cterm_definition': 0, 'reovim_hl_define': 1,
             'reovim_hl_remote_group': 2, 'reovim_hl_convert_definition': 3,
             'reovim_api_indirect_reovim_hl_dictionary_error': 4,
             'reovim_api_indirect_reovim_hl_invalid_attribute': 5,
             'reovim_api_indirect_reovim_hl_remote_define': 6}
# File-scope C data now owned by Rust.
STATE = {'attr_entries', 'combine_attr_entries', 'blend_attr_entries',
         'blendthrough_attr_entries', 'urls', 'ns_hls', 'ns_hl_attr', 'hlstate_active',
         'reovim_attribute_recursive', 'reovim_namespace_recursive'}


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'highlight.c')],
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


def struct_fields(header, kind):
    """{field: is_pointer} of `kind`, in declaration order."""
    m = re.search(r'typedef struct (?:' + kind + r')?\s*\{([^{}]*)\}\s*' + kind + ';', header)
    assert m, kind
    fields = {}
    for decl in (d.strip() for d in m[1].split(';') if d.strip()):
        if '(*' in decl:
            fields[re.search(r'\(\*(\w+)\)', decl)[1]] = True
            continue
        first, *rest = split_top(decl)
        names = [re.fullmatch(r'.*?(\**)\s*(\w+(?:\[\d+\])?)', first, re.S).groups()]
        names += [re.fullmatch(r'\s*(\**)\s*(\w+(?:\[\d+\])?)', r).groups() for r in rest]
        for stars, name in names:
            fields[name] = bool(stars)
    return fields


def initializer(source, host, kind):
    m = re.search(r'const ' + kind + r' ' + host + r'\s*=\s*\{(.*?)\n\};', source, re.S)
    assert m, host
    values = dict(re.fullmatch(r'\.(\w+)\s*=\s*(.+)', v, re.S).groups()
                  for v in split_top(m[1]))
    kinds = struct_fields((NATIVE / 'reovim_highlight_core_defs.h').read_text(), kind)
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


def driver(source):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line]
    # The source's own declarations of the indirect Rust callbacks it named.
    declarations = [line for line in source.splitlines()
                    if re.match(r'(typedef void reovim_hl_\w+_abi|extern reovim_hl_\w+_abi)', line)]
    checks, state, used = [], [], set()
    scalar = pointer = 0
    for host, kind in HOSTS.items():
        for field, is_pointer, value in initializer(source, host, kind):
            if not is_pointer:
                scalar += 1
                checks.append(f'CK({host},{field},{value})')
                continue
            pointer += 1
            if value.startswith('N_('):
                checks.append(f'if(strcmp({host}.{field},{value})){{fprintf(stderr,'
                              f'"{host}.{field}: %s\\n",{host}.{field});bad++;}}')
                continue
            name = re.sub(r'^\((?:void \*\*)\)', '', value).lstrip('&')
            if name in STATE:
                state.append((host, field))
                continue
            if name in CALLBACKS:
                used.add(name)
                value = f'{CALLBACK_LIST}[{CALLBACKS[name]}]'
            checks.append(f'CP({host},{field},{value})')
    assert used == set(CALLBACKS), used
    assert len(state) == len(STATE), state
    # Rust-owned state: zero at start, non-overlapping and as large as the C type.
    checks.append(f'const char *lo[{len(state)}];size_t sz[{len(state)}];')
    for i, (host, field) in enumerate(state):
        checks.append(f'lo[{i}]=(const char *){host}.{field};sz[{i}]=sizeof(*{host}.{field});'
                      f'for(size_t k=0;k<sz[{i}];k++)if(lo[{i}][k]){{fprintf(stderr,'
                      f'"{field}: byte %zu not zero\\n",k);bad++;break;}}')
    checks.append(f'for(int i=0;i<{len(state)};i++)for(int j=0;j<{len(state)};j++)'
                  'if(i!=j&&lo[i]<lo[j]+sz[j]&&lo[j]<lo[i]+sz[i])'
                  '{fprintf(stderr,"state %d overlaps %d\\n",i,j);bad++;}')
    code = '\n'.join(includes) + '\n#include <stdio.h>\n#include <string.h>\n'
    code += '\n'.join(declarations) + '\n'
    code += f'extern const void *const {CALLBACK_LIST}[{len(CALLBACKS)}];\n'
    code += 'extern const ReovimHighlightDictionaryHost reovim_highlight_dictionary_host;\n'
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((unsigned long long)(H).F!=(unsigned long long)(E))'
             '{fprintf(stderr,"%s.%s: %llu != %s = %llu\\n",#H,#F,(unsigned long long)(H).F,#E,'
             '(unsigned long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += ('\n'.join(checks)
             + '\nif(!bad)puts("retired highlight host values matched");return bad!=0;}\n')
    return code, scalar, pointer


def exported_functions():
    header = ROOT / 'build/reovim/include/highlight.h.generated.h'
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
set lines=20 columns=60 nomore shortmess+=I termguicolors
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
hi Foo guifg=#ff0000 guibg=#000080 gui=bold,underline ctermfg=1 ctermbg=4 cterm=italic
hi Bar guisp=Red gui=undercurl,strikethrough blend=30
hi link Baz Foo
call add(r, [hlID('Foo'), hlID('Baz'), synIDattr(hlID('Foo'), 'fg#'), synIDattr(hlID('Foo'), 'bold')])
call add(r, execute('hi Foo') . execute('hi Bar') . execute('hi Baz'))
lua << EOF
local r = {}
local api = vim.api
api.nvim_set_hl(0, 'Qux', {fg = '#112233', bg = 'Blue', sp = 0xabcdef, italic = true,
  reverse = true, nocombine = true, ctermfg = 3, cterm = {bold = true}, blend = 50})
table.insert(r, api.nvim_get_hl(0, {name = 'Qux'}))
table.insert(r, api.nvim_get_hl(0, {name = 'Baz', link = false}))
table.insert(r, api.nvim_get_hl_by_name('Qux', true))
table.insert(r, api.nvim_get_hl_by_name('Qux', false))
table.insert(r, api.nvim_get_hl_by_id(api.nvim_get_hl_id_by_name('Foo'), true))
local ns = api.nvim_create_namespace('retired')
api.nvim_set_hl(ns, 'Normal', {fg = '#00ff00', bg = '#101010'})
api.nvim_set_hl(ns, 'Foo', {link = 'Qux'})
api.nvim_set_hl(ns, 'Global', {link = 'Foo', default = true})
table.insert(r, api.nvim_get_hl(ns, {}))
table.insert(r, api.nvim_get_hl_ns({}))
api.nvim_set_hl_ns(ns)
table.insert(r, api.nvim_get_hl_ns({}))
api.nvim_set_hl_ns(0)
api.nvim_win_set_hl_ns(0, ns)
table.insert(r, api.nvim_get_hl_ns({winid = 0}))
-- A window namespace followed by the completion popup below crashes the Rust-core editor
-- before and after this retirement (see the batch 10 v2 notes); reset it.
api.nvim_win_set_hl_ns(0, 0)
for _, bad in ipairs({{fg = 'nocolor'}, {bg = {}}, {cterm = 1}, {blend = 'x'}, {link = 5},
    {ctermfg = 'notacolor'}, {foo = 1}}) do
  table.insert(r, {pcall(api.nvim_set_hl, 0, 'Bad', bad)})
end
table.insert(r, {pcall(api.nvim_get_hl_by_id, 999999, true)})
table.insert(r, {pcall(api.nvim_get_hl_by_name, 'NoSuchGroupX', true)})
vim.g.lua_results = r
EOF
call add(r, g:lua_results)
call setline(1, ['foo bar baz qux', 'second line here', repeat('x', 40)])
call matchadd('Foo', 'foo')
call matchadd('Bar', 'bar')
call matchadd('Qux', 'baz')
call add(r, s:attrs(1, 16))
setlocal winhighlight=Normal:Foo,Search:Bar
call add(r, s:attrs(2, 16))
setlocal winhighlight=
" Floating window with 'winblend' over the text.
let buf = nvim_create_buf(v:false, v:true)
call nvim_buf_set_lines(buf, 0, -1, v:true, ['float text', 'more'])
let win = nvim_open_win(buf, v:false, {'relative': 'editor', 'row': 0, 'col': 4,
      \ 'width': 12, 'height': 2, 'border': 'single'})
call setwinvar(win, '&winblend', 40)
call add(r, s:attrs(1, 20))
call add(r, s:attrs(2, 20))
call add(r, s:attrs(3, 20))
call setwinvar(win, '&winhighlight', 'NormalFloat:Qux,FloatBorder:Foo')
call add(r, s:attrs(1, 20))
call nvim_win_close(win, v:true)
" Popup menu with 'pumblend'.
set pumblend=30 completeopt=menuone
call feedkeys("Gofo\<C-n>\<C-r>=string(s:attrs(5, 20))\<CR>\<Esc>", 'xt')
call add(r, getline('.'))
call add(r, [s:try('hi Foo guifg=#zzzzzz'), s:try('hi Foo ctermfg=999'), s:try('hi NoSuch1 xyz=1')])
hi clear
call add(r, execute('hi Foo'))
call writefile([json_encode(r)], $HL_OUT)
qa!
'''


def run_script():
    (OUT / 'highlight.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), HL_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        (directory / 'out.json').unlink(missing_ok=True)
        run = subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                              str(OUT / 'highlight.vim')], env=env, check=True, timeout=60,
                             capture_output=True, text=True, stdin=subprocess.DEVNULL)
        assert 'Error' not in run.stderr, (name, run.stderr)
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], [
        (a, b) for a, b in zip(results['rust'], results['c']) if a != b]
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('highlight.c.o')), 'highlight.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('highlight.c.o')), 'build/baseline lost highlight.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 28, len(functions)
    missing = [f for f in functions + list(HOSTS) + [CALLBACK_LIST] if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    source = on_source()
    code, scalar, pointer = driver(source)
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src', 'tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    checks = run_script()
    report = {'retired': ['highlight.c'], 'functions': len(functions), 'hosts': len(HOSTS),
              'scalar_fields': scalar, 'pointer_fields': pointer, 'rust_state': sorted(STATE),
              'callbacks': len(CALLBACKS),
              'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

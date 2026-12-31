"""Verify optionstr.c retirement under REOVIM_RUST_CORE (batch 14, group w1).

(a) optionstr.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver compiles the REOVIM_RUST_CORE branch of optionstr.c (still on disk) with its
    two host tables renamed to `expected_*` and its entry points renamed to `expected_*`, links
    libreovim_core.a, and compares the Rust `reovim_option_host` / `reovim_option_string_host`
    with the C initializers field by field:
    - every field whose initializer is a number (offsetof, enum, KEYSET/kOpt*/CMD_* values,
      sizes) or names an object/function outside optionstr.c: same bytes (a field that
      batch 20 o2 turned into an `options/consts.rs` const: the const equals the number);
    - fields that pointed at optionstr.c string constants: same text; fields that named an
      `errors.h` message (`EXTERN const char e_*[] INIT(= N_("..."))`): the `INIT()` text
      (the Rust host names Rust copies of those messages);
    - fields that pointed at optionstr.c tables: same contents (struct tables element-wise);
      the 'listchars' / 'fillchars' `chars_tab` entries: same names, defaults, fallbacks and
      the same offset of their `schar_T` slot inside the state the host names;
    - fields that pointed at optionstr.c state or buffers: distinct, non-null, zeroed;
    - the former `static` helpers that only forwarded to another C function: that function;
      the three getters the tables name: the Rust `get_listchars_name` /
      `get_fillchars_name` / `get_eventignore_name` exports or their Rust port.
(c) Every non-static function optionstr.c defined is defined by libreovim_core.a.
(d) A string-option script (valid and invalid values of many string options, 'listchars' /
    'fillchars' parsing, :set completion of string options) gives the same results in the
    Rust-core editor and the C baseline.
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
OUT = ROOT / 'build/options-retired-optionstr'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}

# Former `static` helpers that only called another C function; the Rust host names the
# callee directly.
COLLAPSED = {
    'reovim_option_by_index': 'get_option',
    'reovim_option_diff_adjust': 'diff_buf_adjust',
    'reovim_option_scrollback_changed': 'on_scrollback_option_changed',
    'reovim_option_terminal_theme': 'terminal_notify_theme',
    'reovim_option_filetype_autocommands': 'do_filetype_autocmd',
    'reovim_option_resize_location': 'll_resize_stack',
    'reovim_option_string_allocate': 'xmalloc',
    'reovim_completion_expression_context': 'set_context_for_expression',
    'reovim_completion_user_command': 'find_ucmd',
    'reovim_completion_menu_context': 'set_context_in_menu_cmd',
    'reovim_completion_runtime_context': 'set_context_in_runtime_cmd',
    'reovim_cmdpreview_execute': 'execute_cmd',
    'reovim_cmdpreview_undo_modifiers': 'undo_cmdmod',
    'reovim_cmdline_expression_parse': 'viml_pexpr_parse',
    'reovim_cmdline_expression_parser_destroy': 'viml_parser_destroy',
    'reovim_completion_autocmd_context': 'set_context_in_autocmd',
    'reovim_completion_user_context': 'set_context_in_user_cmd',
    'reovim_completion_user_argument_context': 'set_context_in_user_cmdarg',
    'reovim_completion_profile_context': 'set_context_in_profile_cmd',
}
# Struct tables: element fields.
STRUCT_TABLES = {
    'reovim_local_option_fields': ['owner', 'condition', 'offset'],
    'reovim_forced_local_option_fields': ['owner', 'condition', 'offset'],
    'reovim_insecure_local_fields': ['owner', 'condition', 'offset'],
    'reovim_insecure_global_fields': ['owner', 'condition', 'offset'],
    'reovim_option_number_rules': ['kind', 'minimum', 'maximum'],
    'reovim_window_option_copy_fields': ['offset', 'size', 'kind'],
    'reovim_option_fold_fields': ['index', 'offset'],
    'reovim_completion_context_rules': ['action', 'context'],
    'reovim_cmdline_key_rules': ['key', 'action'],
}
CHAR_TABLES = {'lcs_tab': ('lcs_chars', 'list_char_state'), 'fcs_tab': ('fcs_chars', 'fill_char_state')}
# Getters the tables name that are C entry points: the Rust export of the same name.
GETTERS = ['get_listchars_name', 'get_fillchars_name']


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'optionstr.c')],
                          check=True, capture_output=True, text=True).stdout


def exported_functions(source):
    # `did_set_completeslash` only exists with BACKSLASH_IN_FILENAME (Windows).
    source = re.sub(r'#ifdef BACKSLASH_IN_FILENAME.*?#endif', '', source, flags=re.S)
    names = re.findall(r'^(?!static\b)[A-Za-z_][\w \*]*?\b(\w+)\([^;{]*\)\s*(?:FUNC_ATTR\w*(?:\(\w*\))?\s*)*\{',
                       source, re.M)
    return sorted(set(names))


def initializer(source, name):
    body = source[source.index(name + ' = {') + len(name) + 4:]
    body = body[:body.index('\n};')]
    body = re.sub(r'#ifdef BACKSLASH_IN_FILENAME.*?#endif', '', body, flags=re.S)
    body = re.sub(r'/\*.*?\*/', '', body)
    items, depth, cur, string = [], 0, '', False
    for ch in body + ',':
        if ch == '"':
            string = not string
        if not string:
            depth += ch in '([{'
            depth -= ch in ')]}'
            if ch == ',' and depth == 0:
                if cur.strip():
                    field, value = cur.strip().split('=', 1)
                    items.append((field.strip().lstrip('.'), value.strip()))
                cur = ''
                continue
        cur += ch
    return items


def error_texts():
    text = ''.join(p.read_text() for p in sorted(NATIVE.glob('*.h')))
    return {m.group(1): m.group(2) for m in re.finditer(
        r'EXTERN const char (e_\w+)\[\]\s+INIT\(\s*=\s*N_\(("(?:[^"\\]|\\.)*")\)\);', text)}


ERRORS = error_texts()


def statics(source):
    """File-scope `static` objects and `static` functions of the C file."""
    objects = set()
    for line in re.findall(r'^static\b[^(]*?(?:=.*|;)$', source, re.M):
        declarators = line.split('=', 1)[0] + (';' if '=' in line else '')
        objects |= set(re.findall(r'(\w+)\s*(?:\[[^\]]*\])*\s*[,;]', declarators))
    # `static char *((*set_opt_callback_func)(expand_T *, int));`
    objects |= set(re.findall(r'^static\b[^;]*\(\*(\w+)\)\([^;]*\)\);', source, re.M))
    functions = set(re.findall(r'^static\b[^=;]*?\b(\w+)\s*\([^;]*\)\s*\{', source, re.M))
    return objects - functions, functions


def check(host, field, value, objects, functions):
    a, e = f'{host}.{field}', f'expected_{host}.{field}'
    ident = re.sub(r'^\(.*\)(?=\w+$)', '', value).strip()
    ident = ident[1:] if ident.startswith('&') else ident
    if ident in COLLAPSED:
        return f'CP({a},{COLLAPSED[ident]})'
    if ident in ERRORS and ident not in objects:
        return f'CS({a},{ERRORS[ident]})'
    if ident in GETTERS:
        return f'CP({a},real_{ident})'
    if ident in functions:
        return f'CT({a}!=NULL)'  # a former static helper with a Rust port
    if ident == 'reovim_cmdline_shell_backslashes':
        return f'CV({a},{ident})'
    local = objects
    if value.startswith('"') or value.startswith('N_(') or value in (
            'STL_ALL', 'HIGHLIGHT_INIT', 'SHM_ALL_ABBREVIATIONS') or (
            ident.startswith('e_') and ident in local):
        return f'CS({a},{e})'
    if ident in STRUCT_TABLES:
        fields = STRUCT_TABLES[ident]
        return (f'for(size_t i=0;i<ARRAY_SIZE({ident});i++){{'
                + ''.join(f'CV({a}[i].{f},{ident}[i].{f})' for f in fields) + '}')
    if ident in CHAR_TABLES:
        state, field_state = CHAR_TABLES[ident]
        return (f'for(size_t i=0;i<ARRAY_SIZE({ident});i++){{'
                f'CV({a}[i].cp?(char*){a}[i].cp-(char*){host}.{field_state}:-1,'
                f'{ident}[i].cp?(char*){ident}[i].cp-(char*)&{state}:-1)'
                f'CV({a}[i].name.size,{ident}[i].name.size)CS({a}[i].name.data,{ident}[i].name.data)'
                f'CS0({a}[i].def,{ident}[i].def)CS0({a}[i].fallback,{ident}[i].fallback)}}')
    if ident in ('reovim_paste_globals', 'reovim_option_completion_variables', 'SHM_ALL') or (
            ident in local and re.match(r'^(reovim_\w+|SHM_ALL)$', ident) and value == ident
            and not ident.endswith('_error')):
        return f'CM({a},{ident},sizeof {ident})'
    if ident in local and value.startswith('&'):
        return f'CT({a}!=NULL)CZ({a})S({a})'
    if ident in local and ident.endswith('_error'):
        return f'CT({a}!=NULL&&*(char*){a}==0)S({a})'
    assert ident not in local, (field, value)
    return f'CM(&{a},&{e},sizeof {a})'


def host_members():
    """Members of ReovimOptionHost in its (retired) bridge header."""
    text = (ROOT / 'tests/retired_headers/nvim/reovim_options_defs.h').read_text()
    body = re.search(r'typedef struct ReovimOptionHost \{\n const ReovimWindowHost \*windows;(.*?)\} ReovimOptionHost;',
                     text, re.S).group(1)
    members = {'windows'}
    for statement in body.split(';'):
        statement = statement.strip()
        if not statement:
            continue
        pointer = re.search(r'\(\s*\*\s*(\w+)\s*\)\s*\(', statement)
        if pointer:
            members.add(pointer.group(1))
            continue
        head, *rest = statement.split(',')
        members.add(re.findall(r'\w+', head)[-1])
        members |= {re.findall(r'\w+', d)[-1] for d in rest}
    return members


def const_fields():
    """{field: value} of the batch 20 o2 consts (the const is the field name in upper case)."""
    text = (ROOT / 'crates/base/src/options_consts.rs').read_text()
    return {n.lower(): int(v) for n, v in
            re.findall(r'(?m)^pub\(crate\) const (\w+): \w+ = (-?\d+);$', text)}


def ref_fields():
    """{field: C expression} of the batch 21 h2 address consts in options/refs.rs (the const
    is the field name in upper case; its doc comment is the C initializer expression)."""
    text = (ROOT / 'crates/options/src/options/refs.rs').read_text()
    return {name.lower(): doc for doc, name in
            re.findall(r'(?m)^/// `(.+)`\npub\(crate\) const (\w+):', text)}


def driver(source, functions):
    objects, functions_ = statics(source)
    option = initializer(source, 'reovim_option_host')
    # Boundary batch 19 removed the callback fields (the Rust core calls those functions
    # directly) and three unread data fields of reovim_option_host. Boundary batch 20 (o2)
    # turned offset/scalar fields into the consts of options/consts.rs; each const is
    # checked against the C initializer's expression for its field. Compile the C
    # initializer without the removed designators.
    members = host_members()
    consts = const_fields()
    as_consts = [(f, consts[f], v) for f, v in option if f in consts]
    assert {f for f, _, _ in as_consts} == set(consts), set(consts) - {f for f, _, _ in as_consts}
    assert not any(f in members for f in consts), 'a const field is still in the header'
    refs = ref_fields()
    as_refs = {f: v for f, v in option if f in refs}
    assert set(as_refs) == set(refs), set(refs) - set(as_refs)
    assert not any(f in members for f in refs), 'a refs.rs field is still in the header'
    for f, v in as_refs.items():
        assert refs[f] == ' '.join(v.split()), (f, refs[f], v)
    removed = [f for f, _ in option if f not in members and f not in consts and f not in refs]
    assert len(removed) == 141, len(removed)
    option = [(f, v) for f, v in option if f in members]
    start = source.index('reovim_option_host = {') + len('reovim_option_host = {')
    source = (source[:start] + '\n' + ',\n'.join(f'.{f}={v}' for f, v in option) + '\n'
              + source[source.index('\n};', start):])
    string = initializer(source, 'reovim_option_string_host')
    code = ''.join(f'#define {f} expected_{f}\n' for f in functions)
    body = source.replace('reovim_option_string_host', 'expected_reovim_option_string_host')
    body = body.replace('reovim_option_host', 'expected_reovim_option_host')
    body = body.replace('const ReovimOptionHost expected_reovim_option_host = {',
                        'static const ReovimOptionHost expected_reovim_option_host = {')
    body = body.replace('const ReovimOptionStringHost expected_reovim_option_string_host = {',
                        'static const ReovimOptionStringHost expected_reovim_option_string_host = {')
    anchor = '# include "nvim/reovim_option_strings_defs.h"\n'
    assert anchor in body
    body = body.replace(anchor, anchor + 'static const ReovimOptionHost expected_reovim_option_host;\n'
                        'static const ReovimOptionStringHost expected_reovim_option_string_host;\n', 1)
    code += body
    code += '#include <stdio.h>\n#include <string.h>\n'
    code += ''.join(f'extern char *real_{g}(void *, int) __asm__("{"_" if sys.platform == "darwin" else ""}{g}");\n'
                    for g in GETTERS)
    code += r'''
static int bad;
static const void *seen[64];static size_t nseen;
#define CV(A,E) if((long long)(A)!=(long long)(E)){fprintf(stderr,"%s = %lld != %s = %lld\n",#A,(long long)(A),#E,(long long)(E));bad++;}
#define CP(A,E) if((const void *)(A)!=(const void *)(E)){fprintf(stderr,"%s != %s\n",#A,#E);bad++;}
#define CT(C) if(!(C)){fprintf(stderr,"failed: %s\n",#C);bad++;}
#define CS(A,E) if(strcmp((const char *)(A),(const char *)(E))){fprintf(stderr,"%s != %s\n",#A,#E);bad++;}
#define CS0(A,E) if(((A)==NULL)!=((E)==NULL)||((A)&&strcmp((A),(E)))){fprintf(stderr,"%s != %s\n",#A,#E);bad++;}
#define CM(A,E,N) if(memcmp((const void *)(A),(const void *)(E),N)){fprintf(stderr,"%s != %s\n",#A,#E);bad++;}
#define CZ(P) {static const char z[8];if(memcmp((const void *)(P),z,1)){fprintf(stderr,"not zeroed: %s\n",#P);bad++;}}
#define S(P) {for(size_t i=0;i<nseen;i++)if(seen[i]==(const void *)(P)){fprintf(stderr,"shared: %s\n",#P);bad++;}seen[nseen++]=(const void *)(P);}
int main(void){
'''
    checks = [check('reovim_option_host', f, v, objects, functions_) for f, v in option]
    checks += [check('reovim_option_string_host', f, v, objects, functions_) for f, v in string
               if f != 'base']
    checks.append('CP(reovim_option_string_host.base,&reovim_option_host)')
    checks += [f'{{const long long rust_{f.upper()}={n}LL;CV(rust_{f.upper()},{v});}}'
               for f, n, v in as_consts]
    code += '\n'.join(checks)
    code += '\nif(!bad)puts("retired optionstr host tables matched");return bad!=0;}\n'
    return code, len(option), len(string)


def defined_symbols():
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
let r = []
function! s:try(cmd) abort
  try
    execute a:cmd
    return 'ok'
  catch
    return substitute(v:exception, '^Vim(\a\+):', '', '')
  endtry
endfunction
function! s:complete(line) abort
  return getcompletion(a:line, 'cmdline')
endfunction
let cases = [
      \ 'set listchars=tab:>-,trail:x,eol:$', 'set listchars=tab:x', 'set listchars=tab:abc',
      \ 'set listchars=space:·,nbsp:+', 'set listchars=leadtab:>-', 'set listchars=multispace:ab',
      \ 'set listchars=foo:x', 'set listchars=eol:\x41', 'setlocal listchars=extends:>',
      \ 'set fillchars=eob:@,fold:-', 'set fillchars=vert:ab', 'set fillchars=diff:╱',
      \ 'set fillchars=stl:x,stlnc:y', 'set fillchars=bogus:1',
      \ 'set ambiwidth=double', 'set ambiwidth=bad', 'set ambiwidth=single',
      \ 'set fileformat=dos', 'set fileformat=x', 'set fileformats=unix,mac', 'set fileformats=nope',
      \ 'set backupext=.x patchmode=.x', 'set patchmode=', 'set showbreak=>>', 'set showbreak=\t',
      \ 'set shortmess+=I', 'set shortmess=aoOtTI', 'set shortmess=+', 'set whichwrap=b,s,<,>',
      \ 'set whichwrap=z', 'set cpoptions+=n', 'set cpoptions=Q?', 'set formatoptions=tcqj',
      \ 'set formatoptions=tcq!', 'set mouse=a', 'set mouse=xyz', 'set virtualedit=block,onemore',
      \ 'set virtualedit=nope', 'set backspace=indent,eol,start', 'set backspace=2', 'set backspace=x',
      \ 'set bufhidden=wipe', 'set bufhidden=bad', 'set buftype=nofile', 'set buftype=x',
      \ 'set buftype=', 'set colorcolumn=+1,80', 'set colorcolumn=a', 'set comments=s1:/*,mb:*,ex:*/',
      \ 'set comments=x', 'set commentstring=//%s', 'set commentstring=nope',
      \ 'set complete=.,w,b', 'set complete=z', 'set completeopt=menu,noselect', 'set completeopt=bad',
      \ 'set concealcursor=nvi', 'set concealcursor=z', 'set cursorlineopt=number',
      \ 'set cursorlineopt=bad', 'set diffopt+=iwhite', 'set diffopt=bad', 'set display=lastline',
      \ 'set display=x', 'set eventignore=BufEnter', 'set eventignore=Nope', 'set foldmethod=marker',
      \ 'set foldmethod=x', 'set foldmarker={{{,}}}', 'set foldmarker=x', 'set foldignore=#',
      \ 'set guicursor=n:block', 'set guicursor=x', 'set helplang=en,de', 'set helplang=e',
      \ 'set iskeyword=@,48-57,_', 'set iskeyword=300', 'set isfname+=@-@', 'set keymodel=startsel',
      \ 'set keymodel=x', 'set matchpairs=(:),<:>', 'set matchpairs=(', 'set messagesopt=hit-enter,history:500',
      \ 'set messagesopt=x', 'set mkspellmem=900000,3000,800', 'set mkspellmem=x',
      \ 'set mousescroll=ver:3,hor:6', 'set mousescroll=x', 'set rulerformat=%l', 'set rulerformat=%',
      \ 'set selection=exclusive', 'set selection=x', 'set sessionoptions+=localoptions',
      \ 'set sessionoptions=x', 'set shada=!,''100', 'set shada=x', 'set signcolumn=yes:2',
      \ 'set signcolumn=x', 'set spellcapcheck=[.?!]', 'set spelllang=en_us', 'set spelllang=x/y',
      \ 'set spelloptions=camel', 'set spelloptions=x', 'set spellsuggest=best,10', 'set spellsuggest=x',
      \ 'set statusline=%f%m', 'set statusline=%', 'set statusline=%{', 'set statuscolumn=%l',
      \ 'set tabline=%t', 'set tagcase=smart', 'set tagcase=x', 'set titlestring=%f', 'set iconstring=x',
      \ 'set varsofttabstop=4,8', 'set varsofttabstop=x', 'set vartabstop=4,8', 'set vartabstop=0',
      \ 'set wildmode=longest:full', 'set wildmode=x', 'set winbar=%f', 'set winborder=rounded',
      \ 'set winborder=x', 'set pumborder=single', 'set winhighlight=Normal:Error', 'set winhighlight=x',
      \ 'set inccommand=split', 'set inccommand=x', 'set showcmdloc=statusline', 'set showcmdloc=x',
      \ 'set breakindentopt=shift:2', 'set breakindentopt=x', 'set cinoptions=>4', 'set lispoptions=expr:1',
      \ 'set lispoptions=x', 'set casemap=keepascii', 'set casemap=x', 'set clipboard=x',
      \ 'set jumpoptions=stack', 'set jumpoptions=x', 'set switchbuf=useopen', 'set switchbuf=x',
      \ 'set belloff=all', 'set belloff=x', 'set diffanchors=1', 'set encoding=utf-8', 'set encoding=latin1',
      \ 'set background=light', 'set background=x', 'set background=dark', 'set emoji', 'set noemoji',
      \ 'set redrawdebug=compositor', 'set redrawdebug=x', 'set termpastefilter=BS', 'set termpastefilter=x',
      \ 'set wildoptions=pum', 'set wildoptions=x', 'set tabclose=left', 'set tabclose=x',
      \ 'set viewoptions=cursor', 'set viewoptions=x', 'set foldopen=all', 'set foldopen=x',
      \ 'set completeitemalign=kind,abbr,menu', 'set completeitemalign=x',
      \ 'set backupcopy=yes', 'set backupcopy=x', 'set filetype=vim', 'set filetype=a/b',
      \ 'set syntax=OFF', 'set syntax=a/b', 'set keymap=', 'set optionexpr=x', 'set verbosefile=',
      \ ]
for c in cases
  call add(r, [c, s:try(c)])
endfor
call add(r, [&listchars, &fillchars, &shortmess, &fileformat, &fileformats, &ambiwidth,
      \ &l:listchars, &l:fillchars])
for line in ['set listchars=', 'set fillchars=', 'set listchars+=', 'set fileformat=', 'set shortmess=',
      \ 'set whichwrap=', 'set cpoptions=', 'set formatoptions=', 'set mouse=', 'set concealcursor=',
      \ 'set diffopt=', 'set diffopt=algorithm:', 'set diffopt=inline:', 'set eventignore=Buf',
      \ 'set eventignorewin=Win', 'set encoding=utf', 'set winhighlight=', 'set winhighlight=Normal:',
      \ 'set virtualedit=', 'set wildmode=', 'set backspace=', 'set bufhidden=', 'set buftype=',
      \ 'set spelloptions=', 'set display=', 'set fileformat=u', 'set completeopt=', 'set jumpoptions=',
      \ 'set fdm=', 'set keymodel=', 'set sessionoptions=', 'set shada=', 'set signcolumn=',
      \ 'set tagcase=', 'set winborder=', 'set inccommand=', 'set selection=', 'set showcmdloc=']
  call add(r, [line, s:complete(line)])
endfor
set listchars=tab:>-,trail:~ list
call setline(1, ["\tx  "])
redraw
call add(r, [screenstring(1, 1), screenstring(1, 3), screenstring(1, 4), screenstring(1, 5)])
call writefile([json_encode(r)], $OPTIONSTR_OUT)
qa!
'''


def run_script():
    (OUT / 'optionstr.vim').write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'),
                   OPTIONSTR_OUT=str(directory / 'out.json'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S',
                        str(OUT / 'optionstr.vim')],
                       env=env, check=True, timeout=60, capture_output=True, cwd=str(directory))
        results[name] = json.loads((directory / 'out.json').read_text())
    assert results['rust'] == results['c'], [
        (i, a, b) for i, (a, b) in enumerate(zip(results['rust'], results['c'])) if a != b]
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('optionstr.c.o')), 'optionstr.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('optionstr.c.o')), 'build/baseline lost optionstr.c.o'
    source = on_source()
    functions = exported_functions(source)
    assert len(functions) == 107, functions
    defined = defined_symbols()
    missing = [f for f in functions + ['reovim_option_host', 'reovim_option_string_host']
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    code, option_fields, string_fields = driver(source, functions)
    assert option_fields == 161 and string_fields == 15, (option_fields, string_fields)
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
    report = {'retired': ['optionstr.c'], 'functions': len(functions),
              'option_host_fields': option_fields, 'string_host_fields': string_fields,
              'script_results_compared': checks}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

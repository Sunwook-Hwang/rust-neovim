"""Verify normal.c retirement under REOVIM_RUST_CORE (batch 12, group y4).

(a) normal.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links `reovim_normal_mode_host` from libreovim_core.a and checks it
    field by field against the original C initializer (parsed from the
    REOVIM_RUST_CORE branch of normal.c, field names from reovim_normal_mode_defs.h,
    which must list the Rust struct's fields in order; the REMOVED_FIELDS function
    pointers batch 15 v2 dropped are skipped after checking each named a function):
    every scalar against its C expression (offsetof, enum, key code, NV_CMDS_SIZE),
    every pointer against the address of the C symbol it named. Fields that named
    static C functions or callbacks point to the Rust ports, listed in source order by
    `reovim_normal_native_callbacks`; fields that named file-scope C state point to
    distinct Rust objects. The tables the host points to are checked entry by entry:
    `nv_cmds` (key, flags, argument, handler), the three key arrays, and
    `normal_events`. The `_Static_assert`s of normal.c are compiled into the driver,
    and the struct offsets and constants the Rust callback bodies use
    (`reovim_normal_native_layout`, `reovim_normal_native_constants`) are compared
    with offsetof/the C constants.
(c) Every function normal.c exported, and the Rust tables, are defined by
    libreovim_core.a.
(d) A scripted Normal/Visual mode session gives the same buffer text, registers,
    marks, cursor and messages in the Rust-core editor and the C baseline.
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
OUT = ROOT / 'build/normal-retired-normal'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
# Static functions called from a callback body rather than named by a table.
CALLED_STATIC = {'n_start_visual_mode'}
# File-scope C state now owned by Rust (C name -> how the driver reaches it).
STATE = {'current_oap', 'VIsual_mode_orig', 'nv_cmd_idx', 'nv_max_linear', 'old_showcmd_buf',
         'showcmd_is_clear', 'showcmd_visual'}
# NormalHost function-pointer fields removed in batch 15 (v2); the kernels call the
# function the normal.c initializer named directly.
REMOVED_FIELDS = {
    'adjust_cursor_eol', 'ascii_info', 'bck_word', 'beep_esc', 'beginline',
    'beginline_white_fix', 'bt_prompt', 'bt_quickfix', 'can_insert', 'changed_lines',
    'changelist_error', 'char_cells_minus_one', 'char_count', 'check_cursor',
    'check_cursor_col', 'check_cursor_lnum', 'clear_syntax_and_redraw', 'coladvance',
    'coladvance_virtcol', 'coladvance_viscol', 'comment_leader',
    'conceal_check_cursor_line', 'cpo_changew', 'cursor_pos_ptr', 'diff_move',
    'diff_set_topline', 'do_join', 'do_record', 'do_search', 'do_window', 'edit',
    'edit_alternate', 'emsg_cmdwin_open', 'emsg_modifiable', 'end_visual_save', 'end_word',
    'ex_help', 'ex_input', 'ex_normal_typebuf_empty', 'exec_recorded', 'exec_register',
    'execute_ex', 'exmode_enter', 'fdo_block_typed', 'fdo_has', 'fileinfo', 'findmatch',
    'findpar', 'findsent', 'finish_startup_timing', 'fold_adjust_visual', 'fold_allowed',
    'fold_delete', 'fold_erase_error', 'fold_move', 'fold_open_cursor', 'fwd_word',
    'gchar_cursor', 'get_changelist', 'get_expr_register', 'get_extra_op_char',
    'get_jumplist', 'get_literal', 'get_op_char', 'get_op_type', 'getcmdline', 'getvcols',
    'go_byte', 'goto_tabpage', 'goto_tabpage_lastused', 'grab_file', 'halfpage',
    'handle_k_event', 'hide_buffer', 'ident_missing', 'inc_cursor',
    'invalidate_cursorline_row', 'invoke_edit', 'jop_view', 'key_typed',
    'keyword_terminal_map', 'line_breakcheck', 'line_empty', 'line_len', 'mark_get',
    'mark_move_to', 'may_trigger_modechanged', 'mb_adjust_cursor', 'mb_adjustpos',
    'modifiable', 'move_to_fold_edge', 'msg_exit_hint', 'n_start_visual_mode', 'n_swapchar',
    'normal_check', 'normal_execute', 'nv_diffgetput', 'nv_dollar', 'nv_edit', 'nv_goto',
    'nv_left', 'nv_operator', 'nv_pcmark', 'nv_wordcmd', 'oneleft', 'oneright', 'op_addsub',
    'op_is_change', 'open_line', 'pagescroll', 'paste_repeat', 'pos_ptr', 'prep_redo_num2',
    'prompt_before_start', 'prompt_curpos_editable', 'prompt_invoke_callback',
    'prompt_not_editable', 'qf_view_result', 'read_select_register', 'redo_char',
    'redo_number', 'redo_string', 'redraw_for_hlsearch', 'redraw_inverted',
    'reset_redobuff', 'reset_search_dir', 'save_changedtick_i', 'scroll_redraw', 'searchc',
    'selectmode_has', 'set_leftcol', 'set_op_string', 'set_reg_var', 'set_vcount',
    'setmark', 'setmouse', 'setpcmark', 'show_search_count', 'showcmd_message', 'showmode',
    'simplify_key', 'spell_suggest', 'start_redo', 'str_cells', 'stuff_char', 'stuff_empty',
    'stuff_number', 'stuff_string', 'suspend', 'swapchar', 'tag_pop', 'terminal_refresh',
    'tildeop', 'transchar', 'typebuf_typed', 'u_clearline', 'u_redo', 'u_save',
    'u_save_cursor', 'u_savesub', 'u_undo', 'u_undoline', 'undo_timeline', 'update_diffs',
    'update_insert_folds', 'update_topline', 'utf_cells', 'utfc_ptr2len', 'v_swap_corners',
    'valid_yank_reg', 've_all', 've_block', 've_onemore', 'virtual_active',
    'visual_start_redraw', 'whichwrap_has', 'word_ptr',
}
ARRAYS = ['reovim_normal_mode_fdo', 'reovim_normal_mode_keys', 'reovim_normal_showcmd_ignored']
# Must match the order of `reovim_normal_native_layout` / `_constants` in
# crates/core/src/value/normal_mode/retired/callbacks.rs.
LAYOUT = ['offsetof(win_T,w_s)', 'offsetof(win_T,w_next)', 'offsetof(win_T,w_ns_hl_attr)',
          'offsetof(win_T,w_valid)', 'offsetof(win_T,w_virtcol)', 'offsetof(win_T,w_redr_type)',
          'offsetof(win_T,w_old_cursor_lnum)', 'offsetof(win_T,w_old_visual_lnum)',
          'offsetof(synblock_T,b_syn_slow)', 'offsetof(buf_T,b_changelistlen)',
          'offsetof(buf_T,b_p_ma)', 'offsetof(buf_T,terminal)',
          'offsetof(buf_T,b_last_changedtick_i)',
          'offsetof(buf_T,changedtick_di.di_tv.vval.v_number)']
CONSTANTS = ['GETF_SETMARK|GETF_ALT', 'DT_POP', 'BL_WHITE|BL_FIX', 'UPD_CLEAR', 'UPD_SOME_VALID',
             'UPD_INVERTED', 'UPD_VALID', 'HLF_LC', 'HLF_L', 'SEARCH_OPT|SEARCH_ECHO|SEARCH_MSG',
             'kOptJopFlagView', 'kMarkAll', 'kOptVeFlagOnemore', 'kOptVeFlagAll',
             'kOptVeFlagBlock', 'VV_OP', 'FO_OPEN_COMS', 'OPENLINE_DO_COM', 'VALID_CROW',
             'CPO_CHANGEW', 'kOptBoFlagEsc', 'SHM_SEARCHCOUNT', 'MODE_TERMINAL',
             'DOCMD_KEEPLINE', 'kObjectTypeInteger', 'kObjectTypeString', 'kObjectTypeArray',
             'kOptFdoFlagBlock']


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'normal.c')],
                          check=True, capture_output=True, text=True).stdout


def split_top(text, sep=','):
    parts, depth, cur = [], 0, ''
    for c in text:
        if c in '({':
            depth += 1
        elif c in ')}':
            depth -= 1
        if c == sep and depth == 0:
            parts.append(cur.strip())
            cur = ''
        else:
            cur += c
    if cur.strip():
        parts.append(cur.strip())
    return parts


def struct_fields(header, kind):
    """[(field, is_pointer)] of a typedef'd struct."""
    m = re.search(r'typedef struct\s*\{([^{}]*?)\}\s*' + kind + ';', header, re.S)
    assert m, kind
    fields = []
    for decl in split_top(m[1], ';'):
        if '(*' in decl:
            fields += [(n, True) for n in re.findall(r'\(\*(\w+)\)', decl)]
            continue
        first, *rest = split_top(decl)
        stars, name = re.fullmatch(r'.*?(\**)\s*(\w+)', first, re.S).groups()
        fields.append((name, bool(stars)))
        for item in rest:
            stars, name = re.fullmatch(r'(\**)\s*(\w+)', item).groups()
            fields.append((name, bool(stars)))
    return fields


def static_functions(source):
    return re.findall(r'^static (?:inline )?[\w ]+?\**\s*\b(\w+)\([^;]*?\)\s*\n?\{', source, re.M)


def model(source):
    # Batch 15 (v2) deleted the header from the patch; its last definition is kept here.
    header = (ROOT / 'tests/retired_headers/nvim/reovim_normal_mode_defs.h').read_text()
    m = re.search(r'const ReovimNormalModeHost reovim_normal_mode_host\s*=\s*\{(.*?)\n\};',
                  source, re.S)
    values = [re.fullmatch(r'\.(\w+)\s*=\s*(.*)', v).groups()
              for v in split_top(' '.join(m[1].split())) if v]
    fields = struct_fields(header, 'ReovimNormalModeHost')
    kept = {f for f, _ in fields}
    # Function-pointer fields removed in batch 15 (v2): the kernels call the function
    # the C initializer named directly. They must be exactly the fields the Rust
    # struct no longer has, and each must have named a function.
    removed = [(n, e) for n, e in values if n not in kept]
    assert {n for n, _ in removed} == REMOVED_FIELDS, {n for n, _ in removed} ^ REMOVED_FIELDS
    assert all(re.fullmatch(r'\w+', e) for _, e in removed), removed
    assert [n for n, _ in values if n in kept] == [f for f, _ in fields], 'field order'
    host = []
    for (field, is_pointer), (name, expr) in zip(fields, [v for v in values if v[0] in kept]):
        assert name == field, (name, field)
        host.append((field, is_pointer, expr))
    table = re.search(r'nv_cmds\[\] = \{(.*?)\n\};', source, re.S)[1]
    rows = re.findall(r"\{\s*('(?:\\.|[^'])'|[^,\s]+),\s*(\w+),\s*([^,]+?),\s*([^}]+?)\s*\}", table)
    assert len(rows) == sum(line.strip().startswith('{') for line in table.splitlines()), 'rows'
    statics = static_functions(source)
    callbacks = [n for n in statics if n.startswith('reovim_normal_mode_')]
    named = {e for _, _, e in host} | {e for _, e in removed} | {r[1] for r in rows} | CALLED_STATIC
    ports = [n for n in statics if not n.startswith('reovim_normal_mode_') and n in named]
    return host, rows, ports, callbacks, len(removed)


def rust_fields():
    """Field names of the Rust `NormalHost`, in declaration order."""
    text = (ROOT / 'crates/edit/src/value/normal_mode.rs').read_text()
    body = re.search(r'pub struct NormalHost \{\n(.*?)\n\}', text, re.S)[1]
    return re.findall(r'(?m)^    pub (\w+):', body)


def driver(source, host, rows, ports, callbacks):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line]
    order = ports + callbacks
    port = {name: f'CB[{i}]' for i, name in enumerate(order)}
    checks, state = [], []
    scalar = pointer = 0
    for field, is_pointer, expr in host:
        name = re.sub(r'^\(\w+ \*\*\)', '', expr).lstrip('&')
        # Fields typed through a function typedef (normal_check) parse as scalars.
        if not is_pointer and name not in port:
            scalar += 1
            checks.append(f'CK(H.{field},{expr});')
            continue
        pointer += 1
        if name in port:
            checks.append(f'CP(H.{field},{port[name]});')
        elif name in STATE:
            state.append(f'(const void *)H.{field}')
        elif name in ARRAYS:
            checks.append(f'CA(H.{field},{name});')
        elif name == 'nv_cmds':
            checks.append(f'if(!H.{field}){{fprintf(stderr,"commands NULL\\n");bad++;}}')
        elif name == 'normal_events':
            checks.append(f'if(!H.{field}){{fprintf(stderr,"events NULL\\n");bad++;}}')
        else:
            checks.append(f'CP(H.{field},{expr});')
    used = set()
    for i, (key, func, flags, arg) in enumerate(rows):
        checks.append(f'CK(T[{i}].cmd_char,{key});CK(T[{i}].cmd_flags,{flags});'
                      f'CK(T[{i}].cmd_arg,{arg});')
        used.add(func)
        checks.append(f'CP(T[{i}].cmd_func,{port.get(func, func)});')
    ev = re.search(r'static const ReovimNormalEvents normal_events = \{(.*?)\n\};', source, re.S)[1]
    for f, v in re.findall(r'\.(\w+) = (.*?),\n', ev + '\n'):
        checks.append(f'CP(E->{f},{v});' if v.startswith('&') else f'CK(E->{f},{v});')
    checks.append('if(H.commands!=(const void*)T)bad++;')
    checks += [f'CK(L[{i}],{e});' for i, e in enumerate(LAYOUT)]
    checks += [f'CK(K[{i}],{e});' for i, e in enumerate(CONSTANTS)]
    checks += [f'if(!{s}){{fprintf(stderr,"state NULL\\n");bad++;}}' for s in state]
    checks += [f'if({a}=={b}){{fprintf(stderr,"state aliasing\\n");bad++;}}'
               for i, a in enumerate(state) for b in state[i + 1:]]
    typedefs = re.search(r'typedef struct \{\n  VimState state;.*?\} NormalState;', source, re.S)[0]
    events = re.search(r'typedef struct \{\n  const ReovimNormalModeHost \*normal;.*?\} '
                       r'ReovimNormalEvents;', source, re.S)[0]
    defines = [line for line in source.splitlines() if line.startswith('#define NV_')]
    asserts = [line for line in source.splitlines() if line.startswith('_Static_assert')]
    # normal.c still sizes the host before batch 15 v2 dropped REMOVED_FIELDS.
    size = f'sizeof(ReovimNormalModeHost)=={len(host) + len(REMOVED_FIELDS)}*sizeof(void *)'
    assert sum(size in a for a in asserts) == 1, 'host size assert'
    asserts = [a.replace(size, f'sizeof(ReovimNormalModeHost)=={len(host)}*sizeof(void *)')
               for a in asserts]
    arrays = [line for line in source.splitlines()
              if line.startswith('static const int reovim_normal')]
    code = '\n'.join(includes) + '\n#include <stdio.h>\n#include <string.h>\n'
    code += typedefs + '\n#include "nvim/reovim_normal_mode_defs.h"\n'
    code += '#include "nvim/reovim_autocmd_dispatch_defs.h"\n#include "nvim/reovim_window_defs.h"\n'
    code += 'extern const struct ReovimFoldFinishHost reovim_fold_finish_host;\n'
    code += events + '\n' + '\n'.join(defines) + f'\n#define NV_CMDS_SIZE {len(rows)}\n'
    code += 'typedef void (*nv_func_T)(cmdarg_T *cap);\n'
    code += ('struct nv_cmd { int cmd_char; nv_func_T cmd_func; uint16_t cmd_flags; '
             'int16_t cmd_arg; };\n')
    code += '\n'.join(asserts) + '\n' + '\n'.join(arrays) + '\n'
    code += f'extern const void *const reovim_normal_native_callbacks[{len(order)}];\n'
    code += f'extern const size_t reovim_normal_native_layout[{len(LAYOUT)}];\n'
    code += f'extern const long long reovim_normal_native_constants[{len(CONSTANTS)}];\n'
    code += ('static int bad;\n'
             '#define H reovim_normal_mode_host\n'
             '#define CB reovim_normal_native_callbacks\n'
             '#define L reovim_normal_native_layout\n'
             '#define K reovim_normal_native_constants\n'
             '#define CK(A,E) if((unsigned long long)(A)!=(unsigned long long)(E))'
             '{fprintf(stderr,"%s: %llu != %s = %llu\\n",#A,(unsigned long long)(A),#E,'
             '(unsigned long long)(E));bad++;}\n'
             '#define CP(A,E) if((const void *)(A)!=(const void *)(E))'
             '{fprintf(stderr,"%s != %s\\n",#A,#E);bad++;}\n'
             '#define CA(A,E) if(memcmp((A),(E),sizeof(E)))'
             '{fprintf(stderr,"%s differs from %s\\n",#A,#E);bad++;}\n'
             'int main(void){\n'
             'const struct nv_cmd *T=H.commands;\n'
             'const ReovimNormalEvents *E=H.change_events;\n')
    code += '\n'.join(checks)
    code += '\nif(!bad)puts("retired normal host values matched");return bad!=0;}\n'
    return code, scalar, pointer, len(rows)


def exported_functions():
    header = ROOT / 'build/reovim/include/normal.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


# Each step starts from the same text with an undo sync point, runs its keys with
# :normal! and records text, cursor, registers, marks and mode.
STEPS = [
    ('dw', 'wdw'), ('yyp', 'jyyp'), ('case', 'j~wgUiw'), ('yank-a', '"ayiwj"ap'),
    ('shift', '3G>>j<<'), ('visual-d', 'vjd'), ('visual-line', 'Vjy2jp'),
    ('undo-redo', 'ddjdduu\x12'), ('percent', '2G0f(%x'), ('mark', "jmajjd'a"),
    ('block', '\x16jjlc##\x1b'), ('xp', 'G$xp'), ('join', '3J'), ('append', 'A end\x1bj.'),
    ('ctrl-a', '6Go7\x1b5\x01k3\x18'), ('macro', 'qaA!\x1bjq2@a'), ('search', '/lambda\rn'),
    ('star', 'w*#'), ('gv', 'Vj>gv<'), ('replace', 'rXwR12\x1b'), ('pipe', '3|'),
    ('para', 'G{'), ('sent', ')'), ('cw', 'wcwNEW\x1b'), ('2dd', '2dd'), ('fold', 'zfjzojzc'),
    ('tilde', '~~~'), ('put', 'yiwP$p'), ('text-object', 'jfedi(jdaw'), ('gJ', 'gJ'),
    ('ctrl-v-I', '\x16jjIx\x1b'), ('ctrl-v-A', '\x16jj$Ay\x1b'), ('o-O', 'oone\x1bOtwo\x1b'),
    ('s-S', 'sQ\x1bjSline\x1b'), ('x-X', 'wxX'), ('D-C', 'wDjwCc\x1b'), ('Y', 'Yp'),
    ('gu-gU', 'gUUjguu'), ('counts', '2w3l'), ('t-f', 'ftxTax;,'), ('H-M-L', 'LMH'),
    ('gg-G', 'G3gg'), ('e-ge', 'eege'), ('W-B-E', 'WWBE'), ('^-$', '$^0'),
    ('ctrl-o', 'G\x0f'), ('gi', 'jiab\x1bggiCD\x1b'), ('gv-o', 'vjjoy'),
    ('zt-zz', 'Gztzzzb'), ('select', 'gh\x08'), ('g~', 'g~iw'), ('g?', 'g??'),
    ('=', '==' ), ('ga', 'ga'), ('empty-dd', '5Gdd'), ('beep', 'k'),
]
SESSION = r'''
let g:out = []
let s:lines = ['alpha beta gamma', 'delta (eps) zeta', '  eta theta', 'iota', '',
      \ 'kappa lambda mu', 'nu xi omicron']
for [s:tag, s:keys] in json_decode($NORMAL_STEPS)
  %delete _
  call setline(1, s:lines)
  call setreg('"', '')
  call setreg('a', '')
  let &undolevels = &undolevels
  normal! gg0
  try
    execute 'normal! ' . s:keys
  catch
    call add(g:out, [s:tag, v:exception])
  endtry
  call add(g:out, [s:tag, getline(1, '$'), getpos('.'), getreg('"'), getregtype('"'),
        \ getreg('a'), getpos("'<"), getpos("'>"), getpos("'a"), mode(1), foldclosed(1)])
endfor
call add(g:out, execute('messages'))
call writefile([json_encode(g:out)], $NORMAL_OUT)
qall!
'''


def session(editor, tag):
    script = OUT / 'session.vim'
    script.write_text(SESSION)
    result = OUT / f'session-{tag}.json'
    home = OUT / f'home-{tag}'
    home.mkdir(parents=True, exist_ok=True)
    env = {'HOME': str(home), 'XDG_CONFIG_HOME': str(home / 'config'),
           'XDG_DATA_HOME': str(home / 'data'), 'XDG_STATE_HOME': str(home / 'state'),
           'XDG_CACHE_HOME': str(home / 'cache'), 'VIMRUNTIME': str(ROOT / 'upstream/neovim/runtime'),
           'NORMAL_OUT': str(result), 'NORMAL_STEPS': json.dumps(STEPS),
           'PATH': '/usr/bin:/bin'}
    subprocess.run([str(editor), '--clean', '--headless', '-i', 'NONE', '-n', '-S', str(script)],
                   env=env, check=True, timeout=60, capture_output=True)
    return json.loads(result.read_text())


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('normal.c.o')), 'normal.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('normal.c.o')), 'build/baseline lost normal.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 35, len(functions)
    tables = ['reovim_normal_mode_host', 'reovim_normal_native_callbacks',
              'reovim_normal_native_layout', 'reovim_normal_native_constants']
    missing = [f for f in functions + tables if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    source = on_source()
    host, rows, ports, callbacks, removed = model(source)
    assert [f for f, _, _ in host] == rust_fields(), 'header and Rust NormalHost differ'
    code, scalar, pointer, commands = driver(source, host, rows, ports, callbacks)
    c_file, binary = OUT / 'host.c', OUT / 'host'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src',
                                             'tests/retired_headers']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    runs = {tag: session(editor, tag) for tag, editor in EDITORS.items()}
    assert runs['rust'] == runs['c'], 'normal-mode session differs from the C baseline'
    report = {'retired': ['normal.c'], 'functions': len(functions), 'scalar_fields': scalar,
              'pointer_fields': pointer, 'commands': commands, 'static_ports': len(ports),
              'callbacks': len(callbacks), 'removed_fn_fields': removed,
              'session_snapshots': len(runs['rust'])}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

"""Verify edit.c retirement under REOVIM_RUST_CORE (batch 12, group y1).

(a) edit.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links the seventeen Rust host statics of edit.c against libreovim_core.a
    and checks them field by field against the original C initializers (parsed from the
    REOVIM_RUST_CORE branch of edit.c, field names and array sizes from
    reovim_input_edit_defs.h): every scalar against its C expression (offsetof, K_*,
    EVENT_*, VV_*, kOpt*Flag*, MB_MAXBYTES, HLF_8, schar_from_ascii(' ') ...), every pointer
    against the address of the C object or function it named. Fields that named one of
    the edit.c statics point to the Rust ports listed by `reovim_edit_native_callbacks`;
    `no_text_error` is a Rust copy of e_noinstext with the same text. The REMOVED
    function pointers (batch 15 v2) are gone from the tables: the test checks what
    edit.c named for each, and the kernels call that callback's Rust port. The COLLAPSED
    fields are NULL: the kernels read those globals through a host that already exposes
    them, and (c) checks that host's C initializer names the same global.
(d) Every function edit.c exported, the host tables and the callback list are defined
    by libreovim_core.a.
(e) An insert-mode probe (abbreviations, CTRL-V/CTRL-R/CTRL-O/CTRL-G/CTRL-_, smarttab,
    startsel, prompt buffer, cmdwin, completion submode, replace mode, InsertCharPre,
    'startofline', :startinsert from CTRL-O, '^ mark, text props) gives the same results
    in the Rust-core editor and the C baseline.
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
OUT = ROOT / 'build/edit-retired-edit'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HEADER = 'reovim_input_edit_defs.h'
# Static C callbacks of edit.c (and the plines.h inline whose address a table took) and
# their Rust ports, in the order of `reovim_edit_native_callbacks`.
# check_timestamps is called through the message host's pointer to it (SHIMS).
CALLBACKS = {'reovim_insert_exit_mark': 0, 'reovim_insert_inline_text': 1,
             'linetabsize_str': 2, 'check_timestamps': 3}
SHIMS = {'check_timestamps': ('message.c', 'reovim_message_core_host', 'check_timestamps')}
# (host, field) -> (original initializer, C file, exposing host, its field). The Rust
# table leaves these NULL; the kernels read the global through the exposing host.
COLLAPSED = {
    ('reovim_edit_host', 'byte_lengths'): ('utf8len_tab', None, None, None),
    ('reovim_insert_arrow_host', 'arrow'):
        ('&arrow_used', 'getchar.c', 'reovim_input_buffer_host', 'arrow_used'),
    ('reovim_insert_arrow_host', 'no_abbreviation'):
        ('&no_abbr', 'optionstr.c', 'reovim_option_host', 'cmdline_no_abbreviation'),
    ('reovim_insert_lifecycle_host', 'start_select'):
        ('&km_startsel', 'optionstr.c', 'reovim_option_host', 'keymodel_start'),
    ('reovim_insert_lifecycle_host', 'at_eol'):
        ('&ins_at_eol', 'normal.c', 'reovim_normal_mode_host', 'ins_at_eol'),
    ('reovim_insert_motion_host', 'start_of_line'):
        ('&p_sol', 'eval/window.c', 'reovim_window_host', 'start_of_line'),
    ('reovim_insert_controller_host', 'held'):
        ('&did_cursorhold', 'os/input.c', 'reovim_os_input_host', 'hold_triggered'),
    ('reovim_insert_text_host', 'disable_available'):
        ('&test_disable_char_avail', 'getchar.c', 'reovim_input_buffer_host',
         'disable_available'),
    ('reovim_insert_escape_host', 'recording'):
        ('&reg_recording', 'getchar.c', 'reovim_input_buffer_host', 'recording_register'),
    ('reovim_insert_escape_host', 'command_height'):
        ('&p_ch', 'eval/window.c', 'reovim_window_host', 'command_height'),
    ('reovim_insert_register_host', 'mapping_reader'):
        ('&reovim_mapping_reader_host', 'getchar.c', 'reovim_reader_host', 'mapping'),
    ('reovim_insert_entry_host', 'force_restart'):
        ('&force_restart_edit', 'ex_docmd.c', 'reovim_normal_command_host', 'force_restart'),
    ('reovim_insert_entry_host', 'quit'):
        ('&reovim_quit_host', 'ex_docmd.c', 'reovim_normal_command_host', 'lifecycle'),
    ('reovim_insert_dispatch_host', 'reverse_allowed'):
        ('&p_ari', 'optionstr.c', 'reovim_option_host', 'cmdline_allow_reverse'),
    ('reovim_insert_dispatch_host', 'command_window'):
        ('&cmdwin_type', 'eval/window.c', 'reovim_window_host', 'cmdwin_type'),
    ('reovim_insert_dispatch_host', 'command_result'):
        ('&cmdwin_result', 'eval/window.c', 'reovim_window_host', 'cmdwin_result'),
    ('reovim_insert_dispatch_host', 'submode'):
        ('&edit_submode_extra', 'insexpand.c', 'reovim_complete_host', 'extra_submode'),
    ('reovim_insert_spacing_host', 'smart'):
        ('&p_sta', 'normal.c', 'reovim_normal_mode_host', 'smarttab'),
}
# (host, field) -> original initializer of the function-pointer fields batch 15 (v2)
# removed: the kernels call the Rust port of that callback directly.
REMOVED = {
    ('reovim_insert_arrow_host', 'line_width'): 'linetabsize_str',
    ('reovim_insert_escape_host', 'mark_insert'): 'reovim_insert_exit_mark',
    ('reovim_insert_escape_host', 'inline_text'): 'reovim_insert_inline_text',
    ('reovim_insert_machine_host', 'timestamps'): 'check_timestamps',
}
# host -> fields batch 21 (h1) removed: each only pointed at a global or host table (or was
# a COLLAPSED NULL), and the kernels now name that global directly. The C initializer still
# names them; they are gone from the Rust table and the header fixture.
DIRECT = {
    'reovim_insert_arrow_host': {'arrow', 'changed_lines', 'indent_column', 'no_abbreviation', 'original_lines', 'original_start', 'paste', 'skip', 'spell_line', 'start_width', 'undo', 'update_original'},
    'reovim_insert_movement_host': {'first_tab', 'fold_flags', 'lifecycle', 'reverse_characters', 'reverse_column', 'reverse_legal', 'sync_undo', 'typed', 'wrap'},
    'reovim_insert_dispatch_host': {'backspace', 'commandline', 'mouse', 'prompt', 'registers', 'reverse_allowed', 'scroll', 'spacing', 'submode', 'text'},
    'reovim_insert_ui_host': {'attributes', 'dollar_column', 'saved_attribute', 'saved_character', 'saved_column', 'saved_row'},
    'reovim_insert_backspace_host': {'spacing'},
    'reovim_insert_register_host': {'mapping_reader', 'no_sync', 'registers', 'stop', 'sync_once', 'text'},
    'reovim_insert_start_host': {'escape', 'highlight_needed', 'machine', 'need_start', 'notify', 'old_line', 'paste', 'silent'},
    'reovim_insert_redraw_host': {'error_display', 'last_position', 'last_window', 'text'},
    'reovim_insert_escape_host': {'command_flags', 'command_height', 'controller', 'disabled', 'recording', 'redraw_disabled'},
    'reovim_insert_text_host': {'blank_column', 'digraphs', 'disable_available', 'end_comment', 'put_status', 'text_lock', 'ui'},
    'reovim_insert_controller_host': {'busy', 'completion', 'disable_fold', 'held', 'options', 'reverse_option'},
    'reovim_insert_lifecycle_host': {'at_eol', 'auto_indent', 'can_smart', 'can_smart_back', 'compatibility', 'old_indent', 'open', 'restart_edit', 'restarted', 'smart_indent', 'start_select', 'views', 'visual'},
    'reovim_insert_machine_host': {'did_timestamps', 'dispatch', 'message_scroll', 'need_timestamps', 'stop', 'text'},
    'reovim_insert_entry_host': {'force_restart', 'machine', 'normal_busy', 'quit'},
    'reovim_insert_spacing_host': {'smart', 'text'},
    'reovim_insert_motion_host': {'movement', 'options', 'start_of_line', 'text'},
}
# Exposing hosts that also stand in for a host pointer another exposing host names.
NESTED = {'reovim_reader_host': ('getchar.c', 'reovim_input_buffer_host', 'reader')}


def unifdef(path):
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(path)],
                          check=True, capture_output=True, text=True).stdout


def split_top(text):
    """Split on commas outside parentheses and braces."""
    parts, depth, current = [], 0, ''
    for ch in text:
        depth += ch in '({'
        depth -= ch in ')}'
        if ch == ',' and depth == 0:
            parts.append(current)
            current = ''
        else:
            current += ch
    return [p.strip() for p in parts + [current] if p.strip()]


def struct_fields(header, kind):
    """[(field, is_pointer, array_length)] of a host struct."""
    m = (re.search(r'typedef struct\s*\w*\s*\{([^{}]*?)\}\s*' + kind + ';', header, re.S)
         or re.search(r'struct\s+' + kind + r'\s*\{([^{}]*?)\};', header, re.S))
    assert m, kind
    fields = []
    for decl in (d.strip() for d in m[1].split(';') if d.strip()):
        if '(*' in decl:
            fields += [(name, True, None) for name in re.findall(r'\(\*(\w+)\)', decl)]
            continue
        for index, part in enumerate(split_top(decl)):
            lead = r'.*?' if index == 0 else ''
            stars, name, size = re.fullmatch(lead + r'(\**)\s*(\w+)\s*(?:\[(\d+)\])?',
                                             part, re.S).groups()
            fields.append((name, bool(stars), int(size) if size else None))
    return fields


DIRECT_VALUES = {}


def initializers(source, header):
    """[(kind, host, [(field, is_pointer, C expression)])] in edit.c order."""
    hosts = []
    for kind, host, body in re.findall(r'const (\w+) (reovim_\w+_host)\s*=\s*\{(.*?)\};\n',
                                       source, re.S):
        values = dict(re.fullmatch(r'\.(\w+)\s*=\s*(.+)', v, re.S).groups()
                      for v in split_top(body))
        fields = struct_fields(header, kind)
        for (owner, field), value in REMOVED.items():
            if owner == host:
                assert values.pop(field).strip() == value, (host, field)
        direct = {}
        for field in DIRECT.get(host, ()):
            direct[field] = values.pop(field).strip()
            DIRECT_VALUES[host, field] = direct[field]
        assert {f for f, _, _ in fields} == set(values), (host, set(values))
        rows = []
        for field, is_pointer, size in fields:
            value = values[field].strip()
            if size is None:
                rows.append((field, is_pointer, value))
                continue
            items = split_top(value[1:-1])
            assert len(items) == size, (host, field)
            rows += [(f'{field}[{i}]', is_pointer, item) for i, item in enumerate(items)]
        hosts.append((kind, host, rows))
    return hosts


def exposing_field(path, host, field):
    """The initializer of `host.field` in the REOVIM_RUST_CORE branch of `path`."""
    source = unifdef(NATIVE / path)
    m = re.search(r'const (?:struct )?(\w+) ' + host + r'\s*=\s*\{(.*?)\};', source, re.S)
    assert m, host
    designated = re.search(r'(?:^|[,{\s])\.' + field + r'\s*=\s*([^,}]+)', m[2])
    if designated:
        return designated[1].strip()
    items = split_top(m[2])
    assert not items[0].startswith('.'), (host, field)
    header = next(h for h in [*NATIVE.glob('reovim_*_defs.h'),
                            *(ROOT / 'tests/retired_headers/nvim').glob('reovim_*_defs.h')]
                  if re.search(r'\}\s*' + m[1] + ';', h.read_text()))
    names = [f for f, _, _ in struct_fields(header.read_text(), m[1])]
    return items[names.index(field)].strip()


def check_routes():
    for (host, field), (value, path, exposing, route) in COLLAPSED.items():
        if path is None:
            continue
        assert exposing_field(path, exposing, route) == value, (host, field, exposing, route)
    for name, (path, exposing, route) in SHIMS.items():
        assert exposing_field(path, exposing, route) == name, (name, exposing, route)
    for exposing, (path, parent, route) in NESTED.items():
        assert exposing_field(path, parent, route) == '&' + exposing, exposing
    return len(COLLAPSED)


def file_statics(source):
    """{name: C definition} of the file-scope `static` objects of the ON branch."""
    found = {}
    for m in re.finditer(r'^static\s+((?:kvec_t\(\w+\)|[^;()=])*?)\b(\w+)\s*(=[^;]*)?;',
                         source, re.M):
        found[m[2]] = m[0]
    return found


def driver(source, hosts):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line]
    statics = file_statics(source)
    checks, used, wanted = [], set(), set()
    scalar = pointer = 0
    for _, host, rows in hosts:
        for field, is_pointer, value in rows:
            if not is_pointer:
                scalar += 1
                checks.append(f'CK({host},{field},{value})')
                continue
            pointer += 1
            if (host, field) in COLLAPSED:
                assert value == COLLAPSED[host, field][0], (host, field, value)
                used.add((host, field))
                checks.append(f'CP({host},{field},NULL)')
                continue
            name = value.lstrip('&')
            if name in CALLBACKS:
                used.add(name)
                value = f'reovim_edit_native_callbacks[{CALLBACKS[name]}]'
            if name == 'e_noinstext':
                used.add(name)
                text = re.search(r'e_noinstext\[\] INIT\(= N_\(("[^"]*")\)\)',
                                 (NATIVE / 'errors.h').read_text())[1]
                checks.append(f'CS({host},{field},{text})')
                continue
            if name in statics:
                wanted.add(name)
                checks.append(f'CM({host},{field},want_{name})')
                continue
            checks.append(f'CP({host},{field},{value})')
    direct_statics = {v.lstrip('&') for v in DIRECT_VALUES.values()} & set(statics)
    assert wanted | direct_statics == set(statics), set(statics) ^ wanted
    used |= set(REMOVED.values())
    used |= {key for key in COLLAPSED if key in DIRECT_VALUES}
    expected = set(CALLBACKS) | set(COLLAPSED) | {'e_noinstext'}
    assert used == expected, expected ^ used
    code = '\n'.join(includes) + '\n'
    # Their bridge header was removed in #392; only the addresses are compared.
    code += 'extern const char reovim_mouse_click_host, reovim_mouse_control_host;\n'
    code += '#include <stdio.h>\n#include <string.h>\n'
    code += ''.join(re.sub(r'\b' + n + r'\b', 'want_' + n, statics[n], count=1) + '\n'
                    for n in sorted(wanted))
    code += f'extern const void *const reovim_edit_native_callbacks[{len(CALLBACKS)}];\n'
    code += ('static int bad;\n'
             '#define CK(H,F,E) if((long long)(H).F!=(long long)(E))'
             '{fprintf(stderr,"%s.%s: %lld != %s = %lld\\n",#H,#F,(long long)(H).F,#E,'
             '(long long)(E));bad++;}\n'
             '#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E))'
             '{fprintf(stderr,"%s.%s != %s\\n",#H,#F,#E);bad++;}\n'
             '#define CM(H,F,E) if(!(H).F||memcmp((const void *)(H).F,&(E),sizeof(E)))'
             '{fprintf(stderr,"%s.%s: initial contents differ from C %s\\n",#H,#F,#E);bad++;}\n'
             '#define CS(H,F,E) if(strcmp((H).F,E)!=0)'
             '{fprintf(stderr,"%s.%s text != %s\\n",#H,#F,#E);bad++;}\n'
             'int main(void){\n')
    code += ('\n'.join(checks)
             + '\nif(!bad)puts("retired edit host values matched");return bad!=0;}\n')
    return code, scalar, pointer, len(wanted)


def exported_functions():
    header = ROOT / 'build/reovim/include/edit.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


PROBE = r'''
local r = {}
local function snap(tag)
  r[#r + 1] = {tag, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos('.'),
    vim.fn.getpos("'^"), vim.fn.getpos("'."), vim.fn.getreg('.'), vim.fn.mode(1)}
end
local function run(tag, setup, keys)
  vim.cmd('enew!')
  vim.cmd('setlocal buftype=nofile')
  if setup then setup() end
  local ok, err = pcall(vim.api.nvim_feedkeys,
    vim.api.nvim_replace_termcodes(keys, true, false, true), 'xt', false)
  if not ok then r[#r + 1] = {tag, 'error', tostring(err)} end
  snap(tag)
end
run('basic', nil, 'ihello<C-w>world<CR><Tab>foo<Esc>Abar<C-o>0X<Esc>')
run('literal', nil, 'iab<C-v>065<C-v>u20ac<C-v><Tab>c<C-k>e:<Esc>')
run('register', function() vim.fn.setreg('a', 'reg') end, 'i<C-r>a <C-r>=6*7<CR> <C-r><C-r>a<Esc>')
run('abbrev', function() vim.cmd('iabbrev <buffer> teh the') end, 'iteh x teh<C-v> teh<Esc>')
run('smarttab', function() vim.o.smarttab = true; vim.bo.shiftwidth = 4; vim.bo.softtabstop = 0 end,
  'i<Tab>x<Esc>o<Tab><Tab><BS>y<Esc>')
run('nosmarttab', function() vim.o.smarttab = false; vim.bo.shiftwidth = 4; vim.bo.softtabstop = 2 end,
  'i<Tab>x<BS><BS><BS>y<Esc>')
run('autoindent', function() vim.bo.autoindent = true end, 'i  a<CR>b<C-t>c<C-d><CR><Esc>')
run('replace', nil, 'iabcdef<Esc>0Rxy<BS><BS><BS>z<Esc>gRq<Tab><Esc>')
run('count', nil, '3ix<Esc>2Aab<Esc>')
run('ctrl_o', nil, 'iabc<C-o>0d<C-o>$e<C-o>:startinsert!<CR>f<Esc>')
run('arrows', nil, 'iabc<Left><Left>X<Right>Y<C-g>u<Home>Z<End>W<S-Left>V<S-Right>U<Esc>')
run('ctrl_g_u', nil, 'iab<C-g>Ucd<Left><Left>e<Esc>u')
run('updown', function() vim.api.nvim_buf_set_lines(0, 0, -1, false, {'one', 'two', 'three'}) end,
  'G$a!<Up>?<Up>%<C-g>j^<C-g>k*<Esc>')
run('startofline', function()
  vim.o.startofline = true
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'  one', '  two', 'three'})
end, 'G$i<PageUp>x<C-Home>y<C-End>z<Esc>')
run('nostartofline', function()
  vim.o.startofline = false
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'  one', '  two', 'three'})
end, 'G$i<PageUp>x<Esc>')
run('whichwrap', function()
  vim.o.whichwrap = 'h,l,<,>,[,]'
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'ab', 'cd'})
end, 'jI<Left>x<Right><Right><Right>y<Esc>')
run('startsel', function() vim.o.keymodel = 'startsel,stopsel'; vim.o.selectmode = 'key' end,
  'iabcdef<S-Left><S-Left>zz<Esc>')
run('revins', function() vim.o.allowrevins = true end, 'iab<C-_>cd<C-_>ef<Esc>')
run('norevins', function() vim.o.allowrevins = false end, 'iab<C-_>cd<Esc>')
run('ctrl_a', nil, 'ifirst<Esc>o<C-a> <C-@>')
run('ctrl_ey', function() vim.api.nvim_buf_set_lines(0, 0, -1, false, {'above', '', 'below'}) end,
  'ji<C-y><C-y><C-e><Esc>')
run('insertcharpre', function()
  vim.cmd([[autocmd InsertCharPre <buffer> if v:char ==# 'a' | let v:char = 'A' | endif]])
end, 'iabcab<Esc>')
run('completion', function() vim.api.nvim_buf_set_lines(0, 0, -1, false, {'alpha alpine'}) end,
  'oal<C-n><C-n><C-y> <C-x><C-l><C-e><Esc>')
run('submode', nil, 'i<C-x>')
r[#r + 1] = {'submode-mode', vim.fn.mode(1)}
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('<Esc>', true, false, true), 'xt', false)
run('textwidth', function() vim.bo.textwidth = 10 end, 'ione two three four five<Esc>')
run('esc_count', nil, '2oline<Esc>')
run('insert_at_eol', function() vim.api.nvim_buf_set_lines(0, 0, -1, false, {'abc'}) end,
  'A<C-o>:<CR>x<Esc>')
run('ctrl_hat', function() vim.bo.iminsert = 0 end, 'ia<C-^>b<Esc>')
r[#r + 1] = {'iminsert', vim.bo.iminsert}
run('del', function() vim.api.nvim_buf_set_lines(0, 0, -1, false, {'abc', 'def'}) end,
  'i<Del><Del><End><Del>x<Esc>')
run('inline_text', function()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'abcdef'})
  local ns = vim.api.nvim_create_namespace('edit_retired')
  vim.api.nvim_buf_set_extmark(0, ns, 0, 3, {virt_text = {{'VIRT', 'Comment'}}, virt_text_pos = 'inline'})
  vim.o.virtualedit = 'all'
end, '0fdix<Esc>i<Esc>a<Esc>')
vim.o.virtualedit = ''
run('recording', nil, 'qqihi<Esc>q')
r[#r + 1] = {'recorded', vim.fn.getreg('q')}
-- prompt buffer
vim.cmd('enew!')
vim.bo.buftype = 'prompt'
vim.fn.prompt_setprompt(vim.api.nvim_get_current_buf(), '> ')
vim.g.submitted = {}
vim.fn.prompt_setcallback(vim.api.nvim_get_current_buf(), function(t)
  local s = vim.g.submitted; s[#s + 1] = t; vim.g.submitted = s
end)
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('ifoo<CR>bar<C-u>baz<CR><Esc>', true, false, true), 'xt', false)
snap('prompt')
r[#r + 1] = {'prompt-submitted', vim.g.submitted, vim.fn.prompt_getprompt('%')}
vim.cmd('bwipe!')
-- command-line window: <CR> and CTRL-C from Insert mode in the cmdwin
vim.cmd('enew!')
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('q:ilet g:cw = 7<CR>', true, false, true), 'xt', false)
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes('q:ilet g:cw2 = 8<C-c><Esc>', true, false, true), 'xt', false)
r[#r + 1] = {'cmdwin', vim.g.cw, vim.g.cw2 or false, vim.fn.getcmdwintype(), vim.fn.mode(1)}
-- built-ins reaching the exported entry points
vim.cmd('enew!')
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'abc   ', 'x'})
vim.cmd('normal! A d')
r[#r + 1] = {'after-normal', vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getreg('.')}
vim.cmd('normal! .')
r[#r + 1] = {'repeat', vim.api.nvim_buf_get_lines(0, 0, -1, false)}
local f = assert(io.open(vim.env.EDIT_PROBE_OUT, 'w'))
f:write(vim.json.encode(r))
f:close()
'''


def run_probe():
    (OUT / 'probe.lua').write_text(PROBE)
    results = {}
    for name, editor in EDITORS.items():
        scratch = OUT / 'home' / name
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'),
                   EDIT_PROBE_OUT=str(OUT / f'probe-{name}.json'))
        result = subprocess.run([str(editor), '--clean', '--headless', '-n', '-i', 'NONE',
                                 '+luafile ' + str(OUT / 'probe.lua'), '+qa!'],
                                env=env, timeout=60, capture_output=True, text=True)
        assert result.returncode == 0 and 'E5113' not in result.stderr, (name, result.stderr)
        results[name] = json.loads((OUT / f'probe-{name}.json').read_bytes().decode('latin-1'))
    assert results['rust'] == results['c'], (results['rust'], results['c'])
    return len(results['c'])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    assert not list((ROOT / 'build/reovim').rglob('edit.c.o')), 'edit.c is still compiled'
    assert list((ROOT / 'build/baseline').rglob('edit.c.o')), 'build/baseline lost edit.c.o'
    source = unifdef(NATIVE / 'edit.c')
    # Batch 15 (v2) deleted the header from the patch; its last definition is kept here.
    hosts = initializers(source, (ROOT / 'tests/retired_headers/nvim' / HEADER).read_text())
    assert len(hosts) == 17, [h for _, h, _ in hosts]
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 37, functions
    missing = [f for f in functions + [h for _, h, _ in hosts] + ['reovim_edit_native_callbacks']
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    routes = check_routes()
    code, scalar, pointer, copied = driver(source, hosts)
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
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
    records = run_probe()
    report = {'retired': ['edit.c'], 'functions': len(functions), 'hosts': len(hosts),
              'scalar_fields': scalar, 'pointer_fields': pointer, 'static_objects': copied,
              'collapsed_fields': routes, 'removed_fields': len(REMOVED),
              'callbacks': len(CALLBACKS),
              'probe_records_compared': records}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

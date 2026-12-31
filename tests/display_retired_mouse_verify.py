"""Verify mouse.c retirement under REOVIM_RUST_CORE (display batch 7, group y3).

(a) mouse.c.o is absent from build/reovim and present in build/baseline.
(b) A C driver links the Rust host statics `reovim_mouse_host`, `reovim_mouse_jump_host`,
    `reovim_mouse_control_host` and `reovim_mouse_click_host` against libreovim_core.a and
    checks them field by field against the designated C initializers of the
    REOVIM_RUST_CORE branch of mouse.c: every scalar against its C expression, every
    pointer to an external object or function against the address of that C symbol, every
    pointer to a former file-scope `static` object against a copy of its original C
    definition (same bytes), and the two fields that named static C callbacks against the
    Rust ports listed by `reovim_mouse_native_callbacks`. The `_Static_assert`s of mouse.c
    are compiled into the driver, the invalid-direction port is called with a recording
    `siemsg`, and `is_mouse_key`/`reset_dragwin` are called through the exported entry
    points.
(c) Every function mouse.c exported, the four host tables and the callback list are defined
    by libreovim_core.a.
(d) A mouse script (nvim_input_mouse clicks, drags, wheel, getmousepos()) gives the same
    result in the Rust-core editor and the C baseline.

nvim/reovim_mouse{,_jump,_control,_click}_defs.h were deleted by the bridge-header removals
(PRs #381/#392); `MOUSE_HOST_TYPES` is their last definition of the four host types (still
the layout of the Rust hosts), with pointers to non-mouse host types spelled `const void *`.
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
OUT = ROOT / 'build/display-retired-mouse'
EDITORS = {'rust': ROOT / 'build/reovim/bin/nvim', 'c': ROOT / 'build/baseline/bin/nvim'}
HOSTS = {'reovim_mouse_host': 'ReovimMouseHost',
         'reovim_mouse_jump_host': 'ReovimMouseJumpHost',
         'reovim_mouse_control_host': 'ReovimMouseControlHost',
         'reovim_mouse_click_host': 'ReovimMouseClickHost'}
# Static C callbacks of mouse.c, in the order of the Rust static
# `reovim_mouse_native_callbacks`.
CALLBACKS = ['reovim_mouse_invalid_direction', 'reovim_mouse_fold']
MOUSE_HOST_TYPES = '''typedef struct ReovimMouseHost {
 const void *viewport;size_t buffer_chartab;
 const int *message_grid_row;ScreenGrid *popup_grid;
 const int (*keys)[22];char *const *model;int *original_topline,*original_topfill;
 void **drag_window;const int *grid,*row,*col;
} ReovimMouseHost;
extern const ReovimMouseHost reovim_mouse_host;
typedef struct {
 int status_offset,separator_offset;
 bool status,separator,winbar,statuscolumn;
 int previous_row,previous_col,dragged;
} ReovimMouseJumpState;
typedef struct ReovimMouseJumpHost {
 const ReovimMouseHost *mouse;ReovimMouseJumpState *state;
 const void *window_control;
 bool *past_bottom,*past_eol;const int *dragging,*showmode;bool *redraw_commandline;
 void (*start_select)(int);
} ReovimMouseJumpHost;
extern const ReovimMouseJumpHost reovim_mouse_jump_host;
typedef struct {
 const ReovimMouseHost *mouse;
 const int *modifiers,*state;const int64_t *vertical,*horizontal;
 void (*scroll_line)(cmdarg_T *);
 const void *arrow;void (*invalid_direction)(int);
 const void *navigation;StlClickDefinition *const *tab_clicks;
} ReovimMouseControlHost;
extern const ReovimMouseControlHost reovim_mouse_control_host;
typedef struct {
 const ReovimMouseControlHost *control;const ReovimMouseJumpHost *jump;
 const void *registers;const void *evaluator;
 const void *values;const void *provider;
 const void *menu;const void *search;
 const void *buffer_types;
 bool *got_click,*in_tab_line;pos_T *original_cursor,*paste_start;const bool *finish_operator;
 void (*clear_operator)(oparg_T *);void (*clear_pending)(oparg_T *);
 void (*fold)(pos_T,bool);void (*prepare_redo)(int,int,int,int,int,int,int);
} ReovimMouseClickHost;
extern const ReovimMouseClickHost reovim_mouse_click_host;
'''


def on_source():
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NATIVE / 'mouse.c')],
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


def initializer(source, host, kind):
    m = re.search(r'\nconst ' + kind + r' ' + host + r'\s*=\s*\{(.*?)\};', source, re.S)
    assert m, host
    fields = []
    for item in split_top(m[1]):
        field, value = re.fullmatch(r'\.(\w+)\s*=\s*(.*)', item, re.S).groups()
        fields.append((field, value.strip()))
    return fields


def file_statics(source):
    """{name: C definition} of the file-scope `static` objects of the ON branch."""
    found = {}
    for m in re.finditer(r'^static\s+([^;()]*?)\b(\w+)(\[\d+\])?\s*=\s*(.*?);', source, re.M | re.S):
        found[m[2]] = m[0]
    return found


STUBS = r'''
static int bad;
static const char *last_format;
static int last_arg = -12345;
#define FAIL(...) do { fprintf(stderr, __VA_ARGS__); bad++; } while (0)
#define CK(H,F,E) if((unsigned long long)(H).F!=(unsigned long long)(E))\
  FAIL("%s.%s: %llu != %s = %llu\n",#H,#F,(unsigned long long)(H).F,#E,(unsigned long long)(E));
#define CP(H,F,E) if((const void *)(H).F!=(const void *)(E)) FAIL("%s.%s != %s\n",#H,#F,#E);
#define CM(H,F,E) if(!(H).F||memcmp((const void *)(H).F,&(E),sizeof(E)))\
  FAIL("%s.%s: initial contents differ from C %s\n",#H,#F,#E);
#define EQ(A,E) if((long long)(A)!=(long long)(E))\
  FAIL("line %d: %s = %lld != %s = %lld\n",__LINE__,#A,(long long)(A),#E,(long long)(E));
void siemsg(const char *s, ...)
{ va_list ap; va_start(ap, s); last_format = s; last_arg = va_arg(ap, int); va_end(ap); }
'''

CALLS = r'''
((void (*)(int))reovim_mouse_native_callbacks[0])(-7);
if (!last_format || strcmp(last_format, "Invalid ins_mousescroll() argument: %d"))
  FAIL("invalid_direction format: %s\n", last_format ? last_format : "(null)");
EQ(last_arg, -7);
for (int i = 0; i < 22; i++) { EQ(is_mouse_key(want_reovim_mouse_keys[i]), 1); }
EQ(is_mouse_key('a'), 0); EQ(is_mouse_key(K_IGNORE), 0);
*reovim_mouse_host.drag_window = (void *)&bad; reset_dragwin();
EQ(*reovim_mouse_host.drag_window, NULL);
'''


def driver(source, hosts):
    includes = [line for line in source.splitlines()
                if line.startswith('#include') and 'generated' not in line
                and '"nvim/reovim_mouse' not in line]
    statics = file_statics(source)
    checks, used, wanted = [], set(), set()
    scalar = pointer = copied = 0
    for host, fields in hosts.items():
        for field, value in fields:
            name = re.sub(r'^\([^)]*\)\s*', '', value).lstrip('&')
            if value.startswith('offsetof'):
                scalar += 1
                checks.append(f'CK({host},{field},{value})')
            elif name in CALLBACKS:
                pointer += 1
                used.add(name)
                checks.append(f'CP({host},{field},reovim_mouse_native_callbacks'
                              f'[{CALLBACKS.index(name)}])')
            elif name in statics:
                copied += 1
                wanted.add(name)
                checks.append(f'CM({host},{field},want_{name})')
            else:
                pointer += 1
                checks.append(f'CP({host},{field},{value})')
    assert used == set(CALLBACKS), set(CALLBACKS) ^ used
    assert wanted == set(statics), set(statics) ^ wanted
    copies = ''.join(re.sub(r'\b' + n + r'\b', 'want_' + n, statics[n], count=1) + '\n'
                     for n in sorted(wanted))
    asserts = '\n'.join(re.findall(r'^_Static_assert\(.*?\);', source, re.M | re.S))
    assert asserts.count('_Static_assert') == 6, asserts
    code = '\n'.join(includes) + '\n#include <stdarg.h>\n#include <stdio.h>\n#include <string.h>\n'
    code += MOUSE_HOST_TYPES
    # Other hosts the initializers point at; their declarations went with their headers.
    code += ''.join(f'extern const char {n};\n' for n in sorted(
        {n for fields in hosts.values() for _, v in fields
         for n in re.findall(r'&(reovim_\w+_host)$', v)} - set(HOSTS)))
    code += f'extern const void *const reovim_mouse_native_callbacks[{len(CALLBACKS)}];\n'
    code += copies + asserts + '\n' + STUBS + 'int main(void){\n' + '\n'.join(checks) + '\n'
    code += CALLS + 'if(!bad)puts("retired mouse hosts matched");return bad!=0;}\n'
    return code, scalar, pointer, copied


def exported_functions():
    header = ROOT / 'build/reovim/include/mouse.h.generated.h'
    return [re.findall(r'(\w+)\(', line)[0] for line in header.read_text().splitlines()
            if line.startswith('DLLEXPORT ')]


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIBRARY)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines() if len(line.split()) == 3}


SCRIPT = r'''
set mouse=a mousemodel=extend scrolloff=0 nowrap
call setline(1, map(range(1, 60), {i, v -> 'line ' . v . ' ' . repeat('word ', v % 7 + 1) . repeat('x', v * 3)}))
vsplit | split
let g:out = []
" Each step queues mouse input; the main loop processes it before the next timer fires.
let g:steps = []
for [r, c] in [[0, 0], [3, 5], [10, 20], [2, 50], [12, 70], [5, 41], [20, 3], [11, 40], [22, 10]]
  call add(g:steps, ['click ' . r . ',' . c, [['left', 'press', '', r, c], ['left', 'release', '', r, c]]])
endfor
call add(g:steps, ['drag', [['left', 'press', '', 4, 2], ['left', 'drag', '', 7, 12], ['left', 'release', '', 7, 12]]])
call add(g:steps, ['esc', []])
for dir in ['down', 'down', 'up', 'right', 'left']
  call add(g:steps, ['wheel ' . dir, [['wheel', dir, '', 3, 3]]])
endfor
call add(g:steps, ['wheel S-down', [['wheel', 'down', 'S', 3, 3]]])
call add(g:steps, ['wheel C-up', [['wheel', 'up', 'C', 15, 50]]])
call add(g:steps, ['double', [['left', 'press', '2', 5, 8], ['left', 'release', '2', 5, 8]]])
call add(g:steps, ['esc', []])
call add(g:steps, ['triple', [['left', 'press', '3', 6, 8], ['left', 'release', '3', 6, 8]]])
call add(g:steps, ['esc', []])
call add(g:steps, ['right', [['left', 'press', '', 9, 3], ['left', 'release', '', 9, 3], ['right', 'press', '', 13, 8], ['right', 'release', '', 13, 8]]])
call add(g:steps, ['esc', []])
call add(g:steps, ['status drag', [['left', 'press', '', 11, 5], ['left', 'drag', '', 8, 5], ['left', 'release', '', 8, 5]]])
call add(g:steps, ['separator drag', [['left', 'press', '', 3, 39], ['left', 'drag', '', 3, 30], ['left', 'release', '', 3, 30]]])
call add(g:steps, ['middle', [['middle', 'press', '', 2, 3], ['middle', 'release', '', 2, 3]]])
function! Log(tag) abort
  call add(g:out, a:tag . ' ' . string([winnr(), winheight(0), winwidth(0), line('.'), col('.'), line('w0'), winsaveview().leftcol, mode(1), line('$')]))
  call add(g:out, a:tag . ' pos ' . string(getmousepos()))
endfunction
function! Step(timer) abort
  if g:index > 0
    call Log(g:steps[g:index - 1][0])
  endif
  if g:index == len(g:steps)
    call writefile(g:out, $MOUSE_OUT . '/out')
    qa!
  endif
  let [tag, events] = g:steps[g:index]
  if tag ==# 'esc'
    call nvim_input("\<Esc>")
  endif
  for [button, action, mods, row, col] in events
    call nvim_input_mouse(button, action, mods, 0, row, col)
  endfor
  let g:index += 1
  call timer_start(20, 'Step')
endfunction
let g:index = 0
call timer_start(20, 'Step')
'''


def run_script():
    script = OUT / 'mouse.vim'
    script.write_text(SCRIPT)
    results = {}
    for name, editor in EDITORS.items():
        directory = OUT / name
        directory.mkdir(parents=True, exist_ok=True)
        (directory / 'out').unlink(missing_ok=True)
        scratch = OUT / 'home'
        env = dict(os.environ, HOME=str(scratch), XDG_CONFIG_HOME=str(scratch / 'config'),
                   XDG_DATA_HOME=str(scratch / 'data'), XDG_STATE_HOME=str(scratch / 'state'),
                   XDG_CACHE_HOME=str(scratch / 'cache'), MOUSE_OUT=str(directory),
                   VIMRUNTIME=str(ROOT / 'upstream/neovim/runtime'))
        subprocess.run([str(editor), '--clean', '--headless', '-n', '-S', str(script)],
                       env=env, timeout=60, capture_output=True, stdin=subprocess.DEVNULL)
        results[name] = (directory / 'out').read_text()
    assert results['rust'] == results['c'], [
        (a, b) for a, b in zip(results['rust'].splitlines(), results['c'].splitlines())
        if a != b]
    return len(results['c'].splitlines())


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    objects = 'src/nvim/CMakeFiles/nvim_bin.dir/mouse.c.o'
    assert not (ROOT / 'build/reovim' / objects).exists(), 'mouse.c is still compiled'
    assert (ROOT / 'build/baseline' / objects).exists(), 'build/baseline lost mouse.c.o'
    defined = defined_symbols()
    functions = exported_functions()
    assert len(functions) == 15, len(functions)
    missing = [f for f in functions + list(HOSTS) + ['reovim_mouse_native_callbacks']
               if f not in defined]
    assert not missing, f'not defined by libreovim_core.a: {missing}'
    source = on_source()
    hosts = {host: initializer(source, host, kind) for host, kind in HOSTS.items()}
    code, scalar, pointer, copied = driver(source, hosts)
    c_file, binary = OUT / 'hosts.c', OUT / 'hosts'
    c_file.write_text(code)
    flags = ['cc', '-std=gnu11', '-O0', '-w', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I' + str(ROOT / p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                             'build/reovim/cmake.config', 'upstream/neovim/src']]
    link(flags + [str(c_file), str(LIBRARY),
                  *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),
                  '-o', str(binary)], binary.with_name('link_stubs.c'))
    subprocess.run([str(binary)], check=True)
    lines = run_script()
    report = {'retired': ['mouse.c'], 'functions': len(functions), 'hosts': len(HOSTS),
              'scalar_fields': scalar, 'pointer_fields': pointer, 'static_objects': copied,
              'callbacks': len(CALLBACKS), 'script_lines_compared': lines}
    (OUT / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()

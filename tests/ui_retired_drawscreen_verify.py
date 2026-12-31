"""Verify retirement of drawscreen.c under REOVIM_RUST_CORE.

(a) The C object is absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_screen_host` against the retired C initializer. The checks are generated from
    the ON-build source itself: each `.field = expr` of the initializer becomes a comparison
    of the Rust field with the C expression (`offsetof`/enums/constants by value, globals and
    functions by address, array initializers element by element), and every field of
    `ReovimScreenHost` in `reovim_screen_defs.h` must be covered. Fields that named a
    file-scope object or `static` callback of drawscreen.c are checked separately: the
    objects' initial values (including the "[Process suspended]" virtual text) and the
    behaviour of the ported `window_highlight` and `message_highlight` callbacks. The
    callback fields batch 16 removed (`REMOVED`: `screen.rs` calls their targets directly)
    are still in the retired initializer; they must be gone from `ReovimScreenHost`. Batch 21 h2
    turned the offset/scalar fields and the fields that held the address of a global or a
    file-scope object into the compile-time consts of `screen/consts.rs` (`CONVERTED`, the
    const is the field name in upper case) and `resize_event` into a direct call; they must be
    gone from `ReovimScreenHost` too (`tests/core_host_struct_removal_verify.py` checks each
    const against its C initializer expression). The file-scope objects therefore no longer
    have a host field; their initial values are checked against the C initializer text there.
(c) Every non-static function the ON build of drawscreen.c defined, and the host table, are
    defined by libreovim_core.a.
"""
from pathlib import Path
import re
import subprocess
import sys
import tempfile
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import link, nm_tool  # noqa: E402
from api_vim_native import vim_functions  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NVIM = ROOT/'upstream/neovim/src/nvim'
ARCHIVE = ROOT/'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT/'build/ui-retired-drawscreen'
FILE = 'drawscreen.c'
EXPORTS = sorted([
    'check_screensize', 'clearmode', 'comp_col', 'compute_foldcolumn',
    'conceal_check_cursor_line', 'conceal_cursor_line', 'default_grid_alloc', 'end_search_hl',
    'number_width', 'redrawWinline', 'redraw_all_later', 'redraw_buf_later',
    'redraw_buf_line_later', 'redraw_buf_range_later', 'redraw_buf_status_later',
    'redraw_curbuf_later', 'redraw_custom_title_later', 'redraw_later', 'redraw_statuslines',
    'redraw_win_range_later', 'redrawing', 'screen_invalidate_highlights', 'screen_resize',
    'screenclear', 'set_must_redraw', 'setcursor', 'setcursor_mayforce',
    'show_cursor_info_later', 'showmode', 'skip_showmode', 'start_search_hl',
    'status_redraw_all', 'status_redraw_buf', 'status_redraw_curbuf', 'unshowmode',
    'update_screen', 'win_cursorline_standout', 'win_draw_end', 'win_redraw_last_status',
    'win_scroll_lines', 'win_update_cursorline'])
HOSTS = ['reovim_screen_host']
# Initializer expressions naming file-scope objects / static callbacks of drawscreen.c.
LOCAL = {
    '&reovim_screen_recursive_update', '&reovim_screen_suspended_text',
    '&conceal_cursor_used',
    'reovim_screen_window_highlight', '&reovim_screen_allocating_grid', '&redraw_popupmenu',
    '&msg_grid_invalid', 'reovim_screen_message_highlight', '&resizing_autocmd',
    '&reovim_screen_may_intro'}
# Callback fields removed in batch 16; `screen.rs` calls the initializer's target directly.
REMOVED = {'terminal_suspended', 'send_window_extmark', 'draw_line', 'grid_clear_event',
           'show_intro', 'clear_message_event', 'intro_message'}
# Fields batch 21 h2 replaced by `screen/consts.rs` consts or a direct call.
CONVERTED = {m.lower() for m in re.findall(r'(?m)^pub\(crate\) const (\w+):',
                                            (ROOT/'crates/ui/src/screen/consts.rs').read_text())}
CONVERTED |= {'resize_event'}

DRIVER = r'''
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int failures;
#define CHK(field, expected) do { if ((uintptr_t)(field) != (uintptr_t)(expected)) { \
  fprintf(stderr, "%s: %#jx != %#jx (%s)\n", #field, (uintmax_t)(uintptr_t)(field), \
          (uintmax_t)(uintptr_t)(expected), #expected); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
// Objects the ported callbacks read or call; defined here so the driver can observe them.
int *hl_attr_active;
NS ns_hl_fast;

static void check_fields(void)
{
  const ReovimScreenHost *h = &reovim_screen_host;
@FIELDS@
}

static void check_locals(void)
{
  const ReovimScreenHost *h = &reovim_screen_host;
  // window_highlight == win_hl_attr(wp, hl)
  int global[HLF_COUNT], own[HLF_COUNT];
  for (int i = 0; i < HLF_COUNT; i++) { global[i] = 1000 + i; own[i] = 2000 + i; }
  hl_attr_active = global;
  win_T *wp = calloc(1, sizeof(win_T));
  for (int fast = -1; fast <= 0; fast++) {
    ns_hl_fast = fast;
    wp->w_ns_hl_attr = NULL;
    CHK(h->window_highlight(wp, HLF_C), win_hl_attr(wp, HLF_C));
    wp->w_ns_hl_attr = own;
    CHK(h->window_highlight(wp, HLF_C), win_hl_attr(wp, HLF_C));
    CHK(h->window_highlight(wp, HLF_MSG), win_hl_attr(wp, HLF_MSG));
  }
  CHK(h->window_highlight(wp, HLF_C), global[HLF_C]);
  ns_hl_fast = -1;
  CHK(h->window_highlight(wp, HLF_C), own[HLF_C]);
  free(wp);
  // message_highlight == HL_ATTR(HLF_MSG)
  CHK(h->message_highlight(), HL_ATTR(HLF_MSG));
}

int main(void)
{
  check_fields();
  check_locals();
  if (failures) { fprintf(stderr, "%d failures\n", failures); return 1; }
  printf("ok\n");
  return 0;
}
'''


def objects(build, name):
    return sorted(str(p.relative_to(build))
                  for p in build.glob('src/nvim/CMakeFiles/nvim_bin.dir/'+name+'.o'))


def on_build(name):
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NVIM/name)],
                          capture_output=True, text=True, check=True).stdout


def on_build_exports(text):
    """Non-static function definitions of the REOVIM_RUST_CORE=ON preprocessed source."""
    with tempfile.NamedTemporaryFile(mode='w', suffix='.c') as file:
        file.write(text)
        file.flush()
        found = vim_functions(file.name)
    return sorted(name for name, entry in found.items() if not entry[2].startswith('static'))


def split_top(text):
    items, depth, cur = [], 0, ''
    for ch in text:
        depth += ch in '({'
        depth -= ch in ')}'
        if ch == ',' and depth == 0:
            items.append(cur)
            cur = ''
        else:
            cur += ch
    items.append(cur)
    return [' '.join(i.split()) for i in items if i.strip()]


def initializer(source):
    start = source.index('const ReovimScreenHost reovim_screen_host = {')
    body = source[source.index('{', start)+1:source.index('\n};', start)]
    pairs = {}
    for item in split_top(body):
        m = re.fullmatch(r'\.(\w+)\s*=\s*(.*)', item)
        assert m, item
        assert m.group(1) not in pairs, m.group(1)
        pairs[m.group(1)] = m.group(2)
    return pairs


def header_fields():
    text = (ROOT/'tests/retired_headers/nvim/reovim_screen_defs.h').read_text()
    body = text[text.index('typedef struct ReovimScreenHost {'):text.index('} ReovimScreenHost;')]
    body = re.sub(r'//.*|/\*.*?\*/', '', body.split('{', 1)[1], flags=re.S)
    fields = []
    for decl in body.split(';'):
        decl = ' '.join(decl.split())
        if not decl:
            continue
        m = re.search(r'\(\s*\*\s*(\w+)\s*\)\s*\(', decl)
        if m:
            fields.append(m.group(1))
            continue
        for part in decl.split(','):
            fields.append(re.search(r'(\w+)\s*(\[\w+\])?\s*$', part).group(1))
    return fields


def checks(pairs, fields):
    assert REMOVED <= set(pairs), REMOVED - set(pairs)
    assert CONVERTED <= set(pairs), CONVERTED - set(pairs)
    back = (REMOVED | CONVERTED) & set(fields)
    assert not back, back
    pairs = {n: e for n, e in pairs.items() if n not in REMOVED | CONVERTED}
    unknown = set(pairs) - set(fields)
    assert not unknown, unknown
    out = []
    for name in fields:
        expr = pairs.get(name)
        if expr is None:
            out.append(f'  CHK(h->{name}, 0);')
        elif expr in LOCAL:
            continue  # check_locals()
        elif expr.startswith('{'):
            for i, item in enumerate(split_top(expr[1:-1])):
                out.append(f'  CHK(h->{name}[{i}], {item});')
        else:
            out.append(f'  CHK(h->{name}, {expr});')
    local = {e for n, e in initializer_pairs.items() if e in LOCAL and n not in CONVERTED}
    assert {pairs[n] for n in pairs if pairs[n] in LOCAL} == local
    return '\n'.join(out)


def main():
    # (a) objects
    assert not objects(ROOT/'build/reovim', FILE), objects(ROOT/'build/reovim', FILE)
    assert len(objects(ROOT/'build/baseline', FILE)) == 1, FILE

    # (c) symbols
    source = on_build(FILE)
    found = on_build_exports(source)
    assert found == EXPORTS, found
    expected = EXPORTS + HOSTS
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing

    # (b) host table: the driver uses the ON-build prologue of drawscreen.c (its includes and
    # the file-local WindowCorner enum), up to the host-table headers.
    marker = '#include "nvim/reovim_match_defs.h"\n'
    prologue = source[:source.index(marker) + len(marker)]
    prologue = ''.join(line for line in prologue.splitlines(keepends=True)
                       if 'generated.h' not in line)
    pairs = initializer(source)
    global initializer_pairs
    initializer_pairs = pairs
    fields = header_fields()
    driver = prologue + DRIVER.replace('@FIELDS@', checks(pairs, fields))
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'driver.c').write_text(driver)
    flags = ['cc', '-std=gnu11', '-O1', '-g', '-Wno-int-conversion',
             '-I/opt/homebrew/include', '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src','tests/retired_headers']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    run = subprocess.run([str(binary)], capture_output=True, text=True)
    assert run.returncode == 0 and run.stdout == 'ok\n', run.stderr
    print(f'{FILE} retired; reovim_screen_host matched ({len(fields)} fields, '
          f'{len(pairs) - len(REMOVED) - len(CONVERTED)} initialized, {len(REMOVED)} removed, '
          f'{len(CONVERTED)} converted); '
          f'{len(expected)} symbols defined by libreovim_core.a')


if __name__ == '__main__':
    main()

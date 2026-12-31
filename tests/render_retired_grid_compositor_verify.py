"""Verify retirement of grid.c and ui_compositor.c under REOVIM_RUST_CORE.

(a) The C objects are absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_grid_host` and `reovim_compositor_host` against the retired C initializers
    (offsets against `offsetof`, enums/flags against their C values, pointers against
    `&symbol`), the initial values of the file-scope statics the hosts point at, and the
    ported `static` callbacks named by the tables.
(c) Every non-static function the ON build of each file defined, both host tables and the
    non-static `layers` vector are defined by libreovim_core.a.
"""
from pathlib import Path
import subprocess
import sys
import tempfile
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import link, nm_tool  # noqa: E402
from api_vim_native import vim_functions  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NVIM = ROOT/'upstream/neovim/src/nvim'
ARCHIVE = ROOT/'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT/'build/render-retired-grid-compositor'
# Non-static functions of the ON build (EXITFREE entry points included).
FILES = {'grid.c': 40, 'ui_compositor.c': 20}
DATA = ['reovim_grid_host', 'reovim_compositor_host', 'layers']

DRIVER = r'''
#include <inttypes.h>
#include <limits.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
@INCLUDES@
static int failures;
#define EQ(field, expected) do { if ((intmax_t)(field) != (intmax_t)(expected)) { \
  fprintf(stderr, "%s: %jd != %jd\n", #field, (intmax_t)(field), (intmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
#define DISTINCT(a, b) do { if ((const void *)(a) == (const void *)(b)) { \
  fprintf(stderr, "%s aliases %s\n", #a, #b); failures++; } } while (0)
// Objects the ported compositor callback reads; defined here so the driver can observe it.
int *hl_attr_active;
extern const void *const reovim_grid_native_callbacks[5];
extern const void *const reovim_compositor_native_callbacks[5];
extern ReovimLayers layers;

static void check_grid(void)
{
  const ReovimGridHost *h = &reovim_grid_host;
  PTR(h->chars, &linebuf_char); PTR(h->attrs, &linebuf_attr); PTR(h->vcols, &linebuf_vcol);
  PTR(h->scratch, &linebuf_scratch);
  SET(h->size); EQ(*h->size, 0);
  SET(h->grid); PTR(*h->grid, NULL);
  SET(h->row); EQ(*h->row, -1); SET(h->col); EQ(*h->col, 0); SET(h->max); EQ(*h->max, 0);
  SET(h->first); EQ(*h->first, INT_MAX); SET(h->last); EQ(*h->last, 0);
  SET(h->clear); EQ(*h->clear, 0); SET(h->bg); EQ(*h->bg, 0);
  SET(h->clear_attr); EQ(*h->clear_attr, 0); SET(h->flags); EQ(*h->flags, 0);
  const void *state[] = {h->size, h->grid, h->row, h->col, h->max, h->first, h->last, h->clear,
                         h->bg, h->clear_attr, h->flags, h->last_handle};
  for (size_t i = 0; i < 12; i++) { for (size_t j = i + 1; j < 12; j++) { DISTINCT(state[i], state[j]); } }
  PTR(h->full_screen, &full_screen); PTR(h->debug, &rdb_flags);
  EQ(h->invalid, kOptRdbFlagInvalid); EQ(h->nodelta, kOptRdbFlagNodelta);
  PTR(h->exmode, &exmode_active);
  EQ(h->rightleft, SLF_RIGHTLEFT); EQ(h->wrap, SLF_WRAP); EQ(h->inc_vcol, SLF_INC_VCOL);
  PTR(h->default_grid, &default_grid); PTR(h->allocation, &reovim_allocation_host);
  PTR(h->glyph_insert, reovim_grid_native_callbacks[0]);
  PTR(h->glyph_at, reovim_grid_native_callbacks[1]);
  PTR(h->glyph_count, reovim_grid_native_callbacks[2]);
  PTR(h->glyph_clear, reovim_grid_native_callbacks[3]);
  PTR(h->glyph_destroy, reovim_grid_native_callbacks[4]);
  EQ(h->glyph_count(), 0);  // glyph_cache starts as SET_INIT
  PTR(h->scroll, ui_call_grid_scroll);
  PTR(h->arabic, &p_arshape); PTR(h->bidi, &p_tbidi);
  PTR(h->options, &reovim_option_host); PTR(h->regex, &reovim_regex_host);
  PTR(h->arabic_host, &reovim_arabic_host); PTR(h->first_break, utf8proc_grapheme_break);
  SET(h->last_handle); EQ(*h->last_handle, DEFAULT_GRID_HANDLE);
  PTR(h->highlight, &reovim_highlight_core_host); PTR(h->windows, &reovim_window_host);
  const size_t win[] = {offsetof(win_T, w_grid), offsetof(win_T, w_grid_alloc),
    offsetof(win_T, w_height_outer), offsetof(win_T, w_width_outer), offsetof(win_T, w_lines_size),
    offsetof(win_T, w_lines_valid), offsetof(win_T, w_lines),
    offsetof(win_T, w_config) + offsetof(WinConfig, border), offsetof(win_T, w_redr_border),
    offsetof(win_T, w_winrow_off), offsetof(win_T, w_wincol_off)};
  for (size_t i = 0; i < 11; i++) { EQ(h->win_offsets[i], win[i]); }
  const size_t config[] = {offsetof(WinConfig, border_attr), offsetof(WinConfig, border_chars),
    offsetof(WinConfig, title), offsetof(WinConfig, title_width), offsetof(WinConfig, title_pos),
    offsetof(WinConfig, title_chunks), offsetof(WinConfig, footer), offsetof(WinConfig, footer_width),
    offsetof(WinConfig, footer_pos), offsetof(WinConfig, footer_chunks)};
  for (size_t i = 0; i < 10; i++) { EQ(h->config_offsets[i], config[i]); }
  EQ(h->line_size, sizeof(wline_T));
  PTR(h->resizing, &resizing_screen); PTR(h->resize, ui_call_grid_resize);
  PTR(h->message_grid, &msg_grid);
  PTR(h->default_hl, &hl_attr_active);
  EQ(h->border_hl[0], HLF_BTITLE); EQ(h->border_hl[1], HLF_BFOOTER);
  PTR(h->decoration, &reovim_decoration_host); PTR(h->ui, &reovim_ui_host);
}

static void check_compositor(void)
{
  const ReovimCompositorHost *h = &reovim_compositor_host;
  PTR(h->windows, &reovim_window_host);
  PTR(h->layers, &layers); EQ(layers.size, 0); EQ(layers.capacity, 0); PTR(layers.items, NULL);
  SET(h->current); PTR(*h->current, NULL);
  PTR(h->default_grid, &default_grid); PTR(h->message_grid, &msg_grid);
  SET(h->composed_uis); EQ(*h->composed_uis, 0);
  SET(h->screen_valid); EQ(*h->screen_valid, true);
  SET(h->message_row); EQ(*h->message_row, INT_MAX);
  SET(h->message_scrolled); EQ(*h->message_scrolled, false);
  SET(h->separator_row); EQ(*h->separator_row, -1);
  SET(h->separator_char); EQ(*h->separator_char, schar_from_ascii(' '));
  SET(h->buffer_size); EQ(*h->buffer_size, 0);
  SET(h->chars); PTR(*h->chars, NULL); SET(h->attrs); PTR(*h->attrs, NULL);
  PTR(h->rows, &Rows); PTR(h->columns, &Columns); PTR(h->debug_flags, &rdb_flags);
  EQ(h->debug_compositor, kOptRdbFlagCompositor); EQ(h->debug_invalid, kOptRdbFlagInvalid);
  PTR(h->write_delay, &p_wd);
  const int *dbg[] = {h->debug_normal, h->debug_clear, h->debug_composed, h->debug_recompose};
  for (size_t i = 0; i < 4; i++) { SET(dbg[i]); EQ(*dbg[i], 0);
    for (size_t j = i + 1; j < 4; j++) { DISTINCT(dbg[i], dbg[j]); } }
  const void *state[] = {h->current, h->composed_uis, h->screen_valid, h->message_row,
    h->message_scrolled, h->separator_row, h->separator_char, h->buffer_size, h->chars, h->attrs};
  for (size_t i = 0; i < 10; i++) { for (size_t j = i + 1; j < 10; j++) { DISTINCT(state[i], state[j]); } }
  EQ(h->space, schar_from_ascii(' '));
#ifdef ORDER_BIG_ENDIAN
  EQ(h->braille_space, 0xe2a08000);
#else
  EQ(h->braille_space, 0x0080a0e2);
#endif
  PTR(h->reserve_layers, reovim_compositor_native_callbacks[0]);
  PTR(h->separator_highlight, reovim_compositor_native_callbacks[1]);
  PTR(h->invalid_position, reovim_compositor_native_callbacks[2]);
  PTR(h->check_size, reovim_compositor_native_callbacks[3]);
  PTR(h->resized, reovim_compositor_native_callbacks[4]);
  PTR(h->cursor_event, ui_composed_call_grid_cursor_goto);
  PTR(h->raw_event, ui_composed_call_raw_line); PTR(h->scroll_event, ui_composed_call_grid_scroll);
  PTR(h->resize_event, ui_composed_call_grid_resize); PTR(h->flush, ui_call_flush);
  PTR(h->sleep, os_sleep);
  PTR(h->ui, &reovim_ui_host); PTR(h->groups, &reovim_highlight_group_boundary_host);
  PTR(h->grids, &reovim_grid_host);

  // Ported `static` callbacks: same behaviour as the C one-liners (NDEBUG build: the
  // size checks and the DLOG are no-ops).
  int attrs[HLF_COUNT];
  for (int i = 0; i < HLF_COUNT; i++) { attrs[i] = 1000 + i; }
  hl_attr_active = attrs;
  EQ(h->separator_highlight(), 1000 + HLF_MSGSEP);
  h->resized(3, 4); h->check_size(1000, 1000); h->invalid_position(true, 1, 2);
}

int main(void)
{
  check_grid();
  check_compositor();
  if (failures) return 1;
  puts("ok");
  return 0;
}
'''

DECLS = '''
bool utf8proc_grapheme_break(int32_t, int32_t);
extern const ReovimCompositorHost reovim_compositor_host;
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


def main():
    # (a) objects
    for name in FILES:
        assert not objects(ROOT/'build/reovim', name), objects(ROOT/'build/reovim', name)
        assert len(objects(ROOT/'build/baseline', name)) == 1, name

    # (c) symbols
    expected = []
    for name, count in FILES.items():
        found = on_build_exports(on_build(name))
        assert len(found) == count, (name, len(found), found)
        expected += found
    expected += DATA
    assert len(set(expected)) == len(expected), 'duplicate export'
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing

    # (b) host tables: the driver includes exactly the headers of both retired files.
    includes = sorted({line for name in FILES for line in on_build(name).splitlines()
                       if line.startswith('#include') and 'generated.h' not in line})
    driver = DRIVER.replace('@INCLUDES@', '\n'.join(includes) + DECLS)
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'driver.c').write_text(driver)
    flags = ['cc', '-std=gnu11', '-O1', '-g', '-DREOVIM_RUST_CORE', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    run = subprocess.run([str(binary)], check=True, stdout=subprocess.PIPE, text=True).stdout
    assert run.strip() == 'ok', run
    print(f'{len(FILES)} C objects retired; reovim_grid_host and reovim_compositor_host matched; '
          f'{len(expected)} symbols defined by libreovim_core.a')


if __name__ == '__main__':
    main()

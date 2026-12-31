"""Verify retirement of cursor.c and cursor_shape.c under REOVIM_RUST_CORE.

(a) The C objects are absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_cursor_host` and `reovim_cursor_shape_host` against the retired C initializers
    (offsets against `offsetof`, pointers against `&symbol`, the ported static callbacks
    for presence), the initial contents of the Rust-exported `shape_table` row by row
    against the original C initializer, and the compile-time mode constants both retired
    files asserted for the Rust kernels.
(c) Every non-static function the ON build of the two files defined, `shape_table` and the
    two host tables are defined by libreovim_core.a.

nvim/reovim_cursor_defs.h was deleted by the Wave 2 bridge-header removal (PR #392); the
driver carries its last `ReovimCursorHost` definition (still the layout of the Rust host),
with pointers to host types that went with it spelled `const void *`. nvim/reovim_plines_defs.h
went with #402 (Wave 3); `reovim_plines_host` is declared opaque, it is only compared by address.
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
OUT = ROOT/'build/display-retired-cursor'
FILES = {'cursor.c': 22, 'cursor_shape.c': 6}
DATA = ['reovim_cursor_host', 'reovim_cursor_shape_host', 'shape_table']

DRIVER = r'''
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include "nvim/buffer_defs.h"
#include "nvim/change.h"
#include "nvim/cursor_shape.h"
#include "nvim/drawscreen.h"
#include "nvim/fold.h"
#include "nvim/globals.h"
#include "nvim/mark.h"
#include "nvim/memline.h"
#include "nvim/option.h"
#include "nvim/option_vars.h"
#include "nvim/plines.h"
#include "nvim/state.h"
#include "nvim/state_defs.h"
// Last definition of the deleted nvim/reovim_cursor_defs.h.
typedef struct ReovimCursorHost {
 const void * values;
 const void * memline;
 const void * plines;
 const void * mbyte;
 void * current_win;
 void * current_buf;
 const int * state;
 const int * restart;
 const bool * visual_active;
 char ** selection;
 pos_T * visual;
 size_t win_cursor;
 size_t win_buffer;
 size_t win_valid;
 size_t win_virtcol;
 size_t win_curswant;
 size_t win_set_curswant;
 size_t win_view_width;
 size_t win_wrap;
 size_t win_leftcol;
 size_t buf_lines;
 unsigned (*ve_flags)(void *);
 bool (*virtual_active)(void *);
 bool (*breaks)(int,int,int *);
 int (*replace)(int,char *,bool);
 void (*inserted)(int,int,int,int);
 void (*adjust)(void *,pos_T *);
 bool (*any_fold)(void *);
 bool (*fold)(void *,int,int *,int *);
 int64_t (*sidescroll)(void *);
 void (*redraw)(void *);
} ReovimCursorHost;
extern const ReovimCursorHost reovim_cursor_host;
#include "nvim/reovim_cursor_shape_defs.h"
// nvim/reovim_plines_defs.h was deleted by #402 (Phase 2I Wave 3); the plines host is only
// compared by address.
extern const char reovim_plines_host;
#include "utf8proc.h"
static int failures;
#define EQ(field, expected) do { if ((uintmax_t)(field) != (uintmax_t)(expected)) { \
  fprintf(stderr, "%s: %ju != %ju\n", #field, (uintmax_t)(field), (uintmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
// The original shape_table initializer of cursor_shape.c, verbatim.
static const cursorentry_T original[SHAPE_IDX_COUNT] = {
  { "normal", 0, 0, 0, 700, 400, 250, 0, 0, "n", SHAPE_CURSOR + SHAPE_MOUSE },
  { "visual", 0, 0, 0, 700, 400, 250, 0, 0, "v", SHAPE_CURSOR + SHAPE_MOUSE },
  { "insert", 0, 0, 0, 700, 400, 250, 0, 0, "i", SHAPE_CURSOR + SHAPE_MOUSE },
  { "replace", 0, 0, 0, 700, 400, 250, 0, 0, "r", SHAPE_CURSOR + SHAPE_MOUSE },
  { "cmdline_normal", 0, 0, 0, 700, 400, 250, 0, 0, "c", SHAPE_CURSOR + SHAPE_MOUSE },
  { "cmdline_insert", 0, 0, 0, 700, 400, 250, 0, 0, "ci", SHAPE_CURSOR + SHAPE_MOUSE },
  { "cmdline_replace", 0, 0, 0, 700, 400, 250, 0, 0, "cr", SHAPE_CURSOR + SHAPE_MOUSE },
  { "operator", 0, 0, 0, 700, 400, 250, 0, 0, "o", SHAPE_CURSOR + SHAPE_MOUSE },
  { "visual_select", 0, 0, 0, 700, 400, 250, 0, 0, "ve", SHAPE_CURSOR + SHAPE_MOUSE },
  { "cmdline_hover", 0, 0, 0,   0,   0,   0, 0, 0, "e", SHAPE_MOUSE },
  { "statusline_hover", 0, 0, 0,   0,   0,   0, 0, 0, "s", SHAPE_MOUSE },
  { "statusline_drag", 0, 0, 0,   0,   0,   0, 0, 0, "sd", SHAPE_MOUSE },
  { "vsep_hover", 0, 0, 0,   0,   0,   0, 0, 0, "vs", SHAPE_MOUSE },
  { "vsep_drag", 0, 0, 0,   0,   0,   0, 0, 0, "vd", SHAPE_MOUSE },
  { "more", 0, 0, 0,   0,   0,   0, 0, 0, "m", SHAPE_MOUSE },
  { "more_lastline", 0, 0, 0,   0,   0,   0, 0, 0, "ml", SHAPE_MOUSE },
  { "showmatch", 0, 0, 0, 100, 100, 100, 0, 0, "sm", SHAPE_CURSOR },
  { "terminal", 0, 0, 0, 0, 0, 0, 0, 0, "t", SHAPE_CURSOR },
};
int main(void)
{
  const ReovimCursorHost *c = &reovim_cursor_host;
  PTR(c->values, &reovim_value_host); PTR(c->memline, &reovim_memline_host);
  PTR(c->plines, &reovim_plines_host); PTR(c->mbyte, &reovim_mbyte_host);
  PTR(c->current_win, &curwin); PTR(c->current_buf, &curbuf); PTR(c->state, &State);
  PTR(c->restart, &restart_edit); PTR(c->visual_active, &VIsual_active);
  PTR(c->selection, &p_sel); PTR(c->visual, &VIsual);
  EQ(c->win_cursor, offsetof(win_T, w_cursor)); EQ(c->win_buffer, offsetof(win_T, w_buffer));
  EQ(c->win_valid, offsetof(win_T, w_valid)); EQ(c->win_virtcol, offsetof(win_T, w_virtcol));
  EQ(c->win_curswant, offsetof(win_T, w_curswant));
  EQ(c->win_set_curswant, offsetof(win_T, w_set_curswant));
  EQ(c->win_view_width, offsetof(win_T, w_view_width)); EQ(c->win_wrap, offsetof(win_T, w_p_wrap));
  EQ(c->win_leftcol, offsetof(win_T, w_leftcol)); EQ(c->buf_lines, offsetof(buf_T, b_ml.ml_line_count));
  // reovim_cursor_ve/_virtual/_adjust/_fold/_sidescroll only forwarded their arguments.
  PTR(c->ve_flags, get_ve_flags); PTR(c->virtual_active, virtual_active);
  PTR(c->breaks, utf8proc_grapheme_break_stateful); PTR(c->replace, ml_replace);
  PTR(c->inserted, inserted_bytes); PTR(c->adjust, mark_mb_adjustpos);
  PTR(c->fold, hasFolding); PTR(c->sidescroll, get_sidescrolloff_value);
  // reovim_cursor_anyfold (int -> bool) and reovim_cursor_redraw (UPD_NOT_VALID) are ported.
  SET(c->any_fold); SET(c->redraw);
  // typedef reovim_check_cursor_constants of the retired cursor.c.
  EQ(MAXCOL, 0x7fffffff); EQ(MODE_INSERT, 0x10); EQ(MODE_TERMINAL, 0x80); EQ(VALID_VIRTCOL, 4);
  EQ(kOptVeFlagAll, 4); EQ(kOptVeFlagOnemore, 8); EQ(UPD_NOT_VALID, 40);
  EQ(sizeof(CharsizeArg), 256); EQ(_Alignof(CharsizeArg), 8);

  const ReovimCursorShapeHost *s = &reovim_cursor_shape_host;
  PTR(s->table, shape_table); PTR(s->option, &p_guicursor); PTR(s->state, &State);
  PTR(s->finish_operator, &finish_op); PTR(s->visual, &VIsual_active); PTR(s->selection, &p_sel);
  PTR(s->text, &reovim_text_host); PTR(s->groups, &reovim_highlight_group_boundary_host);
  PTR(s->commandline, &reovim_command_boundary_host); PTR(s->ui, &reovim_ui_host);
  PTR(s->decorations, &reovim_decoration_host); PTR(s->options, &reovim_option_host);
  SET(s->unknown_mode);  // reovim_shape_unknown_mode (WLOG) is ported.
  EQ(sizeof shape_table, sizeof original);
  for (int i = 0; i < SHAPE_IDX_COUNT; i++) {
    const cursorentry_T *g = &shape_table[i], *w = &original[i];
    if (strcmp(g->full_name, w->full_name) || strcmp(g->name, w->name) || g->shape != w->shape
        || g->mshape != w->mshape || g->percentage != w->percentage || g->blinkwait != w->blinkwait
        || g->blinkon != w->blinkon || g->blinkoff != w->blinkoff || g->id != w->id
        || g->id_lm != w->id_lm || g->used_for != w->used_for) {
      fprintf(stderr, "shape_table[%d] differs\n", i); failures++;
    }
  }
  // _Static_asserts of the retired cursor_shape.c (Rust mode table indices and constants).
  EQ(SHAPE_IDX_COUNT, 18); EQ(SHAPE_IDX_N, 0); EQ(SHAPE_IDX_V, 1); EQ(SHAPE_IDX_I, 2);
  EQ(SHAPE_IDX_R, 3); EQ(SHAPE_IDX_C, 4); EQ(SHAPE_IDX_CI, 5); EQ(SHAPE_IDX_CR, 6);
  EQ(SHAPE_IDX_O, 7); EQ(SHAPE_IDX_VE, 8); EQ(SHAPE_IDX_SM, 16); EQ(SHAPE_IDX_TERM, 17);
  EQ(SHAPE_BLOCK, 0); EQ(SHAPE_HOR, 1); EQ(SHAPE_VER, 2); EQ(SHAPE_MOUSE, 1); EQ(SHAPE_CURSOR, 2);
  EQ(MODE_SHOWMATCH, 0x6010); EQ(MODE_CMDLINE, 8); EQ(REPLACE_FLAG, 0x100);
  EQ(VREPLACE_FLAG, 0x200); EQ(LOGLVL_WRN, 3);
  if (failures) return 1;
  puts("ok");
  return 0;
}
'''


def objects(build):
    return sorted(str(p.relative_to(build)) for f in FILES
                  for p in build.glob('src/nvim/CMakeFiles/nvim_bin.dir/'+f+'.o'))


def on_build_exports(text):
    """Non-static function definitions of the REOVIM_RUST_CORE=ON preprocessed source."""
    on = subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2'], input=text, capture_output=True,
                        text=True, check=True).stdout
    with tempfile.NamedTemporaryFile(mode='w', suffix='.c') as file:
        file.write(on)
        file.flush()
        found = vim_functions(file.name)
    return sorted(name for name, entry in found.items() if not entry[2].startswith('static'))


def main():
    # (a) objects
    assert not objects(ROOT/'build/reovim'), objects(ROOT/'build/reovim')
    assert len(objects(ROOT/'build/baseline')) == len(FILES), objects(ROOT/'build/baseline')

    # (c) symbols
    expected = []
    for name, count in FILES.items():
        found = on_build_exports((NVIM/name).read_text())
        assert len(found) == count, (name, found)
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

    # (b) host tables and shape_table
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'driver.c').write_text(DRIVER)
    flags = ['cc', '-std=gnu11', '-O1', '-g', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src','tests/retired_headers']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    subprocess.run([str(binary)], check=True, stdout=subprocess.PIPE, text=True)
    print(f'{len(objects(ROOT/"build/baseline"))} C objects retired; reovim_cursor_host, '
          f'reovim_cursor_shape_host and shape_table matched; '
          f'{len(expected)} symbols defined by libreovim_core.a')


if __name__ == '__main__':
    main()

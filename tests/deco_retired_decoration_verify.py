"""Verify retirement of decoration.c under REOVIM_RUST_CORE.

(a) The C object is absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_decoration_host` / `reovim_decoration_lifecycle_host` against the retired C
    initializers (offsets against `offsetof`, pointers against `&symbol`), and the initial
    values of the three globals the file defined.
(c) Every non-static function and global the ON build of the file defined is defined by
    libreovim_core.a.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_{decoration,marktree,sign,
extmark}_defs.h while Rust still exports `reovim_decoration_host` with the same layout; the
driver carries the last `ReovimDecorationHost` definition of that header, with pointers to
host types that went with it spelled `const void *`, and declares the hosts it compares
addresses with as opaque objects.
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
OUT = ROOT/'build/deco-retired-decoration'
FILES = ('decoration.c',)
GLOBALS = ['decor_freelist', 'to_free_virt', 'to_free_sh']
HOSTS = ['reovim_decoration_host', 'reovim_decoration_lifecycle_host']

DRIVER = r'''
#include <stdio.h>
#include <stdint.h>
#include "nvim/buffer_defs.h"
#include "nvim/decoration.h"
#include "nvim/reovim_decoration_lifecycle_defs.h"
#include "nvim/reovim_grid_defs.h"
#include "nvim/reovim_screen_defs.h"
#include "nvim/reovim_highlight_group_boundary_defs.h"
// Last definition of the deleted nvim/reovim_decoration_defs.h.
struct ReovimDecorationHost {
 void *items;
 uint32_t *freelist;
 DecorVirtText **pending_virtual;
 uint32_t *pending_sign;
 const bool *running;
 win_T **state_window;
 DecorSignHighlight *(*reserve_sign)(void);
 const void *windows;
 int *sign_add_id;
 size_t win_min_sign_width, win_nrwidth_width, win_nrwidth_line_count;
 size_t buf_sign_count, buf_sign_max;
 const void *views;
 uint32_t (*sign_meta)(buf_T *);
 size_t buf_marktree, win_conceallevel, win_sign_width, buf_sign_auto;
 DecorRangeSlot *(*reserve_slot)(DecorState *);
 void (*reserve_index)(DecorState *);
 bool (*visible_namespace)(uint32_t, win_T *);
 uint32_t (*meta_total)(buf_T *, int);
 const void *provider_host;
 bool (*has_folding)(win_T *, linenr_T);
 void (*splice_lines)(VirtLines *, VirtLines);
 void (*put_dict)(Dict *, const char *, Object);
 Object (*arena_string)(Arena *, const char *);
 Array (*text_array)(VirtText, bool, Arena *);
 Array (*arena_array)(Arena *, size_t);
 const char *const *highlight_modes;
 const char *const *virtual_positions;
 const void *groups;
 const void *grids;
 const void *screen;
 const void *marktree;
 const void *lifecycle;
 const void *signs;
 const void *extmarks;
};
extern const char reovim_storage_view_host, reovim_marktree_host,
  reovim_sign_host, reovim_extmark_host;
extern uint32_t decor_freelist, to_free_sh;
extern DecorVirtText *to_free_virt;
Array reovim_api_virt_text_to_array_native(VirtText, bool, Arena *);
Array reovim_api_direct_arena_array(Arena *, size_t);
static int failures;
#define EQ(field, expected) do { if ((uintmax_t)(field) != (uintmax_t)(expected)) { \
  fprintf(stderr, "%s: %ju != %ju\n", #field, (uintmax_t)(field), (uintmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
int main(void)
{
  const ReovimDecorationHost *d = &reovim_decoration_host;
  PTR(d->items, &decor_items); PTR(d->freelist, &decor_freelist);
  PTR(d->pending_virtual, &to_free_virt); PTR(d->pending_sign, &to_free_sh);
  PTR(d->running, &decor_state.running_decor_provider); PTR(d->state_window, &decor_state.win);
  PTR(d->windows, &reovim_window_host);
  SET(d->sign_add_id);  // `static int sign_add_id` moved into Rust
  EQ(*d->sign_add_id, 0);
  EQ(d->win_min_sign_width, offsetof(win_T, w_minscwidth));
  EQ(d->win_nrwidth_width, offsetof(win_T, w_nrwidth_width));
  EQ(d->win_nrwidth_line_count, offsetof(win_T, w_nrwidth_line_count));
  EQ(d->buf_sign_count, offsetof(buf_T, b_signcols.count[0]));
  EQ(d->buf_sign_max, offsetof(buf_T, b_signcols.max));
  PTR(d->views, &reovim_storage_view_host);
  EQ(d->buf_marktree, offsetof(buf_T, b_marktree));
  EQ(d->win_conceallevel, offsetof(win_T, w_p_cole));
  EQ(d->win_sign_width, offsetof(win_T, w_scwidth));
  EQ(d->buf_sign_auto, offsetof(buf_T, b_signcols.autom));
  // Static callbacks of decoration.c (and the static inline ns_in_win), ported to Rust.
  SET(d->reserve_sign); SET(d->sign_meta); SET(d->reserve_slot); SET(d->reserve_index);
  SET(d->visible_namespace); SET(d->meta_total); SET(d->has_folding); SET(d->splice_lines);
  SET(d->put_dict); SET(d->arena_string);
  PTR(d->provider_host, &reovim_decor_provider_host);
  PTR(d->text_array, reovim_api_virt_text_to_array_native);
  PTR(d->arena_array, reovim_api_direct_arena_array);
  PTR(d->highlight_modes, hl_mode_str); PTR(d->virtual_positions, virt_text_pos_str);
  PTR(d->groups, &reovim_highlight_group_boundary_host); PTR(d->grids, &reovim_grid_host);
  PTR(d->screen, &reovim_screen_host); PTR(d->marktree, &reovim_marktree_host);
  PTR(d->lifecycle, &reovim_decoration_lifecycle_host); PTR(d->signs, &reovim_sign_host);
  PTR(d->extmarks, &reovim_extmark_host);

  const ReovimDecorationLifecycleHost *l = &reovim_decoration_lifecycle_host;
  PTR(l->allocation, &reovim_allocation_host); PTR(l->decoration, &reovim_decoration_host);
  PTR(l->state, &decor_state); PTR(l->groups, &reovim_highlight_group_boundary_host);
  SET(l->any_folding);

  EQ(decor_freelist, UINT32_MAX); EQ(to_free_sh, UINT32_MAX); PTR(to_free_virt, NULL);
  if (failures) return 1;
  puts("decoration retired hosts matched");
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
    assert len(objects(ROOT/'build/baseline')) == 1, objects(ROOT/'build/baseline')

    # (c) symbols
    expected = on_build_exports((NVIM/'decoration.c').read_text())
    assert len(expected) == 42, expected
    expected += GLOBALS + HOSTS
    assert len(set(expected)) == len(expected), 'duplicate export'
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing

    # (b) host tables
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
    subprocess.run([str(binary)], check=True)
    print(f'{len(objects(ROOT/"build/baseline"))} C object retired; {len(expected)} symbols '
          'defined by libreovim_core.a')


if __name__ == '__main__':
    main()

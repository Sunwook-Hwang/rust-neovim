"""Verify retirement of extmark.c and decoration_provider.c under REOVIM_RUST_CORE.

(a) The two C objects are absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_extmark_host` and `reovim_decor_provider_host` against the retired C
    initializers (offsets and constants against the C expressions, pointers against `&symbol`).
(c) Every non-static function the ON build of the two files defined is defined by
    libreovim_core.a.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_{extmark,decoration_provider,
decoration_diagnostic}_defs.h, dropped `reovim_decoration_diagnostic_host` from the Rust core
(checked absent in (c)) and the `diagnostics` field that pointed at it from the provider host.
The driver carries the last definitions of the two remaining host types (without
`diagnostics`, matching the Rust layout), with pointers to host types that went with the
headers spelled `const void *`.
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
OUT = ROOT/'build/deco-retired-extmark-provider'
FILES = ('extmark.c', 'decoration_provider.c')
HOSTS = ['reovim_extmark_host', 'reovim_decor_provider_host']
RETIRED_HOSTS = ['reovim_decoration_diagnostic_host']

DRIVER = r'''
#include <lauxlib.h>
#include <stdio.h>
#include "nvim/api/private/defs.h"
#include "nvim/buffer_defs.h"
#include "nvim/decoration.h"
#include "nvim/extmark.h"
#include "nvim/globals.h"
#include "nvim/highlight.h"
#include "nvim/marktree_defs.h"
#include "nvim/reovim_decoration_lifecycle_defs.h"
#include "nvim/reovim_highlight_core_defs.h"
// Last definitions of the deleted nvim/reovim_{extmark,decoration_provider}_defs.h.
typedef struct {
 const void *tree; const void *decoration;
 const void *memline; const void *undo;
 void **current; const int *splice_pending;
 size_t namespace,sign_count_len;
 const void *lifecycle;
 const void *updates;
} ReovimExtmarkHost;
extern const ReovimExtmarkHost reovim_extmark_host;
struct ReovimDecorProviderHost {
 void *providers;
 int *textlock;
 const uint64_t *display_tick;
 bool *running;
 const int *current_end;
 const int *future_begin;
 const size_t *ranges_size;
 int *active_namespace;
 int no_ref;
 size_t win_handle, win_buffer, win_topline, win_botline;
 size_t buf_handle, buf_lines, buf_marktree, tree_keys;
 bool (*to_bool)(Object, bool, Error *);
 void (*free_object)(Object);
 void (*free_array)(Array);
 DecorProvider *(*reserve)(size_t);
 const void *decorations;
 const void *highlight;
};
extern const char reovim_marktree_host, reovim_memline_host, reovim_storage_undo_host,
  reovim_storage_update_host;
bool reovim_api_indirect_reovim_provider_bool(Object, bool, Error *);
void reovim_api_direct_api_free_object(Object);
void reovim_api_direct_api_free_array(Array);
static int failures;
#define EQ(field, expected) do { if ((intmax_t)(field) != (intmax_t)(expected)) { \
  fprintf(stderr, "%s: %jd != %jd\n", #field, (intmax_t)(field), (intmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
int main(void)
{
  const ReovimExtmarkHost *e = &reovim_extmark_host;
  PTR(e->tree, &reovim_marktree_host); PTR(e->decoration, &reovim_decoration_host);
  PTR(e->memline, &reovim_memline_host); PTR(e->undo, &reovim_storage_undo_host);
  PTR(e->current, (void **)&curbuf); PTR(e->splice_pending, &curbuf_splice_pending);
  EQ(e->namespace, offsetof(buf_T, b_extmark_ns));
  EQ(e->sign_count_len, sizeof(((buf_T *)0)->b_signcols.count) / sizeof(int));
  PTR(e->lifecycle, &reovim_decoration_lifecycle_host);
  PTR(e->updates, &reovim_storage_update_host);

  const ReovimDecorProviderHost *p = &reovim_decor_provider_host;
  // providers names the ported static `decor_providers` kvec, still KV_INITIAL_VALUE here.
  SET(p->providers);
  const kvec_t(DecorProvider) *providers = p->providers;
  EQ(providers->size, 0); EQ(providers->capacity, 0); PTR(providers->items, NULL);
  PTR(p->textlock, &textlock); PTR(p->display_tick, &display_tick);
  PTR(p->running, &decor_state.running_decor_provider);
  PTR(p->current_end, &decor_state.current_end); PTR(p->future_begin, &decor_state.future_begin);
  PTR(p->ranges_size, &decor_state.ranges_i.size); PTR(p->active_namespace, &ns_hl_active);
  EQ(p->no_ref, LUA_NOREF);
  EQ(p->win_handle, offsetof(win_T, handle)); EQ(p->win_buffer, offsetof(win_T, w_buffer));
  EQ(p->win_topline, offsetof(win_T, w_topline)); EQ(p->win_botline, offsetof(win_T, w_botline));
  EQ(p->buf_handle, offsetof(buf_T, handle));
  EQ(p->buf_lines, offsetof(buf_T, b_ml.ml_line_count));
  EQ(p->buf_marktree, offsetof(buf_T, b_marktree)); EQ(p->tree_keys, offsetof(MarkTree, n_keys));
  PTR(p->to_bool, reovim_api_indirect_reovim_provider_bool);
  PTR(p->free_object, reovim_api_direct_api_free_object);
  PTR(p->free_array, reovim_api_direct_api_free_array);
  SET(p->reserve);  // the ported static reovim_provider_reserve (kv_a)
  PTR(p->decorations, &reovim_decoration_host); PTR(p->highlight, &reovim_highlight_core_host);
  if (failures) return 1;
  puts("extmark/decoration_provider retired hosts matched");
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
    assert len(objects(ROOT/'build/baseline')) == 2, objects(ROOT/'build/baseline')

    # (c) symbols
    expected = []
    for f, count in zip(FILES, (14, 12)):
        names = on_build_exports((NVIM/f).read_text())
        assert len(names) == count, (f, names)
        expected += names
    expected += HOSTS
    assert len(set(expected)) == len(expected), 'duplicate export'
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing
    revived = [s for s in RETIRED_HOSTS if s in defined]
    assert not revived, revived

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
    print(f'{len(objects(ROOT/"build/baseline"))} C objects retired; {len(expected)} symbols '
          'defined by libreovim_core.a')


if __name__ == '__main__':
    main()

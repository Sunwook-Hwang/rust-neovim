"""Verify retirement of garray.c and memory.c under REOVIM_RUST_CORE.

(a) The C objects are absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_array_host` and `reovim_allocation_host` against the retired C initializers
    (pointers against `&symbol`, the `N_()` literal byte for byte, the file-scope statics the
    table points at against their initial values), checks that the ported `static` allocator
    callbacks go through the `UNIT_TESTING` hooks `mem_malloc`/`mem_calloc`/`mem_realloc`/
    `mem_free` exactly as the C ones did, and drives the exported garray/arena entry points.
(c) Every non-static function the ON release build of the two files defined (`EXITFREE` off,
    `HAVE_STRNLEN` on), the two host tables and the four `mem_*` hooks are defined by
    libreovim_core.a; `free_all_mem`/`entered_free_all_mem` (EXITFREE only, cargo feature
    `exitfree`) are not.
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
OUT = ROOT/'build/core-retired-garray-memory'
FILES = ('garray.c', 'memory.c')
DATA = ['reovim_array_host', 'reovim_allocation_host',
        'mem_malloc', 'mem_free', 'mem_calloc', 'mem_realloc']
EXITFREE_ONLY = ['free_all_mem', 'entered_free_all_mem']

DRIVER = r'''
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include "nvim/errors.h"
#include "nvim/garray.h"
#include "nvim/globals.h"
#include "nvim/memfile.h"
#include "nvim/memory.h"
#include "nvim/message.h"
#include "nvim/path.h"
#include "nvim/strings.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/reovim_garray_defs.h"
extern MemMalloc mem_malloc;
extern MemFree mem_free;
extern MemCalloc mem_calloc;
extern MemRealloc mem_realloc;
void preserve_exit(const char *);
static int failures;
#define EQ(field, expected) do { if ((uintmax_t)(field) != (uintmax_t)(expected)) { \
  fprintf(stderr, "%s: %ju != %ju\n", #field, (uintmax_t)(field), (uintmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
static int hook_calls[4];
static void *hook_malloc(size_t n) { hook_calls[0]++; return malloc(n); }
static void *hook_calloc(size_t n, size_t s) { hook_calls[1]++; return calloc(n, s); }
static void *hook_realloc(void *p, size_t n) { hook_calls[2]++; return realloc(p, n); }
static void hook_free(void *p) { hook_calls[3]++; free(p); }
int main(void)
{
  // reovim_array_host = { xmalloc, xrealloc, xfree, sort_strings, path_fnamecmp, reovim_array_warn }
  const ReovimArrayHost *a = &reovim_array_host;
  PTR(a->alloc, xmalloc); PTR(a->realloc, xrealloc); PTR(a->free, xfree);
  PTR(a->sort, sort_strings); PTR(a->compare, path_fnamecmp); SET(a->warn);

  const ReovimAllocationHost *h = &reovim_allocation_host;
  // The UNIT_TESTING hooks start as the libc allocator.
  PTR(mem_malloc, malloc); PTR(mem_free, free); PTR(mem_calloc, calloc); PTR(mem_realloc, realloc);
  SET(h->malloc); SET(h->calloc); SET(h->realloc); SET(h->free); SET(h->report);
  PTR(h->release_scrollback, clear_sb_text); PTR(h->release_memfiles, mf_release_all);
  PTR(h->exit, preserve_exit);
  PTR(h->out_of_memory, e_outofmem);
  if (strcmp(h->too_large, N_("Nvim: Data too large to fit into virtual memory space\n")) != 0) {
    fprintf(stderr, "too_large differs\n"); failures++;
  }
  SET(h->trying); EQ(*h->trying, false);
  PTR(h->reported, &did_outofmem_msg); PTR(h->silent, &emsg_silent);
  SET(h->reuse); PTR(*h->reuse, NULL); SET(h->reused); EQ(*h->reused, 0);
  PTR(h->allocated, &arena_alloc_count);

  // The ported static callbacks call through the hooks (malloc -> mem_malloc, ...).
  mem_malloc = hook_malloc; mem_calloc = hook_calloc; mem_realloc = hook_realloc; mem_free = hook_free;
  void *p = h->malloc(8); p = h->realloc(p, 16); h->free(p); h->free(h->calloc(2, 4));
  char *s = xstrdup("abc"); xfree(s);
  EQ(hook_calls[0], 2); EQ(hook_calls[1], 1); EQ(hook_calls[2], 1); EQ(hook_calls[3], 3);
  mem_malloc = malloc; mem_calloc = calloc; mem_realloc = realloc; mem_free = free;

  // Exported entry points reach the kernels with these tables.
  garray_T ga;
  ga_init(&ga, 1, 10);
  ga_concat(&ga, "hi"); ga_concat_len(&ga, " there", 6); ga_append(&ga, NUL);
  if (strcmp(ga.ga_data, "hi there") != 0) { fprintf(stderr, "garray content\n"); failures++; }
  EQ(ga.ga_maxlen, 10);
  ga_clear(&ga); PTR(ga.ga_data, NULL);
  Arena arena = ARENA_EMPTY;
  char *dup = arena_memdupz(&arena, "xyz", 3);
  if (strcmp(dup, "xyz") != 0) { fprintf(stderr, "arena_memdupz\n"); failures++; }
  arena_mem_free(arena_finish(&arena));
  EQ(*h->reused, 1);  // the block went back to the reuse list of the Rust state
  EQ(strequal(NULL, NULL), 1); EQ(strnequal("abc", "abd", 2), 1);
  if (failures) return 1;
  puts("ok");
  return 0;
}
'''


def objects(build):
    return sorted(str(p.relative_to(build)) for f in FILES
                  for p in build.glob('src/nvim/CMakeFiles/nvim_bin.dir/'+f+'.o'))


def on_build_exports(text):
    """Non-static function definitions of the REOVIM_RUST_CORE=ON release source."""
    on = subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-UREOVIM_ABI_DRIVER', '-DHAVE_STRNLEN',
                         '-UEXITFREE', '-x2'], input=text, capture_output=True, text=True,
                        check=True).stdout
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
    garray = on_build_exports((NVIM/'garray.c').read_text())
    memory = on_build_exports((NVIM/'memory.c').read_text())
    assert len(garray) == 11, garray
    assert len(memory) == 28, memory
    expected = garray + memory + DATA
    assert len(set(expected)) == len(expected), 'duplicate export'
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing
    extra = [s for s in EXITFREE_ONLY if s in defined]
    assert not extra, f'EXITFREE-only symbols defined without the exitfree feature: {extra}'

    # (b) host tables
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'driver.c').write_text(DRIVER)
    flags = ['cc', '-std=gnu11', '-O1', '-g', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src', 'tests/retired_headers']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    run = subprocess.run([str(binary)], check=True, stdout=subprocess.PIPE, text=True).stdout
    assert run.strip() == 'ok', run
    print(f'{len(objects(ROOT/"build/baseline"))} C objects retired; reovim_array_host and '
          f'reovim_allocation_host matched; {len(expected)} symbols defined by libreovim_core.a')


if __name__ == '__main__':
    main()

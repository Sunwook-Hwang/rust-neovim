"""Verify retirement of sign.c under REOVIM_RUST_CORE.

(a) The C object is absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_sign_host` against the retired C initializer (offsets against `offsetof`, enums
    against their C values, pointers against `&symbol`, the two text tables string by string
    against the original `N_()` literals and `e_*` globals) and the initial state of the
    file-scope statics the host points at.
(c) Every non-static function the ON build of the file defined, and the host table, are
    defined by libreovim_core.a.

nvim/reovim_sign_defs.h was deleted by the Wave 2 bridge-header removal (PR #392); the driver
carries its last content (the `ReovimSignHost` definition is still the layout of the Rust
host) without the includes of the also-deleted cursor/extmark headers, whose two host
pointers are spelled `const void *` (the remaining headers still declare both hosts).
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
RUST = ROOT/'crates/ui/src/signs/retired.rs'
OUT = ROOT/'build/misc-retired-sign'
FILES = ('sign.c',)
HOSTS = ['reovim_sign_host']

DRIVER = r'''
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <inttypes.h>
#include "nvim/buffer_defs.h"
#include "nvim/cmdexpand_defs.h"
#include "nvim/decoration.h"
#include "nvim/drawscreen.h"
#include "nvim/errors.h"
#include "nvim/fold.h"
#include "nvim/globals.h"
#include "nvim/highlight_defs.h"
#include "nvim/mbyte.h"
#include "nvim/vim_defs.h"
#include "nvim/api/extmark.h"
// Last content of the deleted nvim/reovim_sign_defs.h.
#include "nvim/reovim_expression_defs.h"
#include "nvim/reovim_buffer_builtin_defs.h"
#include "nvim/reovim_input_edit_defs.h"
#include "nvim/reovim_ex_service_defs.h"
#include "nvim/reovim_text_defs.h"
#include "nvim/sign_defs.h"
#include "nvim/reovim_garray_defs.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/reovim_highlight_core_defs.h"
#include "nvim/reovim_screen_defs.h"
#include "nvim/reovim_options_defs.h"
#include "nvim/reovim_regex_defs.h"
typedef struct ReovimSignHost {
 const ReovimAllocationHost *allocation;const ReovimArrayHost *arrays;
 void *names,*namespaces,*items;const ReovimHighlightGroupBoundaryHost *groups;
 const ReovimScreenHost *screen;const ReovimOptionHost *options;const ReovimRegexHost *regex;
 const ReovimValueHost *values;size_t buffer_tree;
 bool (*first_break)(int,int);
 const char *const *error_texts;char *number_scratch;int redraw_invalid;
 const void *extmarks;void *namespace_ids;
 int64_t (*create_namespace)(String);void *first_buffer;size_t buffer_next,buffer_lines,buffer_number;const char *(*describe_namespace)(int,const char *);
 const ReovimExpressionHost *expression;const ReovimBufferBuiltinHost *builtin_buffers;
 const ReovimWindowHost *windows;const void *cursor;const ReovimInsertMotionHost *motion;
 const ReovimExServiceHost *services;size_t buffer_name;void (*fold_open)(void);
 const ReovimTextHost *text;int *expand_state;size_t expand_offsets[2];int expand_contexts[5];
 const char *const *message_formats;int display_highlight;
} ReovimSignHost;
extern const ReovimSignHost reovim_sign_host;
#include "nvim/reovim_screen_defs.h"
#include "nvim/reovim_highlight_group_boundary_defs.h"
int64_t reovim_api_create_namespace_native(String);
const char *reovim_api_describe_ns_native(int, const char *);
static int failures;
#define EQ(field, expected) do { if ((uintmax_t)(field) != (uintmax_t)(expected)) { \
  fprintf(stderr, "%s: %ju != %ju\n", #field, (uintmax_t)(field), (uintmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
static void zero(const char *what, const void *p, size_t n)
{
  for (size_t i = 0; i < n; i++) {
    if (((const unsigned char *)p)[i]) { fprintf(stderr, "%s not zero-initialized\n", what); failures++; return; }
  }
}
// The original tables of sign.c, verbatim.
static const char *const error_texts[] = {
 N_("E239: Invalid sign text: %s"), N_("E155: Unknown sign: %s"), e_dictreq,
 N_("E885: Not possible to change sign %s"), e_invarg, e_listreq,
 N_("E934: Cannot jump to a buffer that does not have a name"),
 N_("E159: Missing sign number"), e_argreq, e_invarg2, e_trailing_arg,
 e_invalid_buffer_name_str, N_("E160: Unknown sign command: %s"), N_("E156: Missing sign name"),
};
static const char *const message_formats[] = {
 N_("\n--- Signs ---"), N_("Signs for %s:"), N_("  name=%s"), N_("  group=%s"),
 N_("    line=%" PRIdLINENR "  id=%u%s%s  priority=%d"), N_(" (not supported)"),
 N_("E157: Invalid sign ID: %d"),
};
static const char *const e_globals[] = {
 e_dictreq, e_invarg, e_listreq, e_argreq, e_invarg2, e_trailing_arg, e_invalid_buffer_name_str,
};
static void table(const char *what, const char *const *got, const char *const *want, size_t n)
{
  for (size_t i = 0; i < n; i++) {
    int global = 0;
    for (size_t j = 0; j < sizeof e_globals / sizeof *e_globals; j++) {
      global |= want[i] == e_globals[j];
    }
    // e_* entries must be the very same global; literals must match byte for byte.
    if (global ? got[i] != want[i] : strcmp(got[i], want[i]) != 0) {
      fprintf(stderr, "%s[%zu] differs\n", what, i); failures++;
    }
  }
}
int main(void)
{
  const ReovimSignHost *h = &reovim_sign_host;
  PTR(h->allocation, &reovim_allocation_host); PTR(h->arrays, &reovim_array_host);
  SET(h->names); zero("sign_map", h->names, sizeof(PMap(cstr_t)));
  PTR(h->namespaces, &namespace_ids); PTR(h->items, &decor_items);
  PTR(h->groups, &reovim_highlight_group_boundary_host); PTR(h->screen, &reovim_screen_host);
  PTR(h->options, &reovim_option_host); PTR(h->regex, &reovim_regex_host);
  PTR(h->values, &reovim_value_host);
  EQ(h->buffer_tree, offsetof(buf_T, b_marktree));
  PTR(h->first_break, utf8proc_grapheme_break);
  SET(h->error_texts); table("error_texts", h->error_texts, error_texts, sizeof error_texts / sizeof *error_texts);
  SET(h->number_scratch);
  EQ(h->redraw_invalid, UPD_NOT_VALID);
  PTR(h->extmarks, &reovim_extmark_host);
  SET(h->namespace_ids); zero("sign_ns", h->namespace_ids, sizeof(kvec_t(Integer)));
  PTR(h->create_namespace, reovim_api_create_namespace_native);
  PTR(h->first_buffer, &firstbuf);
  EQ(h->buffer_next, offsetof(buf_T, b_next));
  EQ(h->buffer_lines, offsetof(buf_T, b_ml.ml_line_count));
  EQ(h->buffer_number, offsetof(buf_T, b_fnum));
  PTR(h->describe_namespace, reovim_api_describe_ns_native);
  PTR(h->expression, &reovim_expression_host); PTR(h->builtin_buffers, &reovim_buffer_builtin_host);
  PTR(h->windows, &reovim_window_host); PTR(h->cursor, &reovim_cursor_host);
  PTR(h->motion, &reovim_insert_motion_host); PTR(h->services, &reovim_ex_service_host);
  EQ(h->buffer_name, offsetof(buf_T, b_fname));
  PTR(h->fold_open, foldOpenCursor);
  PTR(h->text, &reovim_text_host);
  SET(h->expand_state); EQ(*h->expand_state, 0);  // `expand_what` starts at EXP_SUBCMD
  EQ(h->expand_offsets[0], offsetof(expand_T, xp_context));
  EQ(h->expand_offsets[1], offsetof(expand_T, xp_pattern));
  EQ(h->expand_contexts[0], EXPAND_SIGN); EQ(h->expand_contexts[1], EXPAND_NOTHING);
  EQ(h->expand_contexts[2], EXPAND_HIGHLIGHT); EQ(h->expand_contexts[3], EXPAND_FILES);
  EQ(h->expand_contexts[4], EXPAND_BUFFERS);
  SET(h->message_formats);
  table("message_formats", h->message_formats, message_formats, sizeof message_formats / sizeof *message_formats);
  EQ(h->display_highlight, HLF_D);
  EQ(MSG_BUF_LEN, 480);  // `_Static_assert` of the retired file (Rust message scratch contract)
  if (failures) return 1;
  printf("NUMBUFLEN=%d\n", NUMBUFLEN);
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
    expected = on_build_exports((NVIM/'sign.c').read_text())
    assert len(expected) == 17, expected
    expected += HOSTS
    assert len(set(expected)) == len(expected), 'duplicate export'
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing

    # (b) host table
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'driver.c').write_text(DRIVER)
    flags = ['cc', '-std=gnu11', '-O1', '-g', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src',
                                             'tests/retired_headers']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    run = subprocess.run([str(binary)], check=True, stdout=subprocess.PIPE, text=True).stdout
    # `static char reovim_sign_number_scratch[NUMBUFLEN]` moved into Rust with the same size.
    numbuflen = int(re.search(r'NUMBUFLEN=(\d+)', run).group(1))
    rust = re.search(r'static mut NUMBER_SCRATCH: \[u8; (\d+)\]', RUST.read_text())
    assert rust and int(rust.group(1)) == numbuflen, (rust and rust.group(1), numbuflen)
    print(f'{len(objects(ROOT/"build/baseline"))} C object retired; reovim_sign_host matched; '
          f'{len(expected)} symbols defined by libreovim_core.a')


if __name__ == '__main__':
    main()

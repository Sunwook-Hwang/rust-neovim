"""Verify retirement of state.c, cmdhist.c and debugger.c under REOVIM_RUST_CORE.

(a) The C objects are absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the Rust-exported
    `reovim_state_host` and `reovim_input_host` against the retired C initializers (scalars
    against the C expressions, pointers against `&symbol`), the initial values of the
    file-scope data the tables point at, and runs the ported callbacks that only touch
    driver-owned objects (`IObuff`, `exestack`, `curbuf`, `curwin`) against the original C
    expressions. The debugger callbacks are run through their `reovim_debugger_native_*`
    exports.
(c) Every non-static function the ON build of the three files defined, the two host tables
    and the debugger native callbacks are defined by libreovim_core.a.
    `reovim_debugger_host` and `reovim_debugger_loop_host` were removed with
    `reovim_debugger_defs.h` (#402, Phase 2I Wave 3; the debugger kernels read the
    file-scope state directly), so they must be absent.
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
OUT = ROOT/'build/core-retired-state-cmdhist-debugger'
FILES = {'state.c': 9, 'cmdhist.c': 17, 'debugger.c': 11}
DATA = ['reovim_state_host', 'reovim_input_host', 'reovim_debugger_native_offsets',
        'reovim_debugger_native_source_line', 'reovim_debugger_native_file_name',
        'reovim_debugger_native_cursor_line']
# Removed by #402 (Phase 2I Wave 3) with reovim_debugger_defs.h.
REMOVED = ['reovim_debugger_host', 'reovim_debugger_loop_host']

DRIVER = r'''
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include "nvim/autocmd.h"
#include "nvim/buffer_defs.h"
#include "nvim/cmdexpand_defs.h"
#include "nvim/cmdhist.h"
#include "nvim/drawscreen.h"
#include "nvim/errors.h"
#include "nvim/eval.h"
#include "nvim/event/loop.h"
#include "nvim/event/multiqueue.h"
#include "nvim/ex_cmds_defs.h"
#include "nvim/ex_docmd.h"
#include "nvim/ex_getln.h"
#include "nvim/fileio.h"
#include "nvim/getchar.h"
#include "nvim/globals.h"
#include "nvim/keycodes.h"
#include "nvim/log.h"

#include "nvim/message.h"
#include "nvim/option_vars.h"
#include "nvim/os/os.h"
#include "nvim/os/time.h"
#include "nvim/path.h"
#include "nvim/regexp.h"
#include "nvim/runtime.h"
#include "nvim/state_defs.h"
#include "nvim/reovim_input_defs.h"
#include "nvim/reovim_input_state_defs.h"
extern const ReovimInputBufferHost reovim_input_buffer_host;
extern const ReovimValueHost reovim_value_host;
extern const ReovimEvaluatorHost reovim_evaluator_host;
extern const struct ReovimMessageCoreHost reovim_message_core_host;
extern const struct ReovimWriteHost reovim_write_host;
extern const size_t reovim_debugger_native_offsets[4];
extern int reovim_debugger_native_source_line(void);
extern char *reovim_debugger_native_file_name(void);
extern int reovim_debugger_native_cursor_line(void);
extern Loop main_loop;  // nvim/main.h (its main() prototype clashes with the driver)
// The globals the run callbacks read are owned here, not stubbed.
garray_T exestack;
buf_T *curbuf;
win_T *curwin;
char IObuff[IOSIZE];
static int failures;
#define EQ(field, expected) do { if ((uintmax_t)(field) != (uintmax_t)(expected)) { \
  fprintf(stderr, "%s: %ju != %ju\n", #field, (uintmax_t)(field), (uintmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
#define SEQ(field, expected) do { if (strcmp((field), (expected))) { \
  fprintf(stderr, "%s: \"%s\" != \"%s\"\n", #field, (field), (expected)); failures++; } } while (0)
int main(int argc, char **argv)
{
  (void)argc; (void)argv;
  // ---- state.c: reovim_state_host
  const ReovimStateHost *s = &reovim_state_host;
  PTR(s->buffers, &reovim_input_buffer_host); PTR(s->values, &reovim_value_host);
  PTR(s->evaluator, &reovim_evaluator_host); PTR(s->events, &main_loop.events);
  PTR(s->typeahead_length, &typebuf.tb_len); PTR(s->typeahead_change, &typebuf.tb_change_cnt);
  PTR(s->redraw, &must_redraw); PTR(s->wait_return, &need_wait_return); PTR(s->mode, &State);
  PTR(s->interrupted, &got_int); PTR(s->virtual_operation, &virtual_op);
  PTR(s->visual_active, &VIsual_active); PTR(s->visual_select, &VIsual_select);
  PTR(s->visual_mode, &VIsual_mode); PTR(s->finish_operation, &finish_op);
  PTR(s->restart_visual_select, &restart_VIsual_select); PTR(s->ex_mode, &exmode_active);
  PTR(s->motion_force, &motion_force); PTR(s->restart_edit, &restart_edit);
  PTR(s->buffer, &curbuf); EQ(s->terminal_offset, offsetof(buf_T, terminal));
  PTR(s->previous_mode, last_mode); PTR(s->global_busy, &global_busy);
  PTR(s->debug_mode, &debug_mode);
  SET(s->was_safe); EQ(*s->was_safe, false);  // static bool was_safe = false;
  EQ(s->event_key, K_EVENT); EQ(s->mode_changed_event, EVENT_MODECHANGED);
  EQ(s->safe_state_event, EVENT_SAFESTATE); EQ(s->virtual_all, kOptVeFlagAll);
  EQ(s->virtual_block, kOptVeFlagBlock); EQ(s->virtual_insert, kOptVeFlagInsert);
  // reovim_state_log_safe_transition / _reset were DLOG-only: ported (no NVIM_LOG_DEBUG).
  SET(s->log_safe_transition); SET(s->log_safe_reset);
#ifdef NVIM_LOG_DEBUG
  SET(s->log_key_name);
#else
  PTR(s->log_key_name, NULL);
#endif
  s->log_safe_transition(true); s->log_safe_reset("driver");

  // ---- cmdhist.c: reovim_input_host and the file-scope history tables
  const ReovimInputHost *i = &reovim_input_host;
  SET(i->history); SET(i->indices); SET(i->numbers); SET(i->length);
  for (int k = 0; k < HIST_COUNT; k++) {
    PTR(i->history[k], NULL); EQ(i->indices[k], -1); EQ(i->numbers[k], 0);
  }
  EQ(*i->length, 0); PTR(i->option_length, &p_hi);
  SET(i->last_mapping_tick); EQ(*i->last_mapping_tick, -1);
  PTR(i->mapping_tick, &maptick); PTR(i->command_flags, &cmdmod.cmod_flags);
  static const char *const names[] = { "cmd", "search", "expr", "input", "debug" };
  for (int k = 0; k < 5; k++) {
    SEQ(i->history_names[k], names[k]);
  }
  PTR(i->history_names[5], NULL);
  EQ(i->expansion_buffer, offsetof(expand_T, xp_buf)); PTR(i->time, os_time);
  // reovim_input_compare_folded was STRNICMP, i.e. strncasecmp on this platform.
  PTR(i->compare_folded, strncasecmp);
  PTR(i->free_regex, vim_regfree); EQ(i->ex_argument, offsetof(exarg_T, arg));
  PTR(i->interrupted, &got_int); PTR(i->columns, &Columns); PTR(i->io_buffer, IObuff);
  EQ(i->io_capacity, IOSIZE); SEQ(i->zero_history_message, N_("'history' option is zero"));
  PTR(i->trailing_error, e_trailing_arg); PTR(i->large_value_error, e_val_too_large);
  PTR(i->messages, &reovim_message_core_host); PTR(i->security, &reovim_write_host);
  // reovim_input_history_row: snprintf(IObuff, IOSIZE, "%c%6d  ", marker, number)
  char want[IOSIZE];
  int got = i->history_row('>', 42), expect = snprintf(want, IOSIZE, "%c%6d  ", '>', 42);
  EQ(got, expect); SEQ(IObuff, want);

  // ---- debugger.c: reovim_debugger_host / reovim_debugger_loop_host were removed (#402,
  // Wave 3); their file-scope state is Rust-private now. The native callbacks remain.
  // Offsets the ported callbacks use.
  EQ(reovim_debugger_native_offsets[0], offsetof(buf_T, b_ffname));
  EQ(reovim_debugger_native_offsets[1], offsetof(win_T, w_cursor.lnum));
  EQ(reovim_debugger_native_offsets[2], sizeof(estack_T));
  EQ(reovim_debugger_native_offsets[3], offsetof(estack_T, es_lnum));
  // reovim_debug_source_line: SOURCING_LNUM
  estack_T frames[3];
  memset(frames, 0, sizeof frames);
  frames[0].es_lnum = 7; frames[1].es_lnum = 11; frames[2].es_lnum = 13;
  exestack = (garray_T){ .ga_len = 2, .ga_maxlen = 3, .ga_itemsize = sizeof(estack_T),
                         .ga_growsize = 4, .ga_data = frames };
  EQ(reovim_debugger_native_source_line(), SOURCING_LNUM);
  EQ(reovim_debugger_native_source_line(), 11);
  // reovim_debug_file_name / reovim_debug_cursor_line: curbuf->b_ffname, curwin->w_cursor.lnum
  curbuf = calloc(1, sizeof(buf_T)); curwin = calloc(1, sizeof(win_T));
  curbuf->b_ffname = "/tmp/debugger-driver"; curwin->w_cursor.lnum = 4242;
  PTR(reovim_debugger_native_file_name(), curbuf->b_ffname);
  EQ(reovim_debugger_native_cursor_line(), curwin->w_cursor.lnum);

  // _Static_asserts of the retired debugger.c.
  EQ(EXPR_IS, 9);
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
    present = [s for s in REMOVED if s in defined]
    assert not present, present

    # (b) host tables, file-scope data and callbacks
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
    subprocess.run([str(binary)], check=True, stdout=subprocess.PIPE, text=True)
    print(f'{len(objects(ROOT/"build/baseline"))} C objects retired; '
          f'{", ".join(DATA[:2])} matched; {len(expected)} symbols defined by libreovim_core.a; '
          f'{", ".join(REMOVED)} absent')


if __name__ == '__main__':
    main()

"""Verify retirement of autocmd.c under REOVIM_RUST_CORE.

(a) The C object is absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the ten Rust-exported
    `reovim_autocmd_*_host` tables against the retired C initializers (offsets against
    `offsetof`, enums against their C values, pointers against `&symbol`); the Rust copies of
    the generated `event_names` / `event_hash` tables and of `reovim_autocmd_engine_flags`
    entry by entry against the C tables; and the initial values of the file-scope statics the
    hosts point at. Constants the Rust callbacks use internally (`offsetof(win_T, w_config)`
    and the `set_option_direct` arguments of `set_ignore`) are compared with C. Batch 16
    removed the `reovim_autocmd_*_defs.h` bridge headers and the host function-pointer fields
    that only the Rust kernels called (they now call their targets directly), so the driver
    declares the remaining host layouts itself (`HOST_TYPES`) and compares them with the
    Rust layout exports. The ported `static` callbacks are no
    longer reachable through a host field; the functional autocmd specs cover them.
    Batch 21 h2 turned every host field that held an offset, a scalar or the address of a
    global into a compile-time const (checked against its C initializer expression by
    `tests/core_host_struct_removal_verify.py`) and deleted the seven hosts that became empty
    (`DELETED`) with their statics and layout probes. The driver checks the fields the three
    remaining hosts still have, and compares the Rust event tables (now read by the kernels
    directly, parsed from autocmd/retired.rs) with the generated C tables entry by entry.
(c) Every non-static function the ON build of autocmd.c defined, and the remaining host tables,
    are defined by libreovim_core.a; the deleted host tables are not.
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
RUST = ROOT/'crates/events/src/autocmd/retired.rs'
OUT = ROOT/'build/autocmd-retired-autocmd'
FILE = 'autocmd.c'
EXPORTS = [
    'apply_autocmds', 'apply_autocmds_exarg', 'apply_autocmds_group', 'apply_autocmds_retval',
    'au_event_disable', 'au_event_restore', 'au_exists', 'au_get_autocmds_for_event',
    'aubuflocal_remove', 'aucmd_defer', 'aucmd_del_for_event_and_group',
    'aucmd_handler_to_string', 'aucmd_prepbuf', 'aucmd_restbuf', 'aucmd_span_pattern',
    'augroup_add', 'augroup_del', 'augroup_exists', 'augroup_find', 'augroup_name',
    'aupat_get_buflocal_nr', 'aupat_is_buflocal', 'aupat_normalize_buflocal_pat',
    'autocmd_delete_event', 'autocmd_delete_id', 'autocmd_free_all_mem', 'autocmd_init',
    'autocmd_register', 'autocmd_supported', 'block_autocmds', 'check_ei', 'check_nomodeline',
    'do_all_autocmd_events', 'do_augroup', 'do_autocmd', 'do_autocmd_event',
    'do_autocmd_focusgained', 'do_autocmd_uienter', 'do_doautocmd', 'do_filetype_autocmd',
    'do_termresponse_autocmd', 'event_ignored', 'event_name2nr', 'event_name2nr_str',
    'event_nr2name', 'ex_doautoall', 'expand_get_augroup_name', 'expand_get_event_name',
    'free_all_autocmds', 'get_event_name_no_group', 'getnextac', 'has_autocmd', 'has_event',
    'is_aucmd_win', 'is_autocmd_blocked', 'may_trigger_vim_suspend_resume',
    'set_context_in_autocmd', 'trigger_cursorhold', 'unblock_autocmds']
HOSTS = ['reovim_autocmd_context_host', 'reovim_autocmd_engine_host',
         'reovim_autocmd_dispatch_host']
# Hosts batch 21 h2 emptied and deleted (struct, static and layout probe).
DELETED = {'MetadataHost': 'reovim_autocmd_metadata_host',
           'RegistryHost': 'reovim_autocmd_registry_host',
           'GroupHost': 'reovim_autocmd_group_host',
           'RegistrationHost': 'reovim_autocmd_registration_host',
           'ExecutionHost': 'reovim_autocmd_execution_host',
           'CommandHost': 'reovim_autocmd_command_host',
           'TriggerHost': 'reovim_autocmd_trigger_host'}
# The host tables' remaining C layout (the `reovim_autocmd_*_defs.h` headers are gone). Must
# match the Rust structs; `check_layout` compares it with the Rust layout exports.
HOST_TYPES = r"""
typedef struct ReovimAutocmdEngineHost ReovimAutocmdEngineHost;
typedef struct {
 bool (*aborting)(void);const ReovimAutocmdEngineHost *engine;
} ReovimAutocmdDispatchHost;
struct ReovimAutocmdEngineHost {
 size_t buffer[10];
};
typedef struct {
 void (*set_reference)(bufref_T *,buf_T *);
} ReovimAutocmdContextHost;
extern const ReovimAutocmdDispatchHost reovim_autocmd_dispatch_host;
extern const ReovimAutocmdEngineHost reovim_autocmd_engine_host;
extern const ReovimAutocmdContextHost reovim_autocmd_context_host;
size_t reovim_autocmd_context_layout(size_t *, size_t);
size_t reovim_autocmd_dispatch_layout(size_t *, size_t);
size_t reovim_autocmd_engine_layout(size_t *, size_t);
"""
# Fields the batch 16 change removed; none may come back in the Rust structs.
REMOVED = {
    'MetadataHost': ['compare_case', 'duplicate_error'],
    'RegistryHost': ['free_regex'],
    'GroupHost': ['compare', 'path_compare', 'message', 'deleted_text'],
    'RegistrationHost': ['find_buffer', 'invalid_buffer', 'pattern_regex', 'compile', 'get_mode',
                         'unuse_tab', 'use_tab', 'snapshot', 'lua_context', 'verbose_enter',
                         'verbose_message', 'verbose_leave'],
    'ExecutionHost': ['match_file', 'full_name', 'tail', 'forward', 'translate', 'verbose',
                      'breakcheck', 'lua', 'apply'],
    'DispatchHost': ['apply', 'should_abort', 'state', 'completing', 'response', 'termresponse',
                     'set_ignore', 'message'],
    'EngineHost': ['stack_push', 'stack_pop', 'stack_check', 'profile_enter', 'profile_exit',
                   'save_call', 'restore_call', 'save_search', 'restore_search', 'save_redo',
                   'restore_redo', 'cmdarg', 'get_bang', 'set_bang', 'check_lines',
                   'check_nested_lines', 'reset_lines', 'get_return', 'set_return', 'command',
                   'deep_error'],
    'CommandHost': ['message', 'last_set', 'expand_env', 'expand_script'],
    'ContextHost': ['prompt', 'allocate_window', 'init_window', 'append', 'configure', 'enter',
                    'goto_tab', 'goto_window', 'remove', 'comp_remove', 'hide', 'grid_free',
                    'valid_tab', 'close_tab', 'find_window', 'entering', 'clear_vars',
                    'fix_directory', 'cursor', 'position', 'valid_reference', 'modelines',
                    'find_buffer', 'copy_object', 'free_object', 'object_to_value',
                    'clear_error', 'get_event', 'restore_event', 'clear_value', 'handler'],
    'TriggerHost': ['now', 'check_timestamps', 'resume_handler'],
}

DRIVER = r'''
#include <inttypes.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int failures;
#define EQ(field, expected) do { if ((intmax_t)(field) != (intmax_t)(expected)) { \
  fprintf(stderr, "%s: %jd != %jd\n", #field, (intmax_t)(field), (intmax_t)(expected)); failures++; } } while (0)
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

// The Rust layout export starts with the host's size, alignment and field offsets; `exact`
// says nothing follows them (the registry export continues with its element types).
#define LAYOUT(exact, fn, type, ...) do { const size_t want[] = {sizeof(type), _Alignof(type), __VA_ARGS__}; \
  size_t got[64]; size_t n = fn(got, 64); \
  if (exact) { EQ(n, sizeof want / sizeof want[0]); } else { EQ(n >= sizeof want / sizeof want[0], 1); } \
  for (size_t i = 0; i < n && i < sizeof want / sizeof want[0]; i++) { \
    if (got[i] != want[i]) { fprintf(stderr, "%s[%zu]: %zu != %zu\n", #fn, i, got[i], want[i]); failures++; } } } while (0)
#define O(type, f) offsetof(type, f)
static void check_layout(void)
{
  typedef ReovimAutocmdDispatchHost D; typedef ReovimAutocmdContextHost C;
  LAYOUT(1, reovim_autocmd_dispatch_layout, D, O(D, aborting), O(D, engine));
  LAYOUT(1, reovim_autocmd_context_layout, C, O(C, set_reference));
}

static void check_data(void)
{
  for (int i = 0; i < NUM_EVENTS; i++) {
    EQ(strcmp(rust_event_names[i], event_names[i].name), 0);
    EQ(rust_event_numbers[i], event_names[i].event);
    EQ(rust_event_hash[i], event_hash[i]);
    EQ(rust_engine_flags[i], reovim_autocmd_engine_flags[i]);
  }
  EQ(sizeof(event_hash) / sizeof(event_hash[0]), NUM_EVENTS);
}

static void check_context(void)
{
  const ReovimAutocmdContextHost *h = &reovim_autocmd_context_host;
  PTR(h->set_reference, set_bufref);
}

static void check_engine(void)
{
  const ReovimAutocmdEngineHost *h = &reovim_autocmd_engine_host;
  const size_t buffer[] = {offsetof(buf_T, b_changed), offsetof(buf_T, b_did_filetype),
                           offsetof(buf_T, b_keep_filetype), offsetof(buf_T, b_au_did_filetype),
                           offsetof(buf_T, b_nwindows), offsetof(buf_T, b_ffname),
                           offsetof(buf_T, b_sfname), offsetof(buf_T, b_p_syn),
                           offsetof(buf_T, b_p_ft), offsetof(buf_T, b_next)};
  for (size_t i = 0; i < 10; i++) { EQ(h->buffer[i], buffer[i]); }
}

static void check_dispatch(void)
{
  const ReovimAutocmdDispatchHost *h = &reovim_autocmd_dispatch_host;
  PTR(h->aborting, aborting);
  PTR(h->engine, &reovim_autocmd_engine_host);
}

int main(int argc, char **argv)
{
  (void)argc; (void)argv;
  check_layout();
  check_data();
  check_context();
  check_engine();
  check_dispatch();
  if (failures) { fprintf(stderr, "%d failures\n", failures); return 1; }
  printf("w_config=%zu events=%d eventignore=%d string=%d sid_none=%d\n",
         offsetof(win_T, w_config), NUM_EVENTS, (int)kOptEventignore, (int)kOptValTypeString,
         (int)SID_NONE);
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


def rust_tables():
    """The Rust event tables of autocmd/retired.rs as C arrays for `check_data`."""
    rust = RUST.read_text()
    names = re.findall(r'name\(c"([^"]*)", (-?\d+)\)', rust.split('static EVENT_NAMES', 1)[1].split('];', 1)[0])
    table = lambda n: re.findall(r'-?\d+', rust.split('static ' + n, 1)[1].split('= [', 1)[1].split('];', 1)[0])
    hashes, flags = table('EVENT_HASH'), table('ENGINE_FLAGS')
    assert len(names) == len(hashes) == len(flags) == 145, (len(names), len(hashes), len(flags))
    return (f'static const char *const rust_event_names[] = {{{", ".join(chr(34) + n + chr(34) for n, _ in names)}}};\n'
            f'static const int rust_event_numbers[] = {{{", ".join(e for _, e in names)}}};\n'
            f'static const int rust_event_hash[] = {{{", ".join(hashes)}}};\n'
            f'static const int rust_engine_flags[] = {{{", ".join(flags)}}};\n')


def check_removed():
    """No removed field is back in its Rust struct, its initializer or a C header."""
    src = ROOT/'crates/events/src'
    files = {p: p.read_text() for p in [src/'autocmd.rs', *sorted((src/'autocmd').glob('*.rs'))]}
    for struct, fields in REMOVED.items():
        body = None
        for text in files.values():
            m = re.search(r'pub struct ' + struct + r' \{(.*?)\n\}', text, re.S)
            if m:
                body = m.group(1)
        if struct in DELETED:
            assert body is None, struct
            continue
        assert body is not None, struct
        for field in fields:
            assert not re.search(r'\bpub ' + field + r':', body), (struct, field)
    assert not list(NVIM.glob('reovim_autocmd_*_defs.h')), 'autocmd bridge headers are back'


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
    back = [s for s in DELETED.values() if s in defined]
    assert not back, back

    # (b) driver: the ON-build prologue of autocmd.c (its includes, minus the removed
    # `reovim_autocmd_*_defs.h` bridge headers), the generated event tables, the upstream
    # headers those bridge headers used to include, the remaining host layouts and the engine
    # flag table.
    marker = '#include "auevents_name_map.generated.h"\n'
    prologue = source[:source.index(marker)]
    prologue = ''.join(line for line in prologue.splitlines(keepends=True)
                       if 'generated.h' not in line and 'nvim/reovim_autocmd_' not in line)
    prologue += marker + ''.join(f'#include "nvim/{h}"\n' for h in [
        'autocmd.h', 'map_defs.h', 'runtime_defs.h', 'cmdexpand_defs.h', 'event/loop.h',
        'grid_defs.h', 'eval/vars.h', 'eval.h', 'getchar_defs.h', 'eval/userfunc.h', 'ex_docmd.h',
        'api/private/defs.h', 'lua/executor.h', 'os/time_defs.h'])
    prologue += HOST_TYPES
    prologue += rust_tables()
    prologue += re.search(r'static const uint16_t reovim_autocmd_engine_flags\[NUM_EVENTS\]=\{'
                          r'[^;]*\};', source).group(0) + '\n'
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'driver.c').write_text(prologue + DRIVER)
    flags = ['cc', '-std=gnu11', '-O0', '-g', '-Wno-unused-function', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    run = subprocess.run([str(binary)], check=True, stdout=subprocess.PIPE, text=True).stdout
    values = dict(re.findall(r'(\w+)=(-?\d+)', run))
    rust = RUST.read_text()
    for const, key in [('WINDOW_CONFIG', 'w_config'), ('NUM_EVENTS', 'events'),
                       ('OPT_EVENTIGNORE', 'eventignore'), ('OPT_VAL_STRING', 'string'),
                       ('SID_NONE', 'sid_none')]:
        value = re.search(r'const ' + const + r': (?:usize|i32) = (-?\d+);', rust)
        assert value and value.group(1) == values[key], (const, value and value.group(1), values)
    check_removed()
    print(f'{FILE} retired; {len(HOSTS)} hosts and the event tables matched; '
          f'{sum(map(len, REMOVED.values()))} removed host fields absent, '
          f'{len(DELETED)} deleted hosts absent; '
          f'{len(expected)} symbols defined by libreovim_core.a')


if __name__ == '__main__':
    main()

"""Verify retirement of api/vim.c, api/vimscript.c and api/events.c under REOVIM_RUST_CORE.

(a) the three objects are absent from build/reovim and present in build/baseline;
(b) a C driver compares every field of the Rust-exported reovim_api_vim_host against the
    original C initializer (compiled verbatim from the retained source), compares the
    nvim_error_event log line with the retired events.c ELOG helper, and self-checks that a
    perturbed expectation is detected;
(c) every public function of the retired files is defined by libreovim_core.a.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_api_{vim,vimscript,events}_defs.h,
dropped `reovim_api_vimscript_host` / `reovim_api_events_host` from the Rust core (checked
absent in (c); their fields have no Rust counterpart left to compare), and dropped the
`context` field of `reovim_api_vim_host`. `VIM_HOST_TYPE` is the last ReovimApiVimHost
definition of the deleted header without `context` (the layout Rust still exports), with
pointers to retired host types spelled `void const *`; the `.context=` designator is removed
from the compiled C initializer accordingly.
"""
from pathlib import Path
import re
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NVIM = ROOT / 'upstream/neovim/src/nvim'
LIB = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT / 'build/api-retired-vim'
RETIRED = ('api/vim.c', 'api/vimscript.c', 'api/events.c')

# (source, first line of the REOVIM_RUST_CORE host tail, host symbol, host type,
#  fields that point at file-static C objects and get dedicated checks)
HOSTS = (
    ('api/vim.c', 'static bool reovim_api_vim_paste_cancelled;', 'reovim_api_vim_host',
     'ReovimApiVimHost',
     {'process_info', 'process_fallback_log', 'paste_cancelled', 'terminal_callbacks'}),
)
EXPECTED_FIELD_COUNTS = {'ReovimApiVimHost': 89}
RETIRED_HOSTS = ('reovim_api_vimscript_host', 'reovim_api_events_host')
VIM_HOST_TYPE = '''typedef Dict ReovimApiVimDictionary;
typedef struct {
 void const * helpers;
 void const * windows;
 void const * channels;
 void const * input;
 void const * state;
 void const * lua;
 size_t buffer_handle;
 bool (*autoload)(char const *,size_t,bool);
 uint64_t context_types_bit;
 int const * context_all;
 size_t mode_capacity;
 struct nvim_stats_s const * stats;
 size_t const * arena_alloc_count;
 uint64_t const * query_parse_count;
 void const * highlights;
 uint64_t internal_call_mask;
 char const * invalid_channel;
 int (*process_children)(int,int * *,size_t *);
 ReovimApiVimDictionary (*process_info)(int,Arena *);
 bool windows_platform;
 void (*process_fallback_log)(void);
 void const * keys;
 void const * mapping;
 void const * buffers;
 void const * highlight_core;
 void const * screen;
 uint64_t ns_win_bit;
 uint64_t hl_update_bit;
 uint64_t hl_url_bit;
 int not_valid;
 int mouse_codes[12];
 int term_flags[3];
 int remap[2];
 char * const * compatibility;
 int const * input_busy;
 int * normal_busy;
 void (*suspend_resume)(bool);
 void const * normal;
 int key_special[3];
 char *(*key_allocate)(size_t);
 void const * grids;
 int buffer_action;
 int buffer_first;
 int runtime_flags[2];
 int (*source)(char *,bool,int,int *);
 int source_none;
 size_t max_path;
 int cd_global;
 void const * directory;
 void const * ui;
 void const * popup;
 size_t allocated_grid;
 size_t max_schar;
 void (*screenshot)(String);
 int clear_redraw;
 void const * marks;
 bool * paste_cancelled;
 size_t buffer_terminal;
 void (*streamed_paste)(void *,bool);
 void const * registers;
 int put_end;
 void const * messages;
 int * no_wait_return;
 int * textlock;
 uint64_t redraw_bits[5];
 int valid_redraw;
 bool const * command_preview;
 uint64_t complete_info_bit;
 uint32_t complete_popup_flag;
 void const * storage;
 int new_buffer_flags[3];
 int copy_buffer_flags;
 size_t changedticks[3];
 size_t swap_file;
 size_t modeline;
 size_t memfile_fd;
 int scratch_option_ids[2];
 int local_option;
 int buffer_option_scope;
 int new_buffer_events[2];
 void * const * command_buffer;
 char const * command_window_error;
 uint64_t terminal_bits[2];
 int internal_stream_kind;
 TerminalOptions const * terminal_callbacks;
 void (*terminal_open)(void * *,void *);
 uint64_t statusline_bits[3];
 int statusline_groups[6];
 foldinfo_T (*fold_info)(void *,int);
} ReovimApiVimHost;
'''


def check_objects() -> list[str]:
    errors = []
    for build, want in (('reovim', False), ('baseline', True)):
        objdir = ROOT / f'build/{build}/src/nvim/CMakeFiles/nvim_bin.dir'
        if not objdir.is_dir():
            errors.append(f'missing object directory {objdir}')
            continue
        for src in RETIRED:
            if (objdir / f'{src}.o').exists() != want:
                errors.append(f'{src}.o {"missing from" if want else "still built in"} build/{build}')
    return errors


def struct_fields(text: str, name: str) -> list[str]:
    body = re.search(r'typedef struct\s*\{(.*?)\}\s*' + name + r'\s*;', text, re.S).group(1)
    fields = []
    for decl in body.split(';'):
        decl = ' '.join(decl.split())
        if not decl:
            continue
        fp = re.search(r'\(\s*\*\s*(\w+)\s*\)', decl)
        if fp:
            fields.append(fp.group(1))
            continue
        for part in decl.split(','):
            fields.append(re.search(r'(\w+)\s*(\[[^\]]*\])*\s*$', part).group(1))
    return fields


def tail(source: str, marker: str, host: str, expected: str) -> str:
    text = (NVIM / source).read_text()
    start = text.index(marker)
    line = text.count('\n', 0, start) + 1
    # #line keeps __LINE__/__func__-based logging identical to the retired file.
    body = f'#line {line} "{source}"\n' + text[start:text.rindex('#endif')]
    # The Rust host no longer has the `context` field (PR #392).
    assert body.count('\n .context=&reovim_context_host,\n') == 1, source
    body = body.replace('\n .context=&reovim_context_host,\n', '\n')
    decl = re.compile(r'^const (\w+) ' + host + r'\s*=', re.M)
    assert decl.search(body), (source, host)
    return decl.sub(lambda m: f'static const {m.group(1)} {expected}=', body)


def event_log() -> str:
    """The retired events.c ELOG helper, without the deleted host table that held it."""
    text = (NVIM / 'api/events.c').read_text()
    start = text.index('static void reovim_api_event_log')
    end = text.index('const ReovimApiEventsHost reovim_api_events_host=')
    line = text.count('\n', 0, start) + 1
    return f'#line {line} "api/events.c"\n' + text[start:end]


def includes() -> list[str]:
    seen = []
    for source in RETIRED:
        for line in (NVIM / source).read_text().splitlines():
            if line.startswith('#include') and '.c.generated.h' not in line and line not in seen:
                # Skip the bridge headers deleted by PR #392.
                if '"nvim/reovim_api_' in line and not (NVIM.parent / line.split('"')[1]).exists():
                    continue
                seen.append(line)
    return seen


def driver(undeclared: set[str]) -> str:
    code = includes() + ['#include <stdio.h>', '#include <string.h>', '#include <stdarg.h>',
                         '#include <unistd.h>']
    # logmsg is defined here so both ELOG helpers can be compared behaviourally.
    code.append(r'''
static char g1_log[8][512];
static int g1_log_n;
bool logmsg(int level, const char *context, const char *func, int line, bool eol,
            const char *fmt, ...)
{
  char msg[256];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(msg, sizeof msg, fmt, ap);
  va_end(ap);
  snprintf(g1_log[g1_log_n++ & 7], sizeof g1_log[0], "%d|%s|%s|%d|%d|%s", level,
           context ? context : "(null)", func, line, eol, msg);
  return true;
}
static int g1_failures;
#define G1_FAIL(...) do { fprintf(stderr, __VA_ARGS__); fputc('\n', stderr); g1_failures++; } while (0)
''')
    code.append(VIM_HOST_TYPE + 'extern const ReovimApiVimHost reovim_api_vim_host;\n'
                'void reovim_api_vim_term_pause_native(bool,void *);\n'
                'void reovim_api_vim_term_write_native(const char *,size_t,void *);\n'
                'void reovim_api_vim_term_resize_native(uint16_t,uint16_t,void *);\n'
                'void reovim_api_vim_term_resume_native(void *);\n'
                'void reovim_api_vim_term_close_native(void *);\n'
                # Hosts the initializer points at whose declarations went with their headers
                # (filled in by build_driver from the compiler's diagnostics).
                + ''.join(f'extern const char {h};\n' for h in sorted(undeclared)))
    code.append(event_log())
    checks = []
    for source, marker, host, ctype, special in HOSTS:
        expected = f'g1_expected_{host}'
        code.append(tail(source, marker, host, expected))
        fields = struct_fields(VIM_HOST_TYPE, ctype)
        assert len(fields) == EXPECTED_FIELD_COUNTS[ctype], (ctype, len(fields))
        assert special <= set(fields), (ctype, special - set(fields))
        fn = [f'static void g1_check_{host}(const {ctype} *a, const {ctype} *e)', '{']
        for field in fields:
            if field in special:
                continue
            fn.append(f'  if (memcmp(&a->{field}, &e->{field}, sizeof e->{field}) != 0) '
                      f'G1_FAIL("{host}.{field} differs from the C initializer");')
        fn.append('}')
        code.append('\n'.join(fn))
        checks.append((host, ctype, expected))
    main = ['int main(int argc, char **argv)', '{',
            '  if (argc > 1 && strcmp(argv[1], "perturb") == 0) {']
    # Perturb one integer of each table (offsetof, MAX_FUNC_ARGS, VV_ index): all must fail.
    for host, ctype, expected in checks:
        field = {'ReovimApiVimHost': 'buffer_terminal += 8'}[ctype]
        main += [f'    {ctype} p_{host} = {expected};', f'    p_{host}.{field};',
                 f'    g1_check_{host}(&{host}, &p_{host});']
    main += ['    printf("perturbed failures: %d\\n", g1_failures);',
             f'    return g1_failures == {len(checks)} ? 0 : 1;', '  }']
    main += [f'  g1_check_{host}(&{host}, &{expected});' for host, _, expected in checks]
    main += [r'''
  /* api/vim.c file-static helpers */
  const ReovimApiVimHost *a = &reovim_api_vim_host, *e = &g1_expected_reovim_api_vim_host;
  Dict da = a->process_info((int)getpid(), NULL), de = e->process_info((int)getpid(), NULL);
  if (da.size != de.size || da.capacity != de.capacity || da.items != de.items)
    G1_FAIL("process_info result differs");
  if (!a->process_fallback_log) G1_FAIL("process_fallback_log is null");
  a->process_fallback_log();
  if (!a->paste_cancelled || a->paste_cancelled == e->paste_cancelled || *a->paste_cancelled)
    G1_FAIL("paste_cancelled must be a distinct Rust-owned false flag");
  const TerminalOptions *ta = a->terminal_callbacks, *te = e->terminal_callbacks;
  if (ta->data != te->data || ta->width != te->width || ta->height != te->height
      || ta->read_pause_cb != te->read_pause_cb || ta->write_cb != te->write_cb
      || ta->resize_cb != te->resize_cb || ta->resume_cb != te->resume_cb
      || ta->close_cb != te->close_cb || ta->force_crlf != te->force_crlf)
    G1_FAIL("terminal_callbacks differ");
  _Static_assert(MAXPATHL <= 4096, "nvim_set_current_dir Rust scratch is 4096 bytes");
  _Static_assert(sizeof(WinConfig) <= 128 * sizeof(size_t), "nvim__complete_set scratch size");
  _Static_assert(_Alignof(WinConfig) <= _Alignof(size_t), "nvim__complete_set scratch align");
  /* api/vimscript.c compile-time contract */
  _Static_assert(MAX_FUNC_ARGS==20,"Rust Native argument scratch");
  /* api/events.c ELOG helper */
  String msg = { .data = "boom", .size = 4 };
  reovim_api_event_log(42, 7, msg);
  nvim_error_event(42, 7, msg);
  String empty = { .data = NULL, .size = 0 };
  reovim_api_event_log(43, 0, empty);
  nvim_error_event(43, 0, empty);
  if (g1_log_n != 4 || strcmp(g1_log[0], g1_log[1]) || strcmp(g1_log[2], g1_log[3]))
    G1_FAIL("nvim_error_event output differs:\n%s\n%s\n%s\n%s", g1_log[0], g1_log[1], g1_log[2], g1_log[3]);
  if (g1_failures) return 1;
  puts("retired api/vim.c host table and api/events.c log helper match");
  return 0;
}''']
    code.append('\n'.join(main))
    return '\n'.join(code) + '\n'


def undefined(stderr: str) -> set[str]:
    names = set(re.findall(r'"_(\w+)", referenced from', stderr))  # ld64
    names |= set(re.findall(r"undefined reference to [`'](\w+)'", stderr))  # GNU ld / lld
    names |= set(re.findall(r'undefined symbol: (\w+)', stderr))
    return names


def build_driver() -> Path:
    OUT.mkdir(parents=True, exist_ok=True)
    src, obj, dummies, binary = (OUT / 'driver.c', OUT / 'driver.o', OUT / 'dummies.c',
                                 OUT / 'driver')
    undeclared: set[str] = set()
    cflags = ['cc', '-std=gnu11', '-O0', '-g', '-DREOVIM_RUST_CORE', '-DUNIT_TESTING',
              '-D_GNU_SOURCE', '-DHAVE_UNIBILIUM', '-DUTF8PROC_STATIC',
              '-Wno-unused-function', '-Wno-unused-variable',
              '-I/opt/homebrew/include', '-I/opt/homebrew/include/luajit-2.1',
              '-I/usr/include/luajit-2.1']
    cflags += ['-I' + str(ROOT / p) for p in ('build/reovim/src/nvim/auto', 'build/reovim/include',
                                               'build/reovim/cmake.config', 'upstream/neovim/src')]
    for _ in range(4):
        src.write_text(driver(undeclared))
        res = subprocess.run(cflags + ['-ferror-limit=0', '-c', str(src), '-o', str(obj)],
                             capture_output=True, text=True)
        if res.returncode == 0:
            break
        missing = set(re.findall(r"undeclared identifier '(reovim_\w+_host)'", res.stderr))
        if not missing - undeclared:
            raise RuntimeError(res.stderr)
        undeclared |= missing
    else:
        raise RuntimeError('driver compile did not converge')
    link = ['cc', str(obj), str(dummies), str(LIB), '-lm', '-lpthread', '-o', str(binary)]
    link += ['-Wl,-dead_strip'] if sys.platform == 'darwin' else ['-Wl,--gc-sections', '-ldl']
    # Remaining Neovim C objects are not linked: give every symbol the host tables
    # reach a distinct dummy definition so pointer fields compare by address.
    names: set[str] = set()
    for _ in range(6):
        dummies.write_text(''.join(f'char {n}[4096] __attribute__((aligned(64)));\n'
                                   for n in sorted(names)))
        res = subprocess.run(link, capture_output=True, text=True)
        if res.returncode == 0:
            return binary
        missing = undefined(res.stderr) - names
        if not missing:
            raise RuntimeError(res.stderr)
        names |= missing
    raise RuntimeError('driver link did not converge')


def exported_entry_points() -> list[str]:
    names = []
    for source in RETIRED:
        text = (NVIM / source).read_text()
        names += re.findall(r'^[A-Za-z_][\w(), *]*?\b(nvim_\w+|exec_impl)\(', text, re.M)
    return sorted(set(names))


def check_symbols() -> list[str]:
    out = subprocess.run([nm_tool(), '-g', str(LIB)], capture_output=True, text=True).stdout
    strip = 1 if sys.platform == 'darwin' else 0  # Mach-O leading underscore
    defined = {line.split()[-1][strip:] for line in out.splitlines()
               if re.search(r' [TDRSB] ', line)}
    want = exported_entry_points() + [h[2] for h in HOSTS]
    if len(want) < 83:
        return [f'expected >= 83 retired symbols, parsed {len(want)}']
    return ([f'{name} is not defined by libreovim_core.a' for name in want if name not in defined]
            + [f'retired {name} is defined again' for name in RETIRED_HOSTS if name in defined])


def main() -> int:
    errors = check_objects() + check_symbols()
    binary = build_driver()
    res = subprocess.run([str(binary)], capture_output=True, text=True)
    if res.returncode != 0:
        errors.append('host table mismatch:\n' + res.stdout + res.stderr)
    perturbed = subprocess.run([str(binary), 'perturb'], capture_output=True, text=True)
    if perturbed.returncode != 0:
        errors.append('perturbed expectations were not all detected:\n'
                      + perturbed.stdout + perturbed.stderr)
    if errors:
        for err in errors:
            print(f'FAIL: {err}', file=sys.stderr)
        return 1
    print(f'PASS: {len(RETIRED)} retired objects absent/present as required; '
          f'{sum(EXPECTED_FIELD_COUNTS.values())} host fields checked; '
          f'{len(exported_entry_points())} entry points exported by Rust; '
          'perturbation detected.')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())

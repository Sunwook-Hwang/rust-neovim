"""Verify retirement of memline.c under REOVIM_RUST_CORE.

(a) The memline.c object is absent from build/reovim and present in build/baseline.
(b) A C driver linked against libreovim_core.a checks every field of the two remaining
    Rust-exported hosts (`reovim_memline_host`, `reovim_storage_lifecycle_host`) against the
    retired C initializers: constants against the C expressions, pointers against `&symbol`,
    Rust-owned file-scope state against its C initial value. It also checks every constant
    the ported callbacks use (the `/// `EXPR`` + `const` pairs in
    crates/core/src/storage/memline/native.rs) and the native layouts they rely on.
(c) Every non-static function of the ON build of memline.c, and the two hosts, are defined by
    libreovim_core.a.

The Wave 2 bridge-header removal (PR #392) deleted nvim/reovim_{memline,storage_lifecycle,
storage_discovery,storage_change,storage_undo}_defs.h and dropped
`reovim_storage_{discovery,swap_report,selection,recovery}_host` from the Rust core (checked
absent in (c)); their fields (including the recovery `text` callback) are no longer
reachable, so they are not compared. The driver carries the last definitions of the two
remaining host types (still the layout of the Rust hosts), with pointers to host types whose
headers are gone spelled `const void *`.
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
NATIVE = ROOT/'crates/core/src/storage/memline/native.rs'
OUT = ROOT/'build/storage-retired-memline'
HOSTS = ['reovim_memline_host', 'reovim_storage_lifecycle_host']
RETIRED_HOSTS = ('reovim_storage_discovery_host reovim_storage_swap_report_host '
                 'reovim_storage_selection_host reovim_storage_recovery_host').split()

DRIVER = r'''
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <strings.h>
#include <unistd.h>
#include "nvim/autocmd_defs.h"
#include "nvim/buffer_defs.h"
#include "nvim/change.h"
#include "nvim/cursor.h"
#include "nvim/drawscreen.h"
#include "nvim/eval/vars.h"
#include "nvim/ex_cmds_defs.h"
#include "nvim/fileio.h"
#include "nvim/getchar.h"
#include "nvim/globals.h"
#include "nvim/highlight_defs.h"
#include "nvim/mark.h"
#include "nvim/mbyte.h"
#include "nvim/memfile.h"
#include "nvim/memline.h"
#include "nvim/message.h"
#include "nvim/option.h"
#include "nvim/option_defs.h"
#include "nvim/option_vars.h"
#include "nvim/os/fs.h"
#include "nvim/os/fs_defs.h"
#include "nvim/os/input.h"
#include "nvim/os/os.h"
#include "nvim/os/proc.h"
#include "nvim/os/time.h"
#include "nvim/path.h"
#include "nvim/spell.h"
#include "nvim/strings.h"
#include "nvim/ui.h"
#include "nvim/ui_defs.h"
#include "nvim/undo.h"
#include "nvim/version.h"
#include "nvim/memline_defs.h"
#include "nvim/reovim_allocation_defs.h"
#include "nvim/reovim_window_defs.h"
// Last definitions of the deleted nvim/reovim_{memline,storage_lifecycle}_defs.h.
typedef struct {
 const void *memfile;
 const ReovimAllocationHost *allocation;
 void **current;
 size_t lines_offset,previous_lines,flush_count,deleted_bytes,deleted_bytes2,deleted_points,deleted_units,need_points,callbacks_size;
 const int *inhibit;
 int *recursive;
 char *questions;
 bool *flushing;
 linenr_T *lowest;
 void **last_buffer;
 linenr_T *last_line,*last_chunk_line;
 int *last_chunk;
 size_t fixeol,binary,eol;
 int (*file_format)(const buf_T *);
 bool allocate_lines;
 void (*error)(int,buf_T *,int64_t);
 int (*open_buffer)(void);
} ReovimMemlineHost;
extern const ReovimMemlineHost reovim_memline_host;
typedef struct ReovimStorageStat {int64_t seconds,nanos;uint64_t size,inode;int mode;} ReovimStorageStat;
typedef struct ReovimStorageLifecycleHost {
 const ReovimMemlineHost *lines;const ReovimWindowHost *window;const struct ReovimStorageUndoHost *undo;
 const int *command_flags;const OptInt *update_count;char **directory;
 size_t spell,swapfile,may_swap,readonly,changed,flags,full_name,encoding,mtime,mtime_ns,read_time,read_ns,original_size,original_mode;
 int *silent,*no_wait;bool *need_wait,*did_check,*need_check;
 char **version;int readonly_flag;size_t path_capacity;
 bool (*exists)(const char *);
 int (*full_path)(const char *,char *,size_t,bool);
 char *(*path_tail)(const char *);
 char *(*concat)(const char *,const char *,bool);
 size_t (*home_replace)(const buf_T *,const char *,char *,size_t,bool);
 bool (*stat)(const char *,ReovimStorageStat *);
} ReovimStorageLifecycleHost;
extern const ReovimStorageLifecycleHost reovim_storage_lifecycle_host;
extern const ReovimAllocationHost reovim_allocation_host;
extern const ReovimWindowHost reovim_window_host;
extern const char reovim_memfile_host, reovim_storage_undo_host;
void getout(int exitval);  // main.h (it also declares main())
static int failures;
#define EQ(field, expected) do { if ((uintmax_t)(field) != (uintmax_t)(expected)) { \
  fprintf(stderr, "%s: %ju != %ju\n", #field, (uintmax_t)(field), (uintmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
int main(void)
{
  const ReovimMemlineHost *m = &reovim_memline_host;
  PTR(m->memfile, &reovim_memfile_host); PTR(m->allocation, &reovim_allocation_host);
  PTR(m->current, &curbuf);
  EQ(m->lines_offset, offsetof(buf_T, b_ml)); EQ(m->previous_lines, offsetof(buf_T, b_prev_line_count));
  EQ(m->flush_count, offsetof(buf_T, flush_count)); EQ(m->deleted_bytes, offsetof(buf_T, deleted_bytes));
  EQ(m->deleted_bytes2, offsetof(buf_T, deleted_bytes2));
  EQ(m->deleted_points, offsetof(buf_T, deleted_codepoints));
  EQ(m->deleted_units, offsetof(buf_T, deleted_codeunits));
  EQ(m->need_points, offsetof(buf_T, update_need_codepoints));
  EQ(m->callbacks_size, offsetof(buf_T, update_callbacks.size));
  PTR(m->inhibit, &inhibit_delete_count);
  // Rust-owned file-scope state: distinct, zero-initialized like the C statics.
  SET(m->recursive); SET(m->questions); SET(m->flushing); SET(m->lowest); SET(m->last_buffer);
  SET(m->last_line); SET(m->last_chunk_line); SET(m->last_chunk);
  EQ(*m->recursive, 0); EQ(*m->flushing, false); EQ(*m->lowest, 0); PTR(*m->last_buffer, NULL);
  EQ(*m->last_line, 0); EQ(*m->last_chunk_line, 0); EQ(*m->last_chunk, 0);
  {
    const void *state[] = { m->recursive, m->questions, m->flushing, m->lowest, m->last_buffer,
                            m->last_line, m->last_chunk_line, m->last_chunk };
    for (size_t i = 0; i < sizeof state / sizeof state[0]; i++)
      for (size_t j = i + 1; j < sizeof state / sizeof state[0]; j++)
        if (state[i] == state[j]) { fprintf(stderr, "state %zu aliases %zu\n", i, j); failures++; }
  }
  EQ(m->fixeol, offsetof(buf_T, b_p_fixeol)); EQ(m->binary, offsetof(buf_T, b_p_bin));
  EQ(m->eol, offsetof(buf_T, b_p_eol)); PTR(m->file_format, get_fileformat);
#if __has_feature(address_sanitizer)
  EQ(m->allocate_lines, true);
#else
  EQ(m->allocate_lines, false);
#endif
  SET(m->error); SET(m->open_buffer);

  const ReovimStorageLifecycleHost *l = &reovim_storage_lifecycle_host;
  PTR(l->lines, m); PTR(l->window, &reovim_window_host); PTR(l->undo, &reovim_storage_undo_host);
  PTR(l->command_flags, &cmdmod.cmod_flags); PTR(l->update_count, &p_uc); PTR(l->directory, &p_dir);
  EQ(l->spell, offsetof(buf_T, b_spell)); EQ(l->swapfile, offsetof(buf_T, b_p_swf));
  EQ(l->may_swap, offsetof(buf_T, b_may_swap)); EQ(l->readonly, offsetof(buf_T, b_p_ro));
  EQ(l->changed, offsetof(buf_T, b_changed)); EQ(l->flags, offsetof(buf_T, b_flags));
  EQ(l->full_name, offsetof(buf_T, b_ffname)); EQ(l->encoding, offsetof(buf_T, b_p_fenc));
  EQ(l->mtime, offsetof(buf_T, b_mtime)); EQ(l->mtime_ns, offsetof(buf_T, b_mtime_ns));
  EQ(l->read_time, offsetof(buf_T, b_mtime_read)); EQ(l->read_ns, offsetof(buf_T, b_mtime_read_ns));
  EQ(l->original_size, offsetof(buf_T, b_orig_size)); EQ(l->original_mode, offsetof(buf_T, b_orig_mode));
  PTR(l->silent, &msg_silent); PTR(l->no_wait, &no_wait_return); PTR(l->need_wait, &need_wait_return);
  PTR(l->did_check, &did_check_timestamps); PTR(l->need_check, &need_check_timestamps);
  PTR(l->version, &Versions[0]); EQ(l->readonly_flag, O_RDONLY); EQ(l->path_capacity, MAXPATHL);
  PTR(l->exists, os_path_exists); PTR(l->full_path, vim_FullName);
  PTR(l->path_tail, path_tail); PTR(l->concat, concat_fnames);
  PTR(l->home_replace, home_replace); SET(l->stat);


  // Layouts the ported callbacks rely on (crates/core/src/storage/memline/native.rs tests).
  EQ(sizeof(FileInfo), 160); EQ(offsetof(FileInfo, stat.st_mode), 8);
  EQ(offsetof(FileInfo, stat.st_uid), 24); EQ(offsetof(FileInfo, stat.st_mtim.tv_sec), 112);
  EQ(offsetof(FileInfo, stat.st_mtim.tv_nsec), 120);
  EQ(sizeof(OptVal), 24); EQ(offsetof(OptVal, data), 8); EQ(sizeof(StringBuilder), 24);
  EQ(offsetof(StringBuilder, items), 16); EQ(offsetof(cmdmod_T, cmod_flags), 0);
  EQ(ML_APPEND_NEW, 1); EQ(sizeof(time_t), 8);

  // Callback constants of native.rs.
@CONSTANTS@
  if (failures) return 1;
  puts("memline retired hosts matched");
  return 0;
}
'''


def constants():
    """(`C expression`, Rust value) pairs declared as `/// `EXPR`` + `const NAME: T = VALUE;`."""
    pairs = re.findall(r'^/// `([^`]+)`[^\n]*\nconst \w+: \w+ = ([^;]+);', NATIVE.read_text(), re.M)
    # IOSIZE (PR #381) and offsetof(buf_T, b_fname) (PR #392) went with the retired
    # recovery/discovery hosts that used them.
    assert len(pairs) == 12, pairs
    return pairs


def objects(build):
    return sorted(str(p.relative_to(build))
                  for p in build.glob('src/nvim/CMakeFiles/nvim_bin.dir/memline.c.o'))


def on_build_exports():
    on = subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2'],
                        input=(NVIM/'memline.c').read_text(), capture_output=True, text=True,
                        check=True).stdout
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
    names = on_build_exports()
    assert len(names) == 50, names
    expected = names + HOSTS
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing
    revived = [s for s in RETIRED_HOSTS if s in defined]
    assert not revived, revived

    # (b) host tables and callback constants
    checks = ''.join(f'  EQ({expr}, {value.strip()});\n' for expr, value in constants())
    checks = checks.replace("b'A'", "'A'")
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT/'driver.c').write_text(DRIVER.replace('@CONSTANTS@', checks))
    flags = ['cc', '-std=gnu11', '-O1', '-g', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src', 'tests/retired_headers']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    subprocess.run([str(binary)], check=True)
    print(f'{len(objects(ROOT/"build/baseline"))} C object retired; {len(expected)} symbols '
          f'defined by libreovim_core.a; {len(constants())} callback constants matched')


if __name__ == '__main__':
    main()

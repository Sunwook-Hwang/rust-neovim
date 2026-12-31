# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare the Rust grid kernel with the actual upstream C delta loop."""
import sys
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
out = root / 'build/abi'
out.mkdir(parents=True, exist_ok=True)
source = (root / 'upstream/neovim/src/nvim/grid.c').read_text()
a = source.index('static int grid_char_needs_redraw(')
b = source.index('/// Move one buffered line', a)
predicate = source[a:b]
a = source.index('  redraw_next = grid_char_needs_redraw(', source.index('void grid_put_linebuf('))
b = source.index('\n  if (clear_next) {', a)
loop = source[a:b]
header = '''
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
'''
types = (root / 'upstream/neovim/src/nvim/types_defs.h').read_text().splitlines()
header += '\n'.join(line for line in types if line.startswith(('typedef uint32_t schar_T;', 'typedef int32_t sattr_T;')))
header += '''
typedef struct { schar_T *chars; sattr_T *attrs; int *vcols; } ScreenGrid;
typedef struct { int start, end; bool clear_next; } GridDelta;
static const schar_T *linebuf_char;
static const sattr_T *linebuf_attr;
static const int *linebuf_vcol;
static bool exmode_active;
static int rdb_flags;
#define kOptRdbFlagNodelta 1
#define NUL 0
extern GridDelta reovim_grid_update(schar_T *, sattr_T *, int *, size_t,
                                  const schar_T *, const sattr_T *, const int *,
                                  size_t, size_t, bool);
'''
wrapper = '''
static GridDelta c_grid_update(schar_T *chars, sattr_T *attrs, int *vcols, size_t width,
                              const schar_T *next_chars, const sattr_T *next_attrs,
                              const int *next_vcols, size_t start, size_t end, bool force)
{
  ScreenGrid screen = { chars, attrs, vcols };
  ScreenGrid *grid = &screen;
  linebuf_char = next_chars; linebuf_attr = next_attrs; linebuf_vcol = next_vcols;
  exmode_active = force; rdb_flags = 0;
  size_t off_to = 0, max_off_to = width;
  int col = (int)start, endcol = (int)end;
  bool redraw_next, clear_next = false;
'''
wrapper += loop + '\n  return (GridDelta){ start_dirty, end_dirty, clear_next };\n}\n'
(out / 'grid_abi.c').write_text(header + predicate + wrapper + (root / 'tests/grid_abi.c').read_text())
subprocess.run(['cargo', 'build', '--offline', '--locked', '--release'], cwd=root, check=True)
subprocess.run(['cc', '-O1', '-g', '-fsanitize=address,undefined', str(out / 'grid_abi.c'),
                str(root / 'target/release/libreovim_core.a'), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []), '-o', str(out / 'grid_abi')], check=True)
subprocess.run([str(out / 'grid_abi')], check=True)

# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Validate the profiled Ex range caller against its actual pinned C branch."""
import sys
from pathlib import Path
import re,subprocess
root=Path(__file__).resolve().parents[1];out=root/'build/abi';out.mkdir(parents=True,exist_ok=True)
s=(root/'upstream/neovim/src/nvim/ex_docmd.c').read_text()
def function(name):
 m=re.search(r'^(?![ \t]*/)[A-Za-z_][^;\n]*\b'+name+r'\([^;]*?\n\{',s,re.M)
 return s[m.start():s.index('\n}\n',m.end())+3]+'\n'
header=r'''
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <assert.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#define NUL 0
#define EXPAND_NOTHING 0
static char *skipwhite(const char *p) {while(*p==' '||*p=='\t')p++;return (char *)p;}
// The range set is ASCII-only: every non-ASCII codepoint is absent.
static char *vim_strchr(const char *p,int c) {return c>0&&c<128?strchr(p,c):NULL;}
'''
body=function('skip_colon_white')+function('skip_range')+r'''
extern char *reovim_ex_colon_white(const char *, bool);
extern char *reovim_ex_range(const char *, int *, int);
static char *bridge_skip_colon_white(const char *p, bool skipleadingwhite) { return reovim_ex_colon_white(p, skipleadingwhite); }
static char *bridge_skip_range(const char *cmd, int *ctx) { return reovim_ex_range(cmd, ctx, EXPAND_NOTHING); }
'''
(out/'command_abi.c').write_text(header+body+(root/'tests/command_abi.c').read_text())
subprocess.run(['cargo','build','--release','--offline','--locked'],cwd=root,check=True)
subprocess.run(['cc','-O1','-g','-fsanitize=address,undefined',str(out/'command_abi.c'),str(root/'target/release/libreovim_core.a'), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),'-o',str(out/'command_abi')],check=True)
subprocess.run([str(out/'command_abi')],check=True)

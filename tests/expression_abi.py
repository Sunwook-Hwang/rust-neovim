# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Compare pinned C arithmetic and PRNG kernels, with ASAN/UBSAN and exact state."""
import sys
from pathlib import Path
import re, subprocess
root=Path(__file__).resolve().parents[1];out=root/'build/abi';out.mkdir(exist_ok=True)
def function(text,name):
 m=re.search(r'^(?![ \t]*/)[A-Za-z_][^;\n]*\b'+name+r'\([^;]*?\n\{',text,re.M)
 assert m,name
 return text[m.start():text.index('\n}\n',m.end())+3]+'\n'
header='''#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include "nvim/eval/typval_defs.h"
#include "nvim/reovim_expression_defs.h"
#undef FUNC_ATTR_CONST
#undef FUNC_ATTR_WARN_UNUSED_RESULT
#undef FUNC_ATTR_NONNULL_ALL
#undef FUNC_ATTR_ALWAYS_INLINE
#define FUNC_ATTR_CONST
#define FUNC_ATTR_WARN_UNUSED_RESULT
#define FUNC_ATTR_NONNULL_ALL
#define FUNC_ATTR_ALWAYS_INLINE
'''
expr_defs = (root/'tests/retired_headers/nvim/reovim_expression_defs.h').read_text()
for ret,name,args in re.findall(r'^  (.+?) \(\*(\w+)\)\((.*?)\);',expr_defs,re.M):
 sig=', '.join(t.strip()+' arg'+str(i) for i,t in enumerate(args.split(','))) if args!='void' else 'void'
 header+=f'static {ret} unused_{name}({sig}) {{ abort(); }}\n'
header+='static const ReovimExpressionHost host = {\n'+''.join(f'.{name}=unused_{name},\n' for _,name,_ in re.findall(r'^  (.+?) \(\*(\w+)\)\((.*?)\);',expr_defs,re.M))+'};\n'
for name,file,args,ret in [('num_divide','eval.c','int64_t,int64_t','int64_t'),('num_modulus','eval.c','int64_t,int64_t','int64_t'),('splitmix32','eval/funcs.c','uint32_t*','uint32_t'),('shuffle_xoshiro128starstar','eval/funcs.c','uint32_t*,uint32_t*,uint32_t*,uint32_t*','uint32_t')]:
 header+=function((root/'upstream/neovim/src/nvim'/file).read_text(),name)
 header+=f'extern {ret} reovim_{name}(const ReovimExpressionHost*,{args});\n'
header+=(root/'tests/expression_abi.c').read_text()
(out/'expression_abi.c').write_text(header)
subprocess.run(['cargo','build','--release','--offline','--locked'],cwd=root,check=True)
shim_src = out/'expression_abi_shim.rs'
shim_lib = out/'libexpression_abi_shim.a'
shim_src.write_text(r'''
#![allow(clippy::missing_safety_doc)]
use reovim_core::value::expression::{self as e, ExpressionHost};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_num_divide(h: *const ExpressionHost, a: i64, b: i64) -> i64 {
    unsafe { e::reovim_num_divide(h, a, b) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_num_modulus(h: *const ExpressionHost, a: i64, b: i64) -> i64 {
    unsafe { e::reovim_num_modulus(h, a, b) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_splitmix32(h: *const ExpressionHost, x: *mut u32) -> u32 {
    unsafe { e::reovim_splitmix32(h, x) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_shuffle_xoshiro128starstar(
    h: *const ExpressionHost,
    x: *mut u32,
    y: *mut u32,
    z: *mut u32,
    w: *mut u32,
) -> u32 {
    unsafe { e::reovim_shuffle_xoshiro128starstar(h, x, y, z, w) }
}
''')
subprocess.run([
    'rustc', '--crate-type=staticlib', '--edition=2024', '-O',
    str(shim_src),
    '--extern', f'reovim_core={root}/target/release/libreovim_core.rlib',
    "-L", f"dependency={root}/target/release/deps", *[a for d in (root / "target/release/build").glob("*/*/out") for a in ("-L", f"dependency={d}")],
    '-o', str(shim_lib),
], check=True)
subprocess.run(['cc','-std=gnu11','-O1','-g','-fsanitize=address,undefined','-I'+str(root/'upstream/neovim/src'), '-I' + str(root / 'tests/retired_headers'),'-I'+str(root/'build/reovim/include'),'-I'+str(root/'build/reovim/cmake.config'),str(out/'expression_abi.c'),str(shim_lib), *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else []),'-o',str(out/'expression_abi')],check=True)
subprocess.run([str(out/'expression_abi')],check=True)

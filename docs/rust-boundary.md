# Rust porting boundary

This page lists where the Rust code of rust-neovim still meets C: the libraries it calls and the symbols it
exports. The numbers are for v0.5.1 (`7c0c840c`), counted by `scripts/boundary_audit.py`.

## 1. Ported to Rust

No C file of Neovim's core is compiled (`core_c_files_compiled = 0`), and the code that once connected
the C core with the Rust core is gone. These libraries, which Neovim uses as C code, are Rust too:

| Library | Rust location | Notes |
| --- | --- | --- |
| `libmpack` | `crates/lua/src/mpack/` | #642, #650 |
| `libtermkey` | `crates/edit/src/input/tui/termkey/` | #644, #651 |
| `lua-cjson` | `crates/lua/src/lua/json.rs` | #648, #651 |
| `xdiff` | `crates/xdiff/` (`#![forbid(unsafe_code)]`) | #649, #652, #654 |
| `libvterm` | `crates/base/src/vterm/`, `crates/ui/src/terminal/emulator.rs` | #647, #655, #657, #658, #660 |
| `utf8proc` | generated tables, Unicode 17.0.0 | #667, #682, #685 |
| `luv` | `crates/lua/src/lua/luv/` | the `vim.uv` binding |
| LPeg | `crates/lpeg/` | adapted from retex-lpeg, see [NOTICE](../NOTICE) |
| `unibilium` | `crates/ui/src/terminfo/` | reads terminfo entries |

## 2. C libraries that are still called

The audit counts 9 `extern "C"` blocks (`extern_c_blocks = 9`):

| File | Blocks | Library | Why it stays |
| --- | ---: | --- | --- |
| `crates/lua/src/lua/stack/native.rs` | 1 | LuaJIT 2.1, the `lua_*` API | Lua plugins and LuaJIT `ffi` |
| `crates/core/src/ffi/luajit.rs` | 1 | LuaJIT 2.1 | as above |
| `crates/lua/src/lua/luv/native.rs` | 1 | libuv, for `vim.uv` | plugins share the event loop with the editor |
| `crates/core/src/ffi/libuv.rs` | 1 | libuv, for the editor | event loop, files, processes, terminals, timers |
| `crates/core/src/ffi/treesitter.rs` | 1 | Tree-sitter | compiled grammar parsers use its C ABI |
| `crates/base/src/libc_ext.rs` | 3 | libc, iconv and the mimalloc allocator | operating system and memory allocation |
| `crates/base/src/win32.rs` | 1 | Windows `kernel32` | operating system |

The `upcalls*.rs` files also have `extern` blocks. They connect Rust crates with each other, and the
audit counts them separately.

## 3. Symbols with a C name

- `no_mangle_exports = 176`: functions with a C name, for LuaJIT's `ffi.C`, callbacks from C libraries and
  ABI checks. Two of them have a name that Neovim does not have (`non_nvim_exports = 2`).
- `no_mangle_statics = 17`: global variables with a C name.
- `extern_statics_unique = 3`: `stdout`, `stderr` and `environ`, taken from libc.

## 4. Audit

```sh
python3 scripts/boundary_audit.py --check-baseline docs/boundary-baseline.json
```

It fails when a count is higher than in [boundary-baseline.json](boundary-baseline.json).
`no_mangle_exports` is only reported.

| Metric | v0.5.1 |
| --- | ---: |
| `core_c_files_compiled` | 0 |
| `reovim_bridge_headers` | 0 |
| `host_structs` / `host_fn_ptrs` / `host_offset_fields` | 0 / 0 / 0 |
| `neovim_core_trampolines_unique` / `neovim_core_trampolines_refs` | 0 / 0 |
| `reovim_internal_extern_fns` | 0 |
| `hybrid_c_functions` | 0 |
| `extern_c_blocks` | 9 |
| `extern_statics_unique` | 3 |
| `no_mangle_exports` | 176 |
| `no_mangle_statics` | 17 |
| `non_nvim_exports` | 2 |

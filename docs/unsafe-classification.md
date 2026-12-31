# Where `unsafe` is, and why

`scripts/unsafe_classify.py` sorts every `unsafe` in `crates/*/src` by the reason it is there; its docstring states the rules.
Everything between the GENERATED markers comes from `python3 scripts/unsafe_classify.py --report`, which also prints the change since the
previous report. It is run once per gate batch, so between batches the numbers lag behind the code.

Read the classes as estimates. The rules look at names and types, not at resolved items. In hand-checked samples about nine blocks in ten
had the right class. The usual error is a `global_cell` or `raw_text` block given as `raw_struct`, so `raw_struct` is overcounted.

Limits: code made by build scripts is not scanned. Exports made by macros or `export_name` are not listed, and an export "named nowhere
else" can still be used by build-script output or by a plugin. Calls resolve by name, so equal names share a row in the callee table.

<!-- GENERATED:BEGIN scripts/unsafe_classify.py --report -->
## What v0.5.0 completion means in numbers

- 77 of 180 blocks have a boundary class as their primary class; 103 are internal and have to go.
- 25 internal blocks only call another `unsafe fn` of ours: they go when the callee becomes safe.
- 78 blocks have raw access of their own. 1 of them (`entity_offset`, `global_cell`, `entity_ref`) belong to a Stage 3 unit; 77 (raw text, raw struct pointers, containers, Vimscript values, other) belong to none.

## Shape of the blocks

Merging blocks or hiding them in macros lowers the counters but raises these.

- Lines per block: median 1, 95th percentile 16, longest 47; 621 lines inside blocks in all.
- Macros that hold `unsafe`: 9. `#[allow(...)]` outside test files: 500.

## Blocks by primary class and crate

| class | base | core | display | edit | expr | features | lpeg | lua | storage | ui | total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ffi_export | 0 | 2 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 4 |
| ffi_external | 13 | 12 | 0 | 0 | 1 | 4 | 0 | 43 | 0 | 0 | 73 |
| entity_offset | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| typval | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| raw_collection | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| raw_text | 12 | 9 | 0 | 4 | 0 | 1 | 0 | 3 | 0 | 6 | 35 |
| global_cell | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 |
| entity_ref | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| raw_struct | 7 | 14 | 1 | 0 | 0 | 0 | 0 | 15 | 0 | 1 | 38 |
| internal_call | 5 | 8 | 0 | 1 | 0 | 0 | 1 | 9 | 1 | 0 | 25 |
| other | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 3 | 0 | 0 | 4 |
| total | 37 | 47 | 1 | 6 | 1 | 5 | 1 | 73 | 1 | 8 | 180 |

## Other kinds by primary class

| class | unsafe_fn | raw_deref_safe_fn | unsafe_impl |
| --- | --- | --- | --- |
| ffi_export | 5 | 0 | 0 |
| ffi_external | 6 | 0 | 0 |
| entity_offset | 0 | 0 | 0 |
| typval | 0 | 0 | 0 |
| raw_collection | 0 | 0 | 0 |
| raw_text | 25 | 0 | 0 |
| global_cell | 1 | 0 | 10 |
| entity_ref | 0 | 0 | 0 |
| raw_struct | 7 | 0 | 0 |
| internal_call | 8 | 0 | 0 |
| other | 19 | 0 | 0 |
| total | 71 | 0 | 10 |

## Boundary

- Boundary blocks today: 77 of 180; 103 are internal.
- Of those, 68 do boundary work only and 9 also do internal raw access.
- 59 are 1 or 2 lines long; 6 are over 10 lines.
- Distinct foreign functions called: 76.
- Exported C functions written out in source: 47. Named nowhere else in crates/ or in runtime Lua: 14: `digraph_getlist_common`, `eval_call_provider`, `find_tabwin`, `find_win_by_nr_or_id`, `get_keymap_str`, `get_vim_var_str`, `hl_msg_free`, `keymap_ga_clear`, `num_divide`, `num_modulus`, `remote_ui_raw_line`, `skip_expr`, `vim_iswordc_tab`, `win_findbuf`.

## What removes each class

| class | primary | in any class | Stage 3 unit | remains as boundary |
| --- | --- | --- | --- | --- |
| ffi_export | 4 | 4 | none: legitimate boundary | 4 |
| ffi_external | 73 | 73 | none: legitimate boundary | 73 |
| entity_offset | 0 | 0 | U4.1, U4.2 (window), U5.2, U5.3 (buffer), U3.3 (tab page), U2.3 (frame) | 0 |
| typval | 0 | 0 | no unit yet | 0 |
| raw_collection | 0 | 0 | no unit yet (U6.3 and U6.4 take the handle maps and exception lists only) | 0 |
| raw_text | 35 | 41 | no unit yet | 0 |
| global_cell | 1 | 1 | U6.2 to U6.7 | 0 |
| entity_ref | 0 | 1 | U2.2, U3.2, U4.3, U4.4, U5.1, U5.4 | 0 |
| raw_struct | 38 | 45 | no unit yet | 0 |
| internal_call | 25 | 25 | no unit yet: goes when the callee becomes safe | 0 |
| other | 4 | 4 | no unit yet | 0 |

## Work items by blocks removed

One item is one class in one crate and lane. `internal_call` blocks are left out: they follow their callee.

| # | blocks | class | crate | lane | files | largest files |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 15 | raw_struct | lua | none | 5 | lua/stack.rs (8), lua/luv/request.rs (3), lua/treesitter_async.rs (2) |
| 2 | 14 | raw_struct | core | none | 6 | filesystem/windows_links.rs (4), ffi/treesitter.rs (3), script/api_value.rs (3) |
| 3 | 12 | raw_text | base | none | 6 | c_memory.rs (3), keycodes_retired.rs (3), cstr_arg.rs (2) |
| 4 | 9 | raw_text | core | none | 4 | paths/retired.rs (4), storage/change/retired.rs (3), script/api_own.rs (1) |
| 5 | 7 | raw_struct | base | none | 3 | c_memory.rs (3), allocation.rs (2), keycodes_retired.rs (2) |
| 6 | 6 | raw_text | ui | s3-ui | 3 | grid/retired.rs (4), signs/retired.rs (1), statusline/retired.rs (1) |
| 7 | 4 | raw_text | edit | none | 2 | input/register/retired.rs (3), input/edit/retired.rs (1) |
| 8 | 3 | other | lua | none | 2 | lua/stack.rs (2), lua/luv/native.rs (1) |
| 9 | 3 | raw_text | lua | none | 3 | lua/luv/native.rs (1), lua/luv/request.rs (1), lua/treesitter.rs (1) |
| 10 | 1 | global_cell | core | none | 1 | ffi/treesitter.rs (1) |
| 11 | 1 | other | core | none | 1 | runtime_rs/uv/backend/libuv/os.rs (1) |
| 12 | 1 | raw_text | features | s3-feat | 1 | os_libcall.rs (1) |

Internal blocks per lane:

| lane | blocks |
| --- | --- |
| none | 93 |
| s3-ui | 8 |
| s3-feat | 1 |
| s3-stor | 1 |

Covered by no lane, by crate: core 33, lua 30, base 24, edit 5, lpeg 1.

## Internal `unsafe fn` with the most calling blocks

`removes` counts the blocks that hold nothing else unsafe: they go when this one function becomes safe.

| function | calling blocks | removes |
| --- | --- | --- |
| `from_parts` | 6 | 6 |
| `from_raw` | 6 | 4 |
| `open` | 3 | 2 |
| `ts_parser_parse_with_options` | 2 | 1 |
| `entry_write_reg_contents_ex` | 1 | 1 |
| `free` | 1 | 1 |
| `from_raw_fd` | 1 | 1 |
| `items_mut` | 1 | 1 |
| `lend` | 1 | 1 |
| `malloc` | 1 | 1 |
| `op` | 1 | 1 |
| `predicate` | 1 | 1 |
| `realloc` | 1 | 1 |
| `reovim_xfree` | 1 | 0 |
| `ts_parser_parse` | 1 | 0 |
| `ts_parser_set_logger` | 1 | 1 |
| `unpack_script_ref` | 1 | 1 |

## Files with the most blocks

| file | blocks | boundary | lane | main classes |
| --- | --- | --- | --- | --- |
| crates/lua/src/lua/stack.rs | 36 | 26 | none | ffi_external 26, raw_struct 8, other 2 |
| crates/base/src/c_memory.rs | 6 | 0 | none | raw_struct 3, raw_text 3 |
| crates/core/src/ffi/treesitter.rs | 6 | 1 | none | raw_struct 3, ffi_external 1, global_cell 1 |
| crates/lua/src/lua/luv/request.rs | 6 | 2 | none | raw_struct 3, ffi_external 2, raw_text 1 |
| crates/base/src/allocation.rs | 5 | 0 | none | internal_call 3, raw_struct 2 |
| crates/base/src/keycodes_retired.rs | 5 | 0 | none | raw_text 3, raw_struct 2 |
| crates/base/src/libc_ext.rs | 5 | 4 | none | ffi_external 4, raw_text 1 |
| crates/core/src/ffi/libuv.rs | 5 | 3 | none | ffi_external 3, raw_struct 2 |
| crates/core/src/filesystem/windows_links.rs | 5 | 1 | none | raw_struct 4, ffi_external 1 |
| crates/core/src/os_win_conpty_impl.rs | 5 | 4 | none | ffi_external 4, internal_call 1 |
| crates/core/src/script/api_value.rs | 5 | 0 | none | raw_struct 3, internal_call 2 |
| crates/ui/src/grid/retired.rs | 5 | 0 | s3-ui | raw_text 4, raw_struct 1 |
| crates/core/src/foundations/map_tables.rs | 4 | 0 | none | internal_call 3, raw_struct 1 |
| crates/core/src/paths/retired.rs | 4 | 0 | none | raw_text 4 |
| crates/edit/src/input/register/retired.rs | 4 | 0 | none | raw_text 3, internal_call 1 |
| crates/lua/src/lua/luv/stream.rs | 4 | 4 | none | ffi_external 4 |
| crates/lua/src/lua/treesitter.rs | 4 | 0 | none | internal_call 3, raw_text 1 |
| crates/base/src/garray.rs | 3 | 0 | none | internal_call 2, raw_text 1 |
| crates/base/src/text.rs | 3 | 1 | none | raw_text 2, ffi_external 1 |
| crates/base/src/uv_native/os.rs | 3 | 3 | none | ffi_external 3 |
| crates/core/src/storage/change/retired.rs | 3 | 0 | none | raw_text 3 |
| crates/lua/src/lua/luv/loop_api.rs | 3 | 2 | none | ffi_external 2, internal_call 1 |
| crates/lua/src/lua/luv/native.rs | 3 | 0 | none | other 1, raw_struct 1, raw_text 1 |
| crates/lua/src/lua/luv/udp.rs | 3 | 3 | none | ffi_external 3 |
| crates/lua/src/lua/treesitter_async.rs | 3 | 0 | none | raw_struct 2, internal_call 1 |
| crates/base/src/cstr_arg.rs | 2 | 0 | none | raw_text 2 |
| crates/base/src/environment_users.rs | 2 | 2 | none | ffi_external 2 |
| crates/core/src/runtime_rs/uv/backend/libuv/os.rs | 2 | 0 | none | other 1, raw_struct 1 |
| crates/features/src/os_pty/spawn.rs | 2 | 2 | s3-feat | ffi_external 2 |
| crates/lua/src/lua/luv/pipe.rs | 2 | 2 | none | ffi_external 2 |
| crates/base/src/conversion.rs | 1 | 1 | none | ffi_external 1 |
| crates/base/src/environment_identity.rs | 1 | 1 | none | ffi_external 1 |
| crates/base/src/filesystem_attributes.rs | 1 | 1 | none | ffi_external 1 |
| crates/core/src/environment/locale.rs | 1 | 1 | none | ffi_external 1 |
| crates/core/src/message/retired.rs | 1 | 1 | none | ffi_export 1 |
| crates/core/src/runtime_rs/uv/backend/libuv/handles/pipe.rs | 1 | 0 | none | internal_call 1 |
| crates/core/src/runtime_rs/uv/backend/libuv/terminal_output.rs | 1 | 1 | none | ffi_external 1 |
| crates/core/src/script/api_own.rs | 1 | 0 | none | raw_text 1 |
| crates/core/src/script/bridge_value.rs | 1 | 0 | none | raw_text 1 |
| crates/core/src/value/mbyte.rs | 1 | 1 | none | ffi_external 1 |
<!-- GENERATED:END -->

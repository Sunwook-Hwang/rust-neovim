# C-core audit: Neovim v0.12.5..v0.12.6

## Why

PR #1464 moved `runtime/` to v0.12.6. This audit checks the other half: every
upstream v0.12.5..v0.12.6 commit that touches `src/`, and whether rvim's Rust core
has it. Upstream range: 5885a30e..779c3696, 31 commits, 15 touch `src/`.

## Result

All 12 behaviour fixes are already in the Rust core. Nothing needed porting.
`tests/core_v0126_parity.py` runs 8 cases against the real binary. The 6 cases
with a visible difference fail on C v0.12.5 (`build/baseline`) and pass on rvim
and on nvim v0.12.6. `crates/base/src/vterm/pen.rs` gains a unit test for the
one fix that neither a headless probe nor an existing test covered (SGR colour space id).

| Upstream | Fix | Verdict | Evidence |
|---|---|---|---|
| 8fc148f vim-patch 9.2.1162 | cursor with 'linebreak' + large 'tabstop' (plines.c) | matched | `crates/edit/src/cursor/plines.rs:440` uses `vcol + adj - max`; probe `linebreak_tabstop` = [3, 8] (0.12.5: [3, 3]) |
| efa6905 | mpack ints beyond int32 (mpack conv/core) | matched | `crates/base/src/mpack.rs` `pack_number` and SINT writer cite efa6905a20; probe `mpack_int` (0.12.5 packs 2^64 as uint64) |
| 5eb59f0 | terminal S-Del and other modified keys (keycodes.c, terminal.c) | matched | `crates/ui/src/terminal/keys.rs:54` `unsimplify_key` cites 5eb59f083b; probe sends `<S-Del>` as `CSI 3;2~` (0.12.5 sends nothing) |
| dd29220 #41711 | empty 'filetype' does not count for :setf (autocmd.c) | matched | `crates/events/src/autocmd/engine.rs:252`; probe `setf_after_empty_filetype` = markdown (0.12.5: '') |
| 0f5a58e vim-patch 8.2.1353 | wide char in a 1-wide terminal (vterm/screen.c) | matched | `crates/base/src/vterm/screen.rs` `putglyph` clamps the gap fill to the row end; probe stays alive |
| 61e12c5 vim-patch 9.2.1040 | matchfuzzypos() hoists toupper (fuzzy.c) | n/a | speed-only refactor, same result |
| ff75740 #41770 | TUI: ESC before kitty repeat/release is not Alt (termkey.c) | matched | `crates/edit/src/input/tui/termkey/mod.rs:637`; unit test `esc_before_kitty_repeat_or_release_is_a_plain_esc` (golden.rs:618) |
| 17b908f #41686 | menu_get() noremap vs <script> (menu.c) | matched | `crates/ui/src/menu/metadata.rs:117` compares `== -1` / `== -2`; probe `menu_get` (0.12.5: [1, 1] for both) |
| a5fab3a #41683 | msgpack truncated string OOB read (unpacker.c) | matched | `crates/core/src/event/unpacker.rs:923` checks `remaining >= t.len` after the header; probe `shada_truncated_string` |
| 7d29bb7 #41695 | fuzmatch_str_free frees wrong element (fuzzy.c) | matched | `crates/display/src/fuzzy.rs:881` frees element `i` |
| 04197de #41640 | statuscolumn item array overflow (statusline.c) | matched | `crates/ui/src/statusline.rs:2402` `item_at_current` grows before mid-format items (cites 04197decd6); probe `statuscolumn_many_items` |
| 4777d27 #41491 | truecolor SGR with colour space id (vterm/pen.c) | matched | `crates/base/src/vterm/pen.rs:256`; new unit test `sgr_truecolor_skips_colour_space_id` |
| 9b7e528 + 5ebcb07 | scrollbind fix and its revert | n/a | net zero |
| 42ae9e4 | version bump | n/a | the version string stays v0.12.5 for now (see below) |

## Not in this change

`:version`/`v:version` and `longVersion` (`crates/core/src/value/abi_types.rs`)
still say `NVIM v0.12.5`. The runtime and the core now both match v0.12.6, so a
version bump is possible. It changes what plugins see from `vim.version()`, so it
is a separate decision.

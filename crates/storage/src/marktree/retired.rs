//! Retired `src/nvim/marktree.c` compatibility module.
//!
//! All 41 former C-wrapper entry points (`c_marktree_*`, `c_mt_*`, `c_intersect_mov_test`,
//! `c_kvi_move`) had no `#[no_mangle]` export and zero callers across the workspace and were
//! pruned. Callers invoke the Rust marktree modules (`iterator`, `mutation`, `inspection`, `abi`)
//! directly.

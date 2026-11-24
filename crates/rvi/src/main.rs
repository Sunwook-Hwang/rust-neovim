//! Standalone pure-Rust `rvi` binary crate.
//!
//! Links `reovim-core` (which provides the `nvim-main` C entry point `main(argc, argv)`)
//! together with only the external and vendored C libraries configured by `build.rs`.
//! Zero Neovim core `.c` files are compiled or linked.
#![no_main]

extern crate reovim_core;

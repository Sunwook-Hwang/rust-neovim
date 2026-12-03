//! Build script for `reovim-base`: emits `utf8proc` two-level Unicode lookup tables.

#[path = "build_codegen/utf8proc.rs"]
mod utf8proc;

use std::{env, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build_codegen/utf8proc.rs");
    println!("cargo:rerun-if-changed=data/utf8proc_2_11_3.bin");

    let out_dir = env::var_os("OUT_DIR").expect("OUT_DIR not set");
    let data_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/utf8proc_2_11_3.bin");
    utf8proc::generate_utf8proc_tables(&data_path, Path::new(&out_dir));
}

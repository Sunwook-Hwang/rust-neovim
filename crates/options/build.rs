#[path = "../core/build_codegen/mod.rs"]
#[allow(dead_code)]
mod build_codegen;

use std::path::PathBuf;
use std::{env, fs};

/// The callbacks that the crates above this one define. `upcall_checks_options.rs` compares the
/// declaration of each with its definition.
const CALLBACKS_ABOVE: [&str; 9] = [
    "did_set_completefunc",
    "did_set_findfunc",
    "did_set_langmap",
    "did_set_omnifunc",
    "did_set_operatorfunc",
    "did_set_quickfixtextfunc",
    "did_set_runtimepackpath",
    "did_set_tagfunc",
    "did_set_thesaurusfunc",
];

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().unwrap().parent().unwrap();
    let native = repo_root.join("spec");
    let options_lua = native.join("options.lua");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = out_dir.join("options_table.rs");

    println!("cargo:rerun-if-changed={}", options_lua.display());
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../base/src/globals_retired.rs");
    println!("cargo:rerun-if-changed=../core/src");
    let src = fs::read_to_string(&options_lua).expect("read options.lua");
    let plat = build_codegen::options::TargetPlatform::from_env_or_host();
    let lib_rs = manifest_dir.join("src/lib.rs");
    let resolver = build_codegen::symbol_resolver::DirectSymbolIndex::scan_with_extra(
        &repo_root.join("crates/core/src"),
        &[lib_rs.as_path()],
    );
    let (code, _ids_code, watched) =
        build_codegen::options::generate_options_from_lua_with_resolver(
            &src, &native, plat, &resolver,
        );
    let declared = code
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub safe fn ")?.split('(').next());
    // Any other callback is in this crate or below, where the generator did not find its type.
    assert!(
        declared.eq(CALLBACKS_ABOVE),
        "a callback has not the type of `DidSetOption`"
    );
    for file in watched {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    fs::write(target, code).expect("write options_table.rs");
}

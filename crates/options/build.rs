#[path = "../core/build_codegen/mod.rs"]
#[allow(dead_code)]
mod build_codegen;

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().unwrap().parent().unwrap();
    let native = repo_root.join("spec");
    let options_lua = native.join("options.lua");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = out_dir.join("options_table.rs");

    if options_lua.is_file() {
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
        for file in watched {
            println!("cargo:rerun-if-changed={}", file.display());
        }
        fs::write(target, code).expect("write options_table.rs");
    } else {
        fs::write(
            target,
            "pub(super) static mut OPTIONS: [VimOption; 0] = [];\n",
        )
        .expect("write options_table.rs");
    }
}

#![allow(dead_code, unexpected_cfgs)]
//! Per-crate build script for `L6 reovim-ui` (`R6`).
//!
//! Generates `api_metadata.bin`, `api_keysets.rs`, `keydict_masks.rs`, and
//! `api_dispatch_wrappers.rs` directly into `reovim-ui`'s `OUT_DIR`.

#[path = "../core/build_codegen/mod.rs"]
mod build_codegen;

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let core_src_dir = manifest_dir.join("../core/src");
    let ui_lib_rs = manifest_dir.join("src/lib.rs");
    let spec_root = manifest_dir.join("../../spec");

    link_unit_tests();

    println!("cargo:rerun-if-changed=build.rs");
    for rel in [
        "../core/build_codegen/mod.rs",
        "../core/build_codegen/api_dispatch.rs",
        "../core/build_codegen/api_metadata.rs",
        "../core/build_codegen/symbol_resolver.rs",
        "../core/src/state.rs",
        "src/lib.rs",
    ] {
        println!("cargo:rerun-if-changed={rel}");
    }

    let api_dir = spec_root.join("api");
    let api_model = if api_dir.is_dir() {
        Some(build_codegen::api_dispatch::load_api_dispatch_from_spec(
            &api_dir,
        ))
    } else {
        None
    };

    let resolver = build_codegen::symbol_resolver::DirectSymbolIndex::scan_with_extra(
        &core_src_dir,
        &[ui_lib_rs.as_path()],
    );

    if let Some(model) = api_model.as_ref() {
        for path in &model.watched_files {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        let (bytes, watched) = build_codegen::api_metadata::generate_api_metadata_from_spec(
            &spec_root,
            &model.exported_functions,
        );
        for path in watched {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        fs::write(out_dir.join("api_metadata.bin"), bytes).expect("write api_metadata.bin");

        let keysets = build_codegen::api_dispatch::render_api_keysets_rs(&model.keysets);
        fs::write(out_dir.join("api_keysets.rs"), keysets).expect("write api_keysets.rs");

        let masks = build_codegen::api_dispatch::render_keydict_masks_rs(&model.keysets);
        fs::write(out_dir.join("keydict_masks.rs"), masks).expect("write keydict_masks.rs");

        let wrappers = build_codegen::api_dispatch::render_api_dispatch_wrappers_rs_with_resolver(
            model, &resolver,
        );
        fs::write(out_dir.join("api_dispatch_wrappers.rs"), wrappers)
            .expect("write api_dispatch_wrappers.rs");
    } else {
        fs::write(out_dir.join("api_metadata.bin"), b"").expect("write empty api_metadata.bin");
        fs::write(out_dir.join("api_keysets.rs"), "").expect("write empty api_keysets.rs");
        fs::write(out_dir.join("keydict_masks.rs"), "").expect("write empty keydict_masks.rs");
        fs::write(
            out_dir.join("api_dispatch_wrappers.rs"),
            "#[unsafe(no_mangle)]\npub static method_handlers: SyncHandlers<0> = SyncHandlers([]);\npub(super) static REOVIM_API_METHOD_POSITIONS: [u8; 1] = [0];\npub(super) static REOVIM_API_METHOD_RANGES: [[[u16; 2]; 128]; 1] = [[[0; 2]; 128]; 1];\n",
        )
        .expect("write stub api_dispatch_wrappers.rs");
    }
}

/// Functions of the layers above this crate whose address is in one of its static tables. The macOS
/// loader wants an address for them when the test binary starts; every other missing function is
/// looked up at its first call.
const TABLE_UPCALLS: [&str; 7] = [
    "did_set_runtimepackpath",
    "ex_doautoall",
    "ex_trust",
    "f_getscriptinfo",
    "f_getstacktrace",
    "reovim_upcall_ev_ac_getnextac",
    "reovim_upcall_rt_getsourceline",
];

/// The unit tests link this crate without the layers above it, libuv and LuaJIT, which only the
/// final binary has. Their symbols stay unresolved, so a test that calls one of them crashes.
/// The arguments are for this crate's own link steps only: they never reach the `rvi` link.
fn link_unit_tests() {
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            println!("cargo:rustc-link-arg=-Wl,-undefined,dynamic_lookup");
            for name in TABLE_UPCALLS {
                println!("cargo:rustc-link-arg=-Wl,-alias,_rust_eh_personality,_{name}");
            }
        }
        Ok("linux") => println!("cargo:rustc-link-arg=-Wl,--unresolved-symbols=ignore-all"),
        _ => {}
    }
}

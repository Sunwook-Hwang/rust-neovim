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
    let upstream_root = manifest_dir.join("../../upstream/neovim");

    println!("cargo:rerun-if-changed=build.rs");
    for rel in [
        "../core/build_codegen/mod.rs",
        "../core/build_codegen/api_dispatch.rs",
        "../core/build_codegen/api_metadata.rs",
        "../core/build_codegen/symbol_resolver.rs",
        "../core/build_codegen/upstream.rs",
        "../core/src/state.rs",
        "src/lib.rs",
    ] {
        println!("cargo:rerun-if-changed={rel}");
    }

    let api_dir = upstream_root.join("src/nvim/api");
    let api_model = if api_dir.is_dir() {
        Some(
            build_codegen::api_dispatch::load_api_dispatch_from_upstream_with_steel(
                &api_dir,
                env::var_os("CARGO_FEATURE_STEEL").is_some(),
            ),
        )
    } else {
        None
    };

    let resolver = build_codegen::symbol_resolver::DirectSymbolIndex::scan_with_extra(
        &core_src_dir,
        &[ui_lib_rs.as_path()],
    );

    if let Some(model) = api_model.as_ref() {
        let (bytes, watched) = build_codegen::api_metadata::generate_api_metadata_from_upstream(
            &upstream_root,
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

#![allow(dead_code, unexpected_cfgs)]
//! Per-crate build script for `L10 reovim-steel` (`R6`).
//!
//! Generates `steel_api_bindings.rs` and computes `REOVIM_STEEL_CACHE_ABI` from
//! `vendor/steel`, `crates/steel/src`, embedded `.scm` files, `Cargo.lock`, and
//! the generated bindings so `reovim-state` no longer rebuilds on Steel edits.

#[path = "../core/build_codegen/mod.rs"]
mod build_codegen;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let core_src_dir = manifest_dir.join("../core/src");
    let steel_src_dir = manifest_dir.join("src");
    let upstream_root = manifest_dir.join("../../upstream/neovim");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../vendor/steel");
    for rel in [
        "../core/build_codegen/mod.rs",
        "../core/build_codegen/api_dispatch.rs",
        "../core/build_codegen/api_steel.rs",
        "../core/build_codegen/steel_overlay.rs",
        "../core/build_codegen/symbol_resolver.rs",
        "../core/build_codegen/upstream.rs",
        "../core/src/state.rs",
    ] {
        println!("cargo:rerun-if-changed={rel}");
    }

    let upstream_api_dir = upstream_root.join("src/nvim/api");
    let api_model = if upstream_api_dir.is_dir() {
        Some(
            build_codegen::api_dispatch::load_api_dispatch_from_upstream_with_steel(
                &upstream_api_dir,
                true,
            ),
        )
    } else {
        None
    };

    let ui_lib_rs = manifest_dir.join("../ui/src/lib.rs");
    let resolver = build_codegen::symbol_resolver::DirectSymbolIndex::scan_with_extra(
        &core_src_dir,
        &[ui_lib_rs.as_path()],
    );
    let code = match api_model.as_ref() {
        Some(model) => {
            build_codegen::api_steel::render_steel_api_bindings_rs_with_resolver(model, &resolver)
        }
        None => "pub(crate) fn build_api_module() -> BuiltInModule { BuiltInModule::new(\"rvim/api\") }\n".to_owned(),
    };
    fs::write(out_dir.join("steel_api_bindings.rs"), code).expect("write steel_api_bindings.rs");

    println!(
        "cargo:rustc-env=REOVIM_STEEL_CACHE_ABI={}",
        steel_cache_abi(&steel_src_dir, &out_dir)
    );

    // Native C library search paths + test-only link flags so `cargo test -p reovim-steel --lib`
    // resolves `reovim-state` FFI symbols without affecting non-test library builds.
    for var in ["PREFIX_PATH", "DEPS_PREFIX", "HOMEBREW_PREFIX"] {
        if let Ok(prefix) = env::var(var) {
            let dir = PathBuf::from(&prefix).join("lib");
            if dir.is_dir() {
                println!("cargo:rustc-link-search=native={}", dir.display());
            }
        }
    }
    for dir in ["/opt/homebrew/lib", "/usr/local/lib"] {
        if Path::new(dir).is_dir() {
            println!("cargo:rustc-link-search=native={dir}");
        }
    }
    println!("cargo:rustc-link-lib=uv");
    println!("cargo:rustc-link-lib=luajit-5.1");
    println!("cargo:rustc-link-lib=tree-sitter");
}

fn steel_cache_abi(src_dir: &Path, out_dir: &Path) -> String {
    use std::hash::Hasher;
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            } else if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let root = src_dir.join("../../..").canonicalize().expect("repo root");
    let mut files = Vec::new();
    walk(&root.join("vendor/steel"), &mut files);
    let mut steel_rs = Vec::new();
    walk(src_dir, &mut steel_rs);
    for path in steel_rs
        .into_iter()
        .filter(|p| p.extension() == Some("rs".as_ref()))
    {
        let text = fs::read_to_string(&path).unwrap_or_default();
        for embedded in text.split("include_str!(\"").skip(1) {
            let rel = embedded.split('"').next().unwrap_or_default();
            if rel.ends_with(".scm") {
                let scm = path.parent().expect("source dir").join(rel);
                println!("cargo:rerun-if-changed={}", scm.display());
                files.push(scm);
            }
        }
        files.push(path);
    }
    files.push(root.join("Cargo.lock"));
    let mut keyed: Vec<(String, PathBuf)> = files
        .into_iter()
        .map(|p| {
            let p = p.canonicalize().unwrap_or(p);
            let rel = p.strip_prefix(&root).unwrap_or(&p).display().to_string();
            (rel, p)
        })
        .collect();
    keyed.push((
        "OUT_DIR/steel_api_bindings.rs".to_owned(),
        out_dir.join("steel_api_bindings.rs"),
    ));
    keyed.sort();
    keyed.dedup_by(|a, b| a.0 == b.0);
    let mut hasher = std::hash::DefaultHasher::new();
    for (rel, path) in &keyed {
        hasher.write(rel.as_bytes());
        hasher.write(&fs::read(path).unwrap_or_default());
    }
    let mut features: Vec<String> = env::vars()
        .map(|(k, _)| k)
        .filter(|k| k.starts_with("CARGO_FEATURE_"))
        .collect();
    features.sort();
    for feat in &features {
        hasher.write(feat.as_bytes());
    }
    format!("{:016x}", hasher.finish())
}

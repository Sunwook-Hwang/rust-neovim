//! Generates `lua_modules.rs` (from `runtime/lua/vim/`) and `lua_api_bindings.rs`
//! (from `spec/api/*`) for `L7 reovim-lua` (`R6`).

#[path = "../core/build_codegen/mod.rs"]
#[allow(dead_code)]
mod build_codegen;

use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn spec_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec")
}

fn native_test_link_search() {
    for prefix in ["PREFIX_PATH", "DEPS_PREFIX", "HOMEBREW_PREFIX"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
    {
        for dir in [prefix.join("lib"), prefix] {
            if dir.is_dir() {
                println!("cargo:rustc-link-search=native={}", dir.display());
            }
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for dir in ["/opt/homebrew/lib", "/usr/local/lib"] {
            if Path::new(dir).is_dir() {
                println!("cargo:rustc-link-search=native={dir}");
            }
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../core/src");
    for sub in [
        "../core/build_codegen/mod.rs",
        "../core/build_codegen/api_dispatch.rs",
        "../core/build_codegen/c_grammar.rs",
        "../core/build_codegen/lua_modules.rs",
        "../core/build_codegen/lua_value.rs",
        "../core/build_codegen/symbol_resolver.rs",
    ] {
        println!("cargo:rerun-if-changed={sub}");
    }
    for var in [
        "REOVIM_LUA_MODULES",
        "REOVIM_COMPILE_LUA",
        "REOVIM_LUAJIT",
        "DEPS_PREFIX",
        "PREFIX_PATH",
        "HOMEBREW_PREFIX",
        "REOVIM_LUA_API_BINDINGS",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    native_test_link_search();

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let state_src = manifest_dir.join("../core/src");
    let ui_lib_rs = manifest_dir.join("../ui/src/lib.rs");
    println!("cargo:rerun-if-changed={}", ui_lib_rs.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest_dir.join("../ui/src/api/vim.rs").display()
    );
    let resolver = build_codegen::symbol_resolver::DirectSymbolIndex::scan_with_extra(
        &state_src,
        &[ui_lib_rs.as_path()],
    );

    // 1. lua_modules.rs
    let runtime_lua_vim = manifest_dir.join("../../runtime/lua/vim");
    let entries = if runtime_lua_vim.is_dir() {
        let (entries, watched) =
            build_codegen::lua_modules::load_builtin_lua_modules(&runtime_lua_vim);
        for path in watched {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        entries
    } else {
        Vec::new()
    };
    build_codegen::lua_modules::write_lua_modules_rs(&out_dir, &entries);

    // 1b. embedded_stdlib.rs (WS-C pre-compiled hot $VIMRUNTIME Lua bytecode)
    let runtime_dir = manifest_dir.join("../../runtime");
    let stdlib_entries = if runtime_dir.is_dir() {
        let (stdlib_entries, stdlib_watched) =
            build_codegen::lua_modules::load_embedded_stdlib_modules(&runtime_dir);
        for path in stdlib_watched {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        stdlib_entries
    } else {
        Vec::new()
    };
    build_codegen::lua_modules::write_embedded_stdlib_rs(&out_dir, &stdlib_entries);

    // 2. lua_api_bindings.rs
    let api_dir = spec_dir().join("api");
    if api_dir.is_dir() {
        let model = build_codegen::api_dispatch::load_api_dispatch_from_spec(&api_dir);
        for path in &model.watched_files {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        let code = build_codegen::api_dispatch::render_lua_api_bindings_rs_with_resolver(
            &model, &resolver,
        );
        fs::write(out_dir.join("lua_api_bindings.rs"), code).expect("write lua_api_bindings.rs");
    } else {
        let stub = "\
#[unsafe(no_mangle)]\n\
pub unsafe extern \"C-unwind\" fn nlua_add_api_functions(_lstate: *mut State) {}\n";
        fs::write(out_dir.join("lua_api_bindings.rs"), stub).expect("write lua_api_bindings.rs");
    }
}

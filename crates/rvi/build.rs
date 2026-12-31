//! Build script for the standalone `rvi` binary crate.
//!
//! Links ONLY the external C libraries (`luajit-5.1`, `uv`,
//! `tree-sitter`, `iconv`, and platform system
//! libs). No Neovim core or vendored `.c` files are compiled or linked.

use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for var in [
        "REOVIM_DEPS_PREFIX",
        "PREFIX_PATH",
        "DEPS_PREFIX",
        "HOMEBREW_PREFIX",
        "REOVIM_PROFILE_SYMBOLS",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    link_external_c_libraries(&target_os);
}

fn collect_lib_search_dirs(target_os: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_prefix = |p: PathBuf| {
        let lib = p.join("lib");
        if lib.is_dir() && !dirs.contains(&lib) {
            dirs.push(lib);
        }
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    };
    for var in ["REOVIM_DEPS_PREFIX", "PREFIX_PATH", "DEPS_PREFIX"] {
        if let Some(prefix) = env::var_os(var) {
            push_prefix(PathBuf::from(prefix));
        }
    }
    if let Some(manifest_dir) = env::var_os("CARGO_MANIFEST_DIR") {
        let bundled = PathBuf::from(manifest_dir).join("../../build/deps/usr");
        if bundled.is_dir() {
            push_prefix(bundled);
        }
    }
    if let Some(prefix) = env::var_os("HOMEBREW_PREFIX") {
        push_prefix(PathBuf::from(prefix));
    }

    let defaults: &[&str] = match target_os {
        "macos" => &["/opt/homebrew/lib", "/usr/local/lib"],
        "linux" => &[
            "/usr/local/lib",
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/usr/lib64",
            "/usr/lib",
        ],
        _ => &["/usr/local/lib", "/usr/lib"],
    };

    for dir in defaults {
        let p = PathBuf::from(dir);
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}

fn find_lib_kind(
    search_dirs: &[PathBuf],
    name: &str,
    prefer_static: bool,
    dylib_ext: &str,
) -> &'static str {
    let static_file = format!("lib{name}.a");
    let dylib_file = format!("lib{name}.{dylib_ext}");

    // Search in directory priority order (PREFIX_PATH / DEPS_PREFIX before
    // system directories) so a bundled archive in an earlier prefix is never
    // shadowed by a system shared library in a later directory.
    // Within a single directory, honor `prefer_static` when both exist.
    for dir in search_dirs {
        let has_static = dir.join(&static_file).is_file();
        let has_dylib = dir.join(&dylib_file).is_file();
        if prefer_static {
            if has_static {
                return "static";
            }
            if has_dylib {
                return "dylib";
            }
        } else {
            if has_dylib {
                return "dylib";
            }
            if has_static {
                return "static";
            }
        }
    }
    "dylib"
}

fn link_external_c_libraries(target_os: &str) {
    let search_dirs = collect_lib_search_dirs(target_os);
    for dir in &search_dirs {
        println!("cargo:rustc-link-search=native={}", dir.display());
    }

    let dylib_ext = if target_os == "macos" { "dylib" } else { "so" };

    // External C libraries matching upstream Neovim's link list (zero Neovim core C).
    // Prefer static archives when both kinds are available.
    let external_libs: &[(&str, bool)] =
        &[("tree-sitter", true), ("luajit-5.1", true), ("uv", true)];

    for &(lib, prefer_static) in external_libs {
        let kind = find_lib_kind(&search_dirs, lib, prefer_static, dylib_ext);
        println!("cargo:rustc-link-lib={kind}={lib}");
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));

    match target_os {
        "macos" => {
            println!("cargo:rustc-link-lib=dylib=iconv");
            println!("cargo:rustc-link-lib=dylib=m");
            println!("cargo:rustc-link-lib=dylib=util");
            println!("cargo:rustc-link-lib=dylib=dl");
            println!("cargo:rustc-link-lib=framework=CoreServices");
            // Only the first copy needs it (`crates/clipboard`); until then it costs no start time.
            println!("cargo:rustc-link-arg=-Wl,-delay_framework,AppKit");
            // Keep all C-named symbols exported for LuaJIT FFI (`ffi.C`) and C plugins,
            // while hiding Rust-mangled (`_R*` / Mach-O `__R*`) symbols so `-dead_strip`
            // can reclaim unused Rust code and shrink __LINKEDIT.
            let macos_unexported = out_dir.join("reovim_unexported_macos.txt");
            std::fs::write(&macos_unexported, "__R*\n_reovim_*\n")
                .expect("failed to write macOS unexported symbol list");
            println!("cargo:rustc-link-arg=-Wl,-export_dynamic");
            println!(
                "cargo:rustc-link-arg=-Wl,-unexported_symbols_list,{}",
                macos_unexported.display()
            );
            println!("cargo:rustc-link-arg=-Wl,-dead_strip");
            // Nested Vim script runs on the main thread's stack, and only 'maxfuncdepth' and the
            // 1000 levels of E1169 end a recursion: reaching them takes more than the default 8 MB.
            println!("cargo:rustc-link-arg=-Wl,-stack_size,0x4000000");
            let keep_local_symbols = env::var("REOVIM_PROFILE_SYMBOLS")
                .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"))
                .unwrap_or(false);
            if !keep_local_symbols {
                println!("cargo:rustc-link-arg=-Wl,-x");
            }
        }
        "linux" => {
            println!("cargo:rustc-link-lib=dylib=m");
            println!("cargo:rustc-link-lib=dylib=util");
            println!("cargo:rustc-link-lib=dylib=dl");
            println!("cargo:rustc-link-lib=dylib=pthread");
            let linux_version_script = out_dir.join("reovim_exports_linux.ver");
            std::fs::write(
                &linux_version_script,
                "{\n  global: *;\n  local: _R*; reovim_*;\n};\n",
            )
            .expect("failed to write Linux version script");
            println!("cargo:rustc-link-arg=-Wl,--export-dynamic");
            println!(
                "cargo:rustc-link-arg=-Wl,--version-script={}",
                linux_version_script.display()
            );
            println!("cargo:rustc-link-arg=-Wl,--gc-sections");
        }
        _ => {
            println!("cargo:rustc-link-lib=dylib=m");
            println!("cargo:rustc-link-lib=dylib=util");
            println!("cargo:rustc-link-lib=dylib=dl");
            println!("cargo:rustc-link-arg=-Wl,--export-dynamic");
        }
    }
}

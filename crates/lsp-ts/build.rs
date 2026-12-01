//! Native library link search paths for `cargo test -p reovim-lsp-ts --lib`.

use std::env;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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
    #[cfg(target_os = "macos")]
    println!("cargo:rustc-link-lib=iconv");
}

//! Build script for the standalone `rvi` binary crate.
//!
//! Discovers and links ONLY:
//! 1. The 25 in-tree vendored C library objects (`vterm`, `termkey`, `xdiff`,
//!    `mpack`, `cjson`) — reusing prebuilt `.c.o` objects from `build/reovim`
//!    when present, or compiling the 25 vendored `.c` files directly via `cc`
//!    when prebuilt objects are absent (never any Neovim core `.c` files).
//! 2. The external C libraries (`luajit-5.1`, `uv`, `luv`, `tree-sitter`,
//!    `unibilium`, `utf8proc`, `lpeg`, `iconv`, and platform system libs).

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

/// Exact allowlist of the 25 vendored C library object files (zero Neovim core `.c` files).
const VENDORED_OBJECTS: &[&str] = &[
    // libtermkey fork (3)
    "tui/termkey/driver-csi.c.o",
    "tui/termkey/driver-ti.c.o",
    "tui/termkey/termkey.c.o",
    // libvterm fork (8)
    "vterm/encoding.c.o",
    "vterm/keyboard.c.o",
    "vterm/mouse.c.o",
    "vterm/parser.c.o",
    "vterm/pen.c.o",
    "vterm/screen.c.o",
    "vterm/state.c.o",
    "vterm/vterm.c.o",
    // lua-cjson (3)
    "__/cjson/fpconv.c.o",
    "__/cjson/lua_cjson.c.o",
    "__/cjson/strbuf.c.o",
    // libmpack + lmpack (5)
    "__/mpack/conv.c.o",
    "__/mpack/lmpack.c.o",
    "__/mpack/mpack_core.c.o",
    "__/mpack/object.c.o",
    "__/mpack/rpc.c.o",
    // git xdiff (6)
    "__/xdiff/xdiffi.c.o",
    "__/xdiff/xemit.c.o",
    "__/xdiff/xhistogram.c.o",
    "__/xdiff/xpatience.c.o",
    "__/xdiff/xprepare.c.o",
    "__/xdiff/xutils.c.o",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for var in [
        "REOVIM_BUILD_DIR",
        "PREFIX_PATH",
        "DEPS_PREFIX",
        "HOMEBREW_PREFIX",
        "CC",
        "AR",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf();
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    link_vendored_c_archive(&repo_root, &out_dir, &target_os);
    link_external_c_libraries(&target_os);
}

fn vendored_source_rel(obj_rel: &str) -> String {
    let no_obj = obj_rel
        .strip_suffix(".o")
        .expect("vendored object entry must end with .o");
    if let Some(stripped) = no_obj.strip_prefix("__/") {
        stripped.to_owned()
    } else {
        format!("nvim/{no_obj}")
    }
}

fn collect_include_dirs(target_os: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for var in ["PREFIX_PATH", "DEPS_PREFIX", "HOMEBREW_PREFIX"] {
        if let Some(prefix) = env::var_os(var) {
            let inc = PathBuf::from(prefix).join("include");
            if inc.is_dir() && !dirs.contains(&inc) {
                dirs.push(inc);
            }
        }
    }
    let defaults: &[&str] = match target_os {
        "macos" => &["/opt/homebrew/include", "/usr/local/include"],
        "linux" => &["/usr/local/include", "/usr/include"],
        _ => &["/usr/local/include", "/usr/include"],
    };
    for dir in defaults {
        let p = PathBuf::from(dir);
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}

fn compile_vendored_c_source(
    cc: &std::ffi::OsStr,
    src_path: &Path,
    obj_path: &Path,
    upstream_src: &Path,
    build_dir: &Path,
    sys_include_dirs: &[PathBuf],
) {
    let mut cmd = Command::new(cc);
    cmd.args([
        "-c",
        "-O2",
        "-DNDEBUG",
        "-std=gnu99",
        "-fsigned-char",
        "-DHAVE_UNIBILIUM",
        "-DREOVIM_RUST_CORE",
        "-DUTF8PROC_STATIC",
        "-D_GNU_SOURCE",
        "-Wno-unused-function",
        "-Wno-unused-parameter",
    ]);

    for inc in [
        build_dir.join("src/nvim/auto"),
        build_dir.join("include"),
        build_dir.join("cmake.config"),
        upstream_src.to_path_buf(),
    ] {
        if inc.is_dir() {
            cmd.arg("-I").arg(&inc);
        }
    }
    for inc in sys_include_dirs {
        let luajit_inc = inc.join("luajit-2.1");
        if luajit_inc.is_dir() {
            cmd.arg("-isystem").arg(&luajit_inc);
        }
        cmd.arg("-isystem").arg(inc);
    }

    cmd.arg(src_path).arg("-o").arg(obj_path);

    let status = cmd.status().unwrap_or_else(|e| {
        panic!(
            "failed to invoke {:?} to compile {}: {e}",
            cc,
            src_path.display()
        )
    });
    assert!(
        status.success(),
        "{:?} failed with status {status} while compiling {}",
        cc,
        src_path.display()
    );
}

fn link_vendored_c_archive(repo_root: &Path, out_dir: &Path, target_os: &str) {
    let build_dir = env::var_os("REOVIM_BUILD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root.join("build/reovim"));
    let obj_root = build_dir.join("src/nvim/CMakeFiles/nvim_bin.dir");
    let upstream_src = repo_root.join("upstream/neovim/src");

    let mut obj_paths = Vec::with_capacity(VENDORED_OBJECTS.len());
    let mut missing: Vec<&str> = Vec::new();
    for &rel in VENDORED_OBJECTS {
        let path = obj_root.join(rel);
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_file() {
            obj_paths.push(path);
        } else {
            missing.push(rel);
        }
    }

    if !missing.is_empty() {
        let can_compile_directly = upstream_src.is_dir()
            && build_dir.join("include").is_dir()
            && build_dir.join("src/nvim/auto").is_dir();
        if !can_compile_directly {
            println!(
                "cargo:warning=rvi: {} vendored C objects not found under {} (run `make build` first to populate vendored C objects)",
                missing.len(),
                obj_root.display()
            );
            return;
        }

        let cc = env::var_os("CC").unwrap_or_else(|| "cc".into());
        let sys_include_dirs = collect_include_dirs(target_os);
        let compile_dir = out_dir.join("vendored_objs");
        std::fs::create_dir_all(&compile_dir).expect("create vendored_objs dir");

        for rel in missing {
            let src_rel = vendored_source_rel(rel);
            let src_path = upstream_src.join(&src_rel);
            println!("cargo:rerun-if-changed={}", src_path.display());
            assert!(
                src_path.is_file(),
                "vendored C source not found: {}",
                src_path.display()
            );
            let flat_obj = rel.replace('/', "_");
            let out_obj = compile_dir.join(flat_obj);
            compile_vendored_c_source(
                &cc,
                &src_path,
                &out_obj,
                &upstream_src,
                &build_dir,
                &sys_include_dirs,
            );
            obj_paths.push(out_obj);
        }
    }

    let archive_path = out_dir.join("librvi_vendored.a");
    let _ = std::fs::remove_file(&archive_path);

    let ar = env::var_os("AR").unwrap_or_else(|| "ar".into());
    let status = Command::new(&ar)
        .arg("rcs")
        .arg(&archive_path)
        .args(&obj_paths)
        .status()
        .unwrap_or_else(|e| {
            panic!(
                "failed to invoke {:?} to archive vendored C objects: {e}",
                ar
            )
        });
    assert!(
        status.success(),
        "{:?} failed with status {status} while archiving {}",
        ar,
        archive_path.display()
    );

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=rvi_vendored");
}

fn collect_lib_search_dirs(target_os: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for var in ["PREFIX_PATH", "DEPS_PREFIX", "HOMEBREW_PREFIX"] {
        if let Some(prefix) = env::var_os(var) {
            let p = PathBuf::from(prefix);
            let lib = p.join("lib");
            if lib.is_dir() && !dirs.contains(&lib) {
                dirs.push(lib);
            }
            if p.is_dir() && !dirs.contains(&p) {
                dirs.push(p);
            }
        }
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

    if prefer_static {
        for dir in search_dirs {
            if dir.join(&static_file).is_file() {
                return "static";
            }
        }
        for dir in search_dirs {
            if dir.join(&dylib_file).is_file() {
                return "dylib";
            }
        }
    } else {
        for dir in search_dirs {
            if dir.join(&dylib_file).is_file() {
                return "dylib";
            }
        }
        for dir in search_dirs {
            if dir.join(&static_file).is_file() {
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
    // Prefer static archives for libraries that Homebrew/system builds ship statically,
    // and dylib for libraries typically shipped dynamically (lpeg, utf8proc).
    let external_libs: &[(&str, bool)] = &[
        ("luv", true),
        ("lpeg", false),
        ("tree-sitter", true),
        ("utf8proc", false),
        ("unibilium", true),
        ("luajit-5.1", true),
        ("uv", true),
    ];

    for &(lib, prefer_static) in external_libs {
        let kind = find_lib_kind(&search_dirs, lib, prefer_static, dylib_ext);
        println!("cargo:rustc-link-lib={kind}={lib}");
    }

    match target_os {
        "macos" => {
            println!("cargo:rustc-link-lib=dylib=iconv");
            println!("cargo:rustc-link-lib=dylib=m");
            println!("cargo:rustc-link-lib=dylib=util");
            println!("cargo:rustc-link-lib=dylib=dl");
            println!("cargo:rustc-link-lib=framework=CoreServices");
            // Export global symbols so LuaJIT FFI (`ffi.C`) and C plugins resolve them,
            // while stripping unreachable code and non-global local symbols.
            println!("cargo:rustc-link-arg=-Wl,-export_dynamic");
            println!("cargo:rustc-link-arg=-Wl,-dead_strip");
            println!("cargo:rustc-link-arg=-Wl,-x");
        }
        "linux" => {
            println!("cargo:rustc-link-lib=dylib=m");
            println!("cargo:rustc-link-lib=dylib=util");
            println!("cargo:rustc-link-lib=dylib=dl");
            println!("cargo:rustc-link-lib=dylib=pthread");
            println!("cargo:rustc-link-arg=-Wl,--export-dynamic");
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

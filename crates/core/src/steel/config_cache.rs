use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, OsStr};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use steel::steel_vm::engine::StartupProgramImage;
use xxhash_rust::xxh3::xxh3_128;

use super::{SteelErr, runtime};

const MAGIC: &[u8] = b"RVISCM6";
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

thread_local! {
    static CONFIG_STARTUP: Cell<bool> = const { Cell::new(false) };
}

pub(crate) struct StartupCacheScope(bool);

impl Drop for StartupCacheScope {
    fn drop(&mut self) {
        CONFIG_STARTUP.set(self.0);
    }
}

pub(crate) fn startup_cache_scope() -> StartupCacheScope {
    StartupCacheScope(CONFIG_STARTUP.replace(true))
}

pub(super) fn should_cache() -> bool {
    CONFIG_STARTUP.get() && !runtime::is_initialized()
}

fn cache_path() -> Option<PathBuf> {
    // SAFETY: Steel startup runs on the main editor thread. The helper returns
    // an owned NUL-terminated path that is freed with xfree.
    let raw = unsafe {
        crate::environment::stdpaths::entry_stdpaths_user_cache_subpath(
            c"steel/init.image".as_ptr().cast(),
        )
    };
    if raw.is_null() {
        return None;
    }
    // SAFETY: raw was null-checked and the path is copied before it is freed.
    let path = unsafe {
        let bytes = CStr::from_ptr(raw.cast()).to_bytes();
        let path = PathBuf::from(OsStr::from_bytes(bytes));
        crate::allocation::xfree(raw.cast());
        path
    };
    Some(path)
}

fn cache_key(path: &Path, source: &str) -> Option<[u8; 16]> {
    let resolved = path.canonicalize().ok()?;
    let mut inputs = Vec::new();
    for item in [
        env!("REOVIM_STEEL_IMAGE_BUILD_ID").as_bytes(),
        path.as_os_str().as_bytes(),
        resolved.as_os_str().as_bytes(),
        source.as_bytes(),
    ] {
        inputs.extend_from_slice(&(item.len() as u64).to_le_bytes());
        inputs.extend_from_slice(item);
    }
    for name in [
        "STEEL_HOME",
        "STEEL_MODULE_INLINE",
        "STEEL_CLOSURE_LIFTING",
        "STEEL_INLINE",
        "STEEL_INLINE_RECURSIVE",
    ] {
        let value = std::env::var_os(name);
        inputs.push(u8::from(value.is_some()));
        let value = value.as_deref().map(OsStrExt::as_bytes).unwrap_or(&[]);
        inputs.extend_from_slice(&(value.len() as u64).to_le_bytes());
        inputs.extend_from_slice(value);
    }
    Some(StartupProgramImage::content_hash(&inputs))
}

fn read_image(path: &Path, key: [u8; 16]) -> Option<StartupProgramImage> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return None;
    }
    let body = bytes.strip_prefix(MAGIC)?.strip_prefix(key.as_slice())?;
    let (expected, payload) = body.split_at_checked(16)?;
    if expected != xxh3_128(payload).to_le_bytes() {
        return None;
    }
    let mut image = StartupProgramImage::from_bytes(payload).ok()?;
    // SAFETY: Startup has initialized runtimepath and this runs on the editor thread.
    let roots = unsafe { crate::runtime::steel_loader::runtimepath_roots() };
    let mut runtime_paths = HashMap::new();
    let mut canonical_paths = HashMap::new();
    let matches = image.dependencies_match(|require| {
        let resolved = runtime_paths
            .entry(require.spec.clone())
            .or_insert_with(|| {
                roots.as_deref().and_then(|roots| {
                    crate::runtime::steel_loader::resolve_module_in_roots(roots, &require.spec)
                })
            });
        let candidate = resolved.clone().or_else(|| {
            let path = Path::new(&require.spec);
            require.requester.parent().map(|parent| parent.join(path))
        })?;
        canonical_paths
            .entry(candidate)
            .or_insert_with_key(|path| path.canonicalize().ok())
            .clone()
    });
    matches.then_some(image)
}

fn write_image(path: &Path, key: [u8; 16], payload: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        file.write_all(MAGIC)?;
        file.write_all(&key)?;
        file.write_all(&xxh3_128(payload).to_le_bytes())?;
        file.write_all(payload)?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Appends the built-in plugin module to the startup compile unit, after the user's forms so
/// their source spans are unchanged. Skipped unless the module 'runtimepath' resolves is the
/// source this binary embeds: a stale runtime directory must not break `init.scm`. Also skipped
/// when `init.scm` does not parse on its own, so an unclosed string, list, or block comment
/// reports the same error it would without the appended forms.
fn with_builtin_plugins(mut source: String) -> String {
    if steel::parser::parser::Parser::parse(&source).is_err() {
        return source;
    }
    // SAFETY: Startup has initialized runtimepath and this runs on the editor thread.
    let roots = unsafe { crate::runtime::steel_loader::runtimepath_roots() };
    let append_if_matching =
        |source: &mut String, module: &str, embedded: &str, entry: &str, register_fn: &str| {
            let found = roots
                .as_deref()
                .and_then(|roots| {
                    crate::runtime::steel_loader::resolve_module_in_roots(roots, module)
                })
                .and_then(|path| fs::read(path).ok())
                .is_some_and(|bytes| bytes == embedded.as_bytes());
            if found {
                source.push_str(&format!(
                    "\n(require \"{module}\")\n(define {entry} {register_fn})\n",
                ));
            }
        };
    append_if_matching(
        &mut source,
        super::BUILTIN_PLUGINS_MODULE,
        super::BUILTIN_PLUGINS_SCM,
        super::BUILTIN_PLUGINS_ENTRY,
        "rvim/builtin-plugins-register!",
    );
    append_if_matching(
        &mut source,
        super::BUILTIN_FTPLUGINS_MODULE,
        super::BUILTIN_FTPLUGINS_SCM,
        super::BUILTIN_FTPLUGINS_ENTRY,
        "rvim/builtin-ftplugins-register!",
    );
    source
}

pub(super) fn eval(path: &Path, source: String) -> Result<(), SteelErr> {
    let source = with_builtin_plugins(source);
    let (Some(cache), Some(key)) = (cache_path(), cache_key(path, &source)) else {
        return runtime::eval(&source, Some(path)).map(drop);
    };
    let image = read_image(&cache, key);
    runtime::with_engine(|engine| {
        runtime::caught("Steel startup evaluation", || {
            if let Some(image) = image {
                crate::startup::trace_steel_startup(c"Steel init image hit");
                return engine.run_startup_program(image).map(drop);
            }
            crate::startup::trace_steel_startup(c"Steel init compile");
            let program = engine.compile_startup_program(source, path.to_path_buf())?;
            let payload = engine.encode_startup_program(&program);
            engine.run_compiled_startup(program)?;
            match payload {
                Ok(payload) if (MAGIC.len() + 32 + payload.len()) as u64 > MAX_IMAGE_BYTES => {
                    trace_cache_skip(format!("image is {} bytes", payload.len()));
                }
                Ok(payload) => {
                    if let Err(err) = write_image(&cache, key, &payload) {
                        trace_cache_skip(err);
                    }
                }
                Err(err) => trace_cache_skip(err),
            }
            Ok(())
        })
    })
}

fn trace_cache_skip(reason: impl std::fmt::Display) {
    if let Ok(message) = CString::new(format!("Steel init image skipped: {reason}")) {
        crate::startup::trace_steel_startup(&message);
    }
}

#[cfg(test)]
mod bytecode_dump_tests {
    use super::*;
    use steel::compiler::modules::SourceModuleResolver;

    struct RootsResolver(Vec<PathBuf>);

    impl SourceModuleResolver for RootsResolver {
        fn resolve(&self, _name: &str) -> Option<String> {
            None
        }

        fn exists(&self, _name: &str) -> bool {
            false
        }

        fn resolve_path(&self, name: &str) -> Option<PathBuf> {
            crate::runtime::steel_loader::resolve_module_in_roots(&self.0, name)
        }
    }

    /// Dump compiled VM instructions for `runtime/scm/rvim/*.scm` and (optionally)
    /// `REOVIM_STEEL_BYTECODE_INIT` (e.g. a user `init.scm` config) to
    /// `REOVIM_STEEL_BYTECODE_OUT`. Used by `tests/steel/compare_bytecode_dumps.py`.
    #[test]
    #[ignore]
    fn dump_steel_bytecode() {
        let out_path = PathBuf::from(
            std::env::var("REOVIM_STEEL_BYTECODE_OUT")
                .expect("REOVIM_STEEL_BYTECODE_OUT must be set"),
        );
        let runtime_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crates dir")
            .parent()
            .expect("repo root")
            .join("runtime");

        let mut dump = String::new();

        if let Ok(init_raw) = std::env::var("REOVIM_STEEL_BYTECODE_INIT") {
            let init_path = PathBuf::from(init_raw);
            let cfg_dir = init_path
                .parent()
                .expect("init.scm parent dir")
                .to_path_buf();
            let mut engine = super::super::snapshot::create_engine().expect("create_engine");
            engine
                .register_source_module_resolver(RootsResolver(vec![cfg_dir, runtime_dir.clone()]));
            let init_src = fs::read_to_string(&init_path).expect("read init.scm");
            let prog = engine
                .compile_startup_program(init_src, init_path.clone())
                .unwrap_or_else(|e| panic!("compile {}: {e}", init_path.display()));
            dump.push_str("=== init.scm ===\n");
            dump.push_str(&prog.debug_bytecode_dump());
        }

        let mut rvim_files: Vec<PathBuf> = fs::read_dir(runtime_dir.join("scm/rvim"))
            .expect("read runtime/scm/rvim")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("scm"))
            .collect();
        rvim_files.sort();

        for file in rvim_files {
            let mut engine = super::super::snapshot::create_engine().expect("create_engine");
            engine.register_source_module_resolver(RootsResolver(vec![runtime_dir.clone()]));
            let src = fs::read_to_string(&file).expect("read runtime scm");
            let prog = engine
                .compile_startup_program(src, file.clone())
                .unwrap_or_else(|e| panic!("compile {}: {e}", file.display()));
            let name = file.file_name().unwrap().to_string_lossy();
            dump.push_str(&format!("=== runtime/scm/rvim/{name} ===\n"));
            dump.push_str(&prog.debug_bytecode_dump());
        }

        fs::write(&out_path, dump).expect("write bytecode dump");
    }
}

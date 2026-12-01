//! Owner A (3면): engine construction (snapshot restore lands in step 3).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::thread::{self, ThreadId};

use steel::SteelErr;
use steel::compiler::modules::SourceModuleResolver;
use steel::steel_vm::builtin::BuiltInModule;
use steel::steel_vm::engine::{CompileWorkerSnapshot, Engine, ModuleResolver};
use steel::steel_vm::primitives::register_builtin_modules;

static EDITOR_THREAD: OnceLock<ThreadId> = OnceLock::new();

pub(super) fn register_editor_thread() {
    EDITOR_THREAD.get_or_init(|| thread::current().id());
}

struct RuntimepathResolver(ThreadId);

impl SourceModuleResolver for RuntimepathResolver {
    fn resolve(&self, _name: &str) -> Option<String> {
        None
    }

    fn exists(&self, _name: &str) -> bool {
        false
    }

    fn resolve_path(&self, name: &str) -> Option<PathBuf> {
        if thread::current().id() != self.0 {
            return None;
        }
        // SAFETY: startup registered the editor thread after initializing its options.
        unsafe { crate::runtime::steel_loader::resolve_rtp_module(name) }
    }

    fn resolves_canonical_paths(&self) -> bool {
        true
    }
}

struct RvimLazyModuleResolver;

impl ModuleResolver for RvimLazyModuleResolver {
    fn resolve(&self, name: &str) -> Option<BuiltInModule> {
        super::api::resolve_lazy_builtin_module(name)
    }

    fn names(&self) -> Vec<String> {
        super::api::LAZY_RVIM_MODULE_NAMES
            .iter()
            .map(|&s| s.to_owned())
            .collect()
    }
}

struct StaticRootsResolver(Arc<Vec<PathBuf>>);

impl SourceModuleResolver for StaticRootsResolver {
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

/// Compile-only worker engine initialized on a background thread from a main-thread
/// [`CompileWorkerSnapshot`]. Never touches C/editor state and never executes bytecode.
pub(super) fn create_compile_worker_engine(
    roots: Arc<Vec<PathBuf>>,
    snap: &CompileWorkerSnapshot,
) -> Engine {
    let mut engine = Engine::new_raw_no_kernel();
    register_builtin_modules(&mut engine, false);
    engine.register_lazy_module_resolver(RvimLazyModuleResolver);
    engine.register_module(super::commands::module());
    engine.register_module(super::commands::lua_override_module());
    engine.register_module(super::schedule::module());
    engine.register_source_module_resolver(StaticRootsResolver(roots));
    engine.restore_compile_state(snap);
    engine
}

/// Base engine: no kernel, Rust primitives. Built identically by the snapshot writer
/// and reader.
pub(crate) fn base_engine() -> Engine {
    let mut engine = Engine::new_raw_no_kernel();
    register_builtin_modules(&mut engine, false);
    engine.register_lazy_module_resolver(RvimLazyModuleResolver);
    engine.register_module(super::commands::module());
    engine.register_module(super::commands::lua_override_module());
    engine.register_module(super::schedule::module());
    if let Some(&thread) = EDITOR_THREAD.get() {
        engine.register_source_module_resolver(RuntimepathResolver(thread));
    }
    engine
}

/// The 26 stdlib builtin modules whose exports `ALL_MODULES` binds into globals
/// both unprefixed and under `#%prim.`. Binding them directly in Rust avoids
/// parsing/expanding/compiling 52 `(require-builtin ...)` forms (~1,400 `define`
/// AST nodes) on every engine startup.
const ALL_MODULE_NAMES: &[&str] = &[
    "steel/hash",
    "steel/sets",
    "steel/lists",
    "steel/strings",
    "steel/symbols",
    "steel/vectors",
    "steel/immutable-vectors",
    "steel/streams",
    "steel/identity",
    "steel/numbers",
    "steel/equality",
    "steel/ord",
    "steel/transducers",
    "steel/io",
    "steel/filesystem",
    "steel/ports",
    "steel/meta",
    "steel/json",
    "steel/constants",
    "steel/syntax",
    "steel/process",
    "steel/core/result",
    "steel/core/option",
    "steel/core/types",
    "steel/threads",
    "steel/bytevectors",
];

/// `rvim.image` names the core `rvim/*` modules relative to `$VIMRUNTIME/scm`, so it loads
/// wherever the runtime is installed. Runs before the image is read or any module compiles.
pub(super) fn set_portable_root() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if let Some(rt) = std::env::var_os("VIMRUNTIME").map(PathBuf::from)
            && rt.is_absolute()
            && let Ok(scm) = rt.join("scm").canonicalize()
        {
            steel::steel_vm::portable::set_portable_root(&scm);
        }
    });
}

/// Ready-to-use engine compiled from source (or restored from `prelude.image`).
pub(crate) fn create_engine() -> Result<Engine, SteelErr> {
    set_portable_root();
    let mut engine = base_engine();
    engine.register_module_exports_bulk(ALL_MODULE_NAMES);
    super::config_cache::eval_prelude(&mut engine)?;
    engine.publish_default_prelude_macros();
    Ok(engine)
}

#[cfg(test)]
#[path = "lazy_module_set_tests.rs"]
mod lazy_module_set_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_rvim_modules_materialize_on_first_require_and_survive_startup_image() {
        let mut engine = create_engine().expect("create_engine");
        assert!(
            !engine.builtin_modules().inner().contains_key("rvim/lpeg"),
            "rvim/lpeg should not be materialized before first require-builtin"
        );
        assert!(
            !engine.builtin_modules().inner().contains_key("rvim/diff"),
            "rvim/diff should not be materialized before first require-builtin"
        );
        assert!(
            !engine.builtin_modules().inner().contains_key("rvim/lsp"),
            "rvim/lsp should not be materialized before first require-builtin"
        );

        let src = "(require-builtin rvim/codecs)\n(base64-encode \"hi\")\n".to_string();
        let path = std::env::temp_dir().join(format!(
            "rvi_m2_lazy_startup_test_{}.scm",
            std::process::id()
        ));
        std::fs::write(&path, &src).expect("write temp scm");
        let compiled = engine
            .compile_startup_program(src, path.clone())
            .expect("compile_startup_program");
        let _ = std::fs::remove_file(&path);
        assert!(
            engine.builtin_modules().inner().contains_key("rvim/codecs"),
            "rvim/codecs should be materialized after require-builtin"
        );
        let (hot_bytes, _cold_bytes) = engine
            .encode_startup_program_split(&compiled)
            .expect("encode_startup_program_split");
        let vals = engine
            .run_compiled_startup(compiled)
            .expect("run_compiled_startup");
        assert_eq!(
            vals.last().map(|v| v.to_string()),
            Some("\"aGk=\"".to_string()),
            "compiled startup result mismatch"
        );

        let image =
            steel::steel_vm::engine::StartupHotImage::from_bytes(&hot_bytes).expect("from_bytes");
        let mut fresh = create_engine().expect("fresh create_engine");
        assert!(
            !fresh.builtin_modules().inner().contains_key("rvim/codecs"),
            "fresh engine should start with rvim/codecs unmaterialized"
        );
        assert!(
            fresh.prepare_startup_hot_image(&image),
            "prepare_startup_hot_image should match"
        );
        let restored = fresh
            .run_prepared_startup_hot_image(image, None)
            .expect("run_prepared_startup_hot_image");
        assert_eq!(
            restored.last().map(|v| v.to_string()),
            Some("\"aGk=\"".to_string()),
            "restored startup image result mismatch"
        );
    }

    #[test]
    fn eval_string_eval_and_eval_file_flush_unloaded_lazy_modules() {
        let mut engine = create_engine().expect("create_engine");
        assert!(
            !engine.builtin_modules().inner().contains_key("rvim/codecs"),
            "rvim/codecs must start unloaded"
        );
        engine
            .compile_and_run_raw_program(
                r#"(eval-string "(require-builtin rvim/codecs) (define *m2-es* (base64-encode \"hi\"))")"#,
            )
            .expect("eval-string with unloaded lazy module");
        assert_eq!(
            engine.extract_value("*m2-es*").unwrap().to_string(),
            "\"aGk=\""
        );

        assert!(
            !engine.builtin_modules().inner().contains_key("rvim/string"),
            "rvim/string must start unloaded"
        );
        engine
            .compile_and_run_raw_program(
                r#"(eval '(begin (require-builtin rvim/string) (define *m2-ev* (lua-sub "abcd" 2 3))))"#,
            )
            .expect("eval with unloaded lazy module");
        assert_eq!(
            engine.extract_value("*m2-ev*").unwrap().to_string(),
            "\"bc\""
        );

        assert!(
            !engine.builtin_modules().inner().contains_key("rvim/diff"),
            "rvim/diff must start unloaded"
        );
        let path =
            std::env::temp_dir().join(format!("rvi_m2_eval_file_lazy_{}.scm", std::process::id()));
        std::fs::write(
            &path,
            "(require-builtin rvim/diff)\n(define *m2-ef* (string? (text-diff \"a\\n\" \"b\\n\" (hash))))\n",
        )
        .expect("write eval-file fixture");
        let eval_file_src = format!("(load {:?})", path.to_string_lossy());
        let res = engine.compile_and_run_raw_program(eval_file_src);
        let _ = std::fs::remove_file(&path);
        res.expect("eval-file with unloaded lazy module");
        assert_eq!(
            engine.extract_value("*m2-ef*").unwrap().to_string(),
            "#true"
        );

        // Every lazy rvim/* module must resolve cleanly via (require-builtin ...).
        for &name in super::super::api::LAZY_RVIM_MODULE_NAMES {
            let expr = format!("(require-builtin {name})");
            engine
                .compile_and_run_raw_program(expr)
                .unwrap_or_else(|e| panic!("lazy require failed for {name}: {e}"));
            assert!(
                engine.builtin_modules().inner().contains_key(name),
                "{name} was not materialized after require-builtin"
            );
        }
    }

    #[test]
    fn drop_compiler_state_preserves_runtime_and_rehydrates_on_compile() {
        let mut engine = create_engine().expect("create_engine");
        engine
            .compile_and_run_raw_program("(define *a4-val* 41)\n(define (a4-inc x) (+ x 1))\n")
            .expect("initial eval");

        // Without a verified cold loader, dropping transient compiler state must preserve
        // live macros/modules while shrinking excess SymbolMap capacity.
        let macros_before = engine.compiler_macro_env_len();
        engine.drop_compiler_state();
        assert_eq!(
            engine.compiler_macro_env_len(),
            macros_before,
            "without a verified cold loader, macro_env must not be dropped"
        );

        // Runtime O(1) global extraction works immediately after drop.
        assert_eq!(engine.extract_value("*a4-val*").unwrap().to_string(), "41");

        // Subsequent compilation evaluates with prelude macros intact.
        engine
            .compile_and_run_raw_program("(define *a4-after* (when #t (a4-inc *a4-val*)))\n")
            .expect("post-drop eval");
        assert_eq!(
            engine.extract_value("*a4-after*").unwrap().to_string(),
            "42"
        );
    }

    #[test]
    fn vm_source_readers_ensure_cold_startup_loaded() {
        let mut engine = create_engine().expect("create_engine");
        let path =
            std::env::temp_dir().join(format!("rvi-a4-origin-test-{}.scm", std::process::id()));
        let src = "(define (a4-inner) (syntax-originating-file (#%syntax/raw 1 #f (current-function-span))))\n(define (a4-origin) (car (list (a4-inner))))\n";
        std::fs::write(&path, src).expect("write temp scm");
        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        let prog = engine
            .compile_startup_program(src.to_owned(), path.clone())
            .expect("compile_startup_program");
        let _ = std::fs::remove_file(&path);
        engine
            .run_compiled_startup_ref(&prog)
            .expect("run_compiled_startup_ref");
        let (_hot, cold) = engine
            .encode_startup_program_hot_and_cold(
                &prog,
                Vec::new(),
                &[],
                None,
                &Default::default(),
                &Default::default(),
            )
            .expect("encode_startup_program_hot_and_cold");
        let cold_bytes = cold.encode_bytes().expect("encode cold");

        // Drop compiler state and arm lazy cold rehydration (just like warm/cold A4).
        let loader: steel::steel_vm::engine::PendingColdLoader = std::sync::Arc::new(move || {
            steel::steel_vm::engine::StartupColdImage::from_bytes(&cold_bytes)
        });
        engine.drop_compiler_state_with_loader(loader);
        assert!(engine.has_pending_cold_startup());

        // Calling a precompiled closure that invokes `syntax-originating-file` must
        // materialize cold sources without going through the compiler.
        let origin = engine
            .call_function_by_name_with_args("a4-origin", vec![])
            .expect("a4-origin call");
        assert!(
            !engine.has_pending_cold_startup(),
            "syntax-originating-file must materialize pending cold sources before reading them"
        );
        assert!(
            origin == steel::SteelVal::StringV(path.to_string_lossy().into_owned().into())
                || origin
                    == steel::SteelVal::StringV(canonical.to_string_lossy().into_owned().into()),
            "syntax-originating-file must restore cold sources before reading them, got {origin:?}"
        );
    }

    #[test]
    fn failing_cold_loader_surfaces_error_instead_of_silent_empty_compile() {
        let mut engine = create_engine().expect("create_engine");
        engine
            .compile_and_run_raw_program("(define *a4-x* 1)\n")
            .expect("initial eval");

        let failing_loader: steel::steel_vm::engine::PendingColdLoader =
            std::sync::Arc::new(|| {
                Err(steel::rerrs::SteelErr::new(
                    steel::rerrs::ErrorKind::Generic,
                    "injected cold restore failure".to_owned(),
                ))
            });
        engine.drop_compiler_state_with_loader(failing_loader);

        let res = engine.compile_and_run_raw_program("(+ *a4-x* 1)");
        assert!(
            res.is_err(),
            "failing cold startup loader must surface a SteelErr instead of compiling with empty state"
        );
        let msg = res.unwrap_err().to_string();
        assert!(
            msg.contains("injected cold restore failure"),
            "expected loader failure reason in error, got: {msg}"
        );

        // Subsequent compile must also keep surfacing the error instead of silently continuing.
        let res2 = engine.compile_and_run_raw_program("(+ *a4-x* 2)");
        assert!(
            res2.is_err(),
            "subsequent compile after failed cold restore must still fail loudly"
        );
    }

    #[test]
    fn bulk_module_export_registration_preserves_exact_symbol_indices() {
        let mut seq = base_engine();
        let mut prefixed = String::with_capacity(64);
        let mut expected_names = Vec::new();
        for &mod_name in ALL_MODULE_NAMES {
            let Some(module) = seq.builtin_modules().get(mod_name) else {
                continue;
            };
            let entries: Vec<(String, steel::SteelVal)> = {
                let map = module.inner_map();
                let mut pairs: Vec<(String, steel::SteelVal)> = map
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect();
                pairs.sort_by(|a, b| a.0.cmp(&b.0));
                pairs
            };
            for (key, val) in &entries {
                seq.register_value(key, val.clone());
                expected_names.push(key.clone());
                prefixed.clear();
                prefixed.push_str("#%prim.");
                prefixed.push_str(key);
                seq.register_value(&prefixed, val.clone());
                expected_names.push(prefixed.clone());
            }
        }

        let mut bulk = base_engine();
        bulk.register_module_exports_bulk(ALL_MODULE_NAMES);

        for name in &expected_names {
            assert!(
                bulk.extract_value(name).is_ok(),
                "bulk registration missing global {name}"
            );
            assert_eq!(
                bulk.global_idx(name),
                seq.global_idx(name),
                "symbol index mismatch for {name}"
            );
        }
    }

    #[test]
    fn prelude_binders_resolve_without_loading_cold_startup_image() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        let mut engine = create_engine().expect("create_engine");
        let cold_loads = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&cold_loads);
        let counting_loader: steel::steel_vm::engine::PendingColdLoader = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Err(steel::rerrs::SteelErr::new(
                steel::rerrs::ErrorKind::Generic,
                "cold loader must not be invoked for prelude binders".to_owned(),
            ))
        });
        engine.drop_compiler_state_with_loader(counting_loader);
        assert!(engine.has_pending_cold_startup());

        let method_binder = engine
            .extract_value(super::super::config_cache::BINDER_METHOD_GLOBAL)
            .expect("rvim/%bind-method must exist in prelude globals");
        let foreign_binder = engine
            .extract_value(super::super::config_cache::BINDER_FOREIGN_GLOBAL)
            .expect("rvim/%foreign-factory must exist in prelude globals");
        assert!(method_binder.is_function());
        assert!(foreign_binder.is_function());
        assert_eq!(
            cold_loads.load(Ordering::SeqCst),
            0,
            "extracting prelude binders must not trigger cold startup restoration"
        );
        assert!(engine.has_pending_cold_startup());
    }
}

//! Owner A (3면): engine construction (snapshot restore lands in step 3).

use std::path::PathBuf;
use std::sync::OnceLock;
use std::thread::{self, ThreadId};

use steel::SteelErr;
use steel::compiler::modules::SourceModuleResolver;
use steel::steel_vm::engine::Engine;
use steel::steel_vm::primitives::{ALL_MODULES, register_builtin_modules};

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
}

/// Base engine: no kernel, Rust primitives. Built identically by the snapshot writer
/// and reader.
pub(crate) fn base_engine() -> Engine {
    let mut engine = Engine::new_raw_no_kernel();
    register_builtin_modules(&mut engine, false);
    super::api::register_builtin_modules(&mut engine);
    engine.register_module(super::commands::module());
    engine.register_module(super::commands::lua_override_module());
    engine.register_module(super::schedule::module());
    if let Some(&thread) = EDITOR_THREAD.get() {
        engine.register_source_module_resolver(RuntimepathResolver(thread));
    }
    engine
}

/// Ready-to-use engine compiled from source.
pub(crate) fn create_engine() -> Result<Engine, SteelErr> {
    let mut engine = base_engine();
    engine.compile_and_run_raw_program(ALL_MODULES)?;
    engine.compile_and_run_raw_program(steel::PRELUDE)?;
    super::api::register_post_prelude_modules(&mut engine)?;
    super::callbacks::install_foreign_factory(&mut engine)?;
    Ok(engine)
}

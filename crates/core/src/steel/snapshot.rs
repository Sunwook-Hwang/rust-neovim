//! Owner A (3면): engine construction (snapshot restore lands in step 3).

use steel::SteelErr;
use steel::steel_vm::engine::Engine;
use steel::steel_vm::primitives::{ALL_MODULES, register_builtin_modules};

/// Base engine: no kernel, Rust primitives. Built identically by the snapshot writer
/// and reader.
pub(crate) fn base_engine() -> Engine {
    let mut engine = Engine::new_raw_no_kernel();
    register_builtin_modules(&mut engine, false);
    engine
}

/// Ready-to-use engine compiled from source.
pub(crate) fn create_engine() -> Result<Engine, SteelErr> {
    let mut engine = base_engine();
    engine.compile_and_run_raw_program(ALL_MODULES)?;
    engine.compile_and_run_raw_program(steel::PRELUDE)?;
    Ok(engine)
}

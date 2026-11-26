//! Native Steel callbacks on the editor's deferred queue.

use steel::steel_vm::builtin::{Arity, BuiltInModule};

use super::{SteelErr, SteelVal, error_text};
use crate::runtime_rs::uv::{self, steel::RootedCallback};

fn schedule(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let [callback] = args else {
        return Err(super::runtime::generic("schedule: expected one argument"));
    };
    let callback = RootedCallback::new(callback)?;
    uv::steel::uv(uv::schedule(move || {
        if let Err(error) = callback.deferred(&[]) {
            crate::script::report_error("Steel schedule callback", &error_text(&error));
        }
    }))?;
    Ok(SteelVal::Void)
}

pub(super) fn module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/schedule-native");
    module.register_native_fn("schedule", schedule, Arity::Exact(1));
    module
}

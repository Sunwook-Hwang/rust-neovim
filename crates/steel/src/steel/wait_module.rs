//! Steel `BuiltInModule` `"rvim/wait"` (relocated from `runtime_rs/wait.rs` in B3b-1).

use steel::rerrs::ErrorKind;
use steel::rvals::SteelVector;
use steel::steel_vm::VmCore;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

use crate::runtime_rs::wait::{WAIT_ERROR, WAIT_INTERRUPTED, WAIT_TIMEOUT, wait_ex};

fn is_callable(v: &SteelVal) -> bool {
    matches!(
        v,
        SteelVal::Closure(_)
            | SteelVal::FuncV(_)
            | SteelVal::MutFunc(_)
            | SteelVal::BuiltIn(_)
            | SteelVal::BoxedFunction(_)
    )
}

fn is_truthy(v: &SteelVal) -> bool {
    !matches!(v, SteelVal::BoolV(false) | SteelVal::Void)
}

/// `(wait-until timeout-ms [predicate [interval-ms [fast-only]]])`
fn steel_wait_until(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some(steel_wait_until_inner(args))
}

fn steel_wait_until_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 4 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "wait-until: expected 1 to 4 arguments (timeout-ms [predicate [interval-ms [fast-only]]])".into(),
        ));
    }
    let timeout_ms: u64 = match args[0] {
        SteelVal::IntV(n) if n >= 0 => n as u64,
        SteelVal::NumV(f) if f >= 0.0 => {
            if f.is_nan() || f > i64::MAX as f64 {
                i64::MAX as u64
            } else {
                f as u64
            }
        }
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "wait-until: timeout must be >= 0".into(),
            ));
        }
    };

    let pred_ref: Option<i32> = match args.get(1) {
        None | Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) => None,
        Some(v) if is_callable(v) => Some(crate::steel::register_ref(v.clone())?),
        Some(_) => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "wait-until: predicate must be callable or #f".into(),
            ));
        }
    };

    let interval_ms: u64 = match args.get(2) {
        None | Some(SteelVal::Void) => 200,
        Some(SteelVal::IntV(n)) if *n >= 0 => *n as u64,
        Some(_) => {
            if let Some(id) = pred_ref {
                crate::steel::free_ref(id);
            }
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "wait-until: interval must be >= 0".into(),
            ));
        }
    };

    let fast_only = matches!(args.get(3), Some(SteelVal::BoolV(true)));
    let mut last_err: Option<String> = None;

    let mut pred = || -> Result<bool, String> {
        let Some(id) = pred_ref else {
            return Ok(false);
        };
        match crate::steel::call_ref(id, &[]) {
            Ok(val) => Ok(is_truthy(&val)),
            Err(e) => {
                let msg = crate::steel::error_text(&e);
                last_err = Some(msg.clone());
                Err(msg)
            }
        }
    };

    let res = wait_ex(timeout_ms, interval_ms, fast_only, &mut pred);
    if let Some(id) = pred_ref {
        crate::steel::free_ref(id);
    }

    match res {
        Ok(true) => Ok(SteelVal::VectorV(SteelVector::from_iter([
            SteelVal::BoolV(true),
        ]))),
        Ok(false) | Err(WAIT_TIMEOUT) => Ok(SteelVal::VectorV(SteelVector::from_iter([
            SteelVal::BoolV(false),
            SteelVal::IntV(WAIT_TIMEOUT as isize),
        ]))),
        Err(WAIT_INTERRUPTED) => Ok(SteelVal::VectorV(SteelVector::from_iter([
            SteelVal::BoolV(false),
            SteelVal::IntV(WAIT_INTERRUPTED as isize),
        ]))),
        Err(WAIT_ERROR) => Err(SteelErr::new(
            ErrorKind::Generic,
            last_err
                .unwrap_or_else(|| "vim.wait: disabled in fast event or predicate failed".into()),
        )),
        Err(code) => Ok(SteelVal::VectorV(SteelVector::from_iter([
            SteelVal::BoolV(false),
            SteelVal::IntV(code as isize),
        ]))),
    }
}

pub(crate) fn build_wait_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/wait");
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "wait-until",
        aliases: &["wait"],
        func: BuiltInFunctionType::Context(steel_wait_until),
        arity: Arity::Range(1, 4),
        doc: None,
        is_const: false,
        signature: None,
    });
    module
}

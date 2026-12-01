//! Steel `BuiltInModule` `"rvim/ui"` (relocated from `runtime_rs/ui.rs` in B3b-2).

use steel::rerrs::ErrorKind;
use steel::steel_vm::VmCore;
use steel::steel_vm::builtin::{Arity, BuiltInFunctionType, BuiltInModule};
use steel::{SteelErr, SteelVal};

use crate::runtime_rs::ui::{
    UiOpenOpts, UiOpenResult, UiSelectOpts, open, select, set_open_handler, set_select_handler,
};
use crate::script::{Object, ScriptFn};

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

fn steel_to_script_fn(v: &SteelVal, label: &str) -> Result<ScriptFn, SteelErr> {
    if !is_callable(v) {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            format!("{label}: expected callable procedure"),
        ));
    }
    let id = crate::steel::register_ref(v.clone())?;
    Ok(ScriptFn::from_steel_ref(id))
}

fn steel_ui_select(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some(steel_ui_select_inner(args))
}

fn steel_ui_select_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 3 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ui-select: expected 3 arguments (items, opts, on-choice)".into(),
        ));
    }
    let items_obj = crate::steel::steel_to_object(&args[0])?;
    let items = match items_obj {
        Object::Array(v) => v,
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "ui-select: first argument (items) must be a list or vector".into(),
            ));
        }
    };
    let opts_obj = crate::steel::steel_to_object(&args[1])?;
    let opts = UiSelectOpts::from_object(&opts_obj);
    let on_choice = steel_to_script_fn(&args[2], "ui-select")?;
    select(items, opts, on_choice).map_err(|e| SteelErr::new(ErrorKind::Generic, e.message))?;
    Ok(SteelVal::Void)
}

fn steel_ui_select_set(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ui-select-set!: expected 1 argument (handler or #f)".into(),
        ));
    }
    match &args[0] {
        SteelVal::BoolV(false) | SteelVal::Void => {
            set_select_handler(None);
            Ok(SteelVal::Void)
        }
        v => {
            let handler = steel_to_script_fn(v, "ui-select-set!")?;
            set_select_handler(Some(handler));
            Ok(SteelVal::Void)
        }
    }
}

fn steel_ui_open(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm_guard = crate::steel::push_vm_core(ctx);
    Some(steel_ui_open_inner(args))
}

fn steel_ui_open_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ui-open: expected 1 or 2 arguments (path [opts])".into(),
        ));
    }
    let SteelVal::StringV(path) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ui-open: first argument (path) must be a string".into(),
        ));
    };
    let opts = if args.len() == 2 {
        UiOpenOpts::from_object(&crate::steel::steel_to_object(&args[1])?)
    } else {
        UiOpenOpts::default()
    };
    match open(path.as_str(), opts) {
        Ok(UiOpenResult::Spawned { pid, .. }) => Ok(SteelVal::IntV(pid as isize)),
        Ok(UiOpenResult::Override(obj)) => crate::steel::object_to_steel(&obj),
        Err(msg) => Err(SteelErr::new(ErrorKind::Generic, msg)),
    }
}

fn steel_ui_open_set(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "ui-open-set!: expected 1 argument (handler or #f)".into(),
        ));
    }
    match &args[0] {
        SteelVal::BoolV(false) | SteelVal::Void => {
            set_open_handler(None);
            Ok(SteelVal::Void)
        }
        v => {
            let handler = steel_to_script_fn(v, "ui-open-set!")?;
            set_open_handler(Some(handler));
            Ok(SteelVal::Void)
        }
    }
}

pub(crate) fn build_ui_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/ui");
    crate::steel::api::register_native_rows(
        &mut module,
        &[
            (
                "ui-select",
                &["ui/select"],
                BuiltInFunctionType::Context(steel_ui_select),
                Arity::Exact(3),
            ),
            (
                "ui-select-set!",
                &["ui/set-select-handler!"],
                BuiltInFunctionType::Reference(steel_ui_select_set),
                Arity::Exact(1),
            ),
            (
                "ui-open",
                &["ui/open"],
                BuiltInFunctionType::Context(steel_ui_open),
                Arity::Range(1, 2),
            ),
            (
                "ui-open-set!",
                &["ui/set-open-handler!"],
                BuiltInFunctionType::Reference(steel_ui_open_set),
                Arity::Exact(1),
            ),
        ],
    );
    module
}

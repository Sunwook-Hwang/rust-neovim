//! Regression coverage for contextual builtins invoked by Steel bytecode.

#![cfg(feature = "steel")]

use steel::rerrs::{ErrorKind, SteelErr};
use steel::rvals::{Result, SteelVal};
use steel::steel_vm::{VmCore, engine::Engine};

fn capture_arguments(_vm: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    Some(Ok(SteelVal::ListV(args.to_vec().into())))
}

#[test]
fn contextual_builtin_receives_arguments_in_order() {
    let mut engine = Engine::new_base();
    engine.register_value("capture-arguments", SteelVal::BuiltIn(capture_arguments));

    let results = engine
        .compile_and_run_raw_program(
            "
            (capture-arguments)
            (capture-arguments 11)
            (capture-arguments 11 22)
            (capture-arguments 11 22 33)
            (capture-arguments 11 22 33 44 55 66)
            ",
        )
        .unwrap();
    let expected: &[&[isize]] = &[
        &[],
        &[11],
        &[11, 22],
        &[11, 22, 33],
        &[11, 22, 33, 44, 55, 66],
    ];
    assert_eq!(results.len(), expected.len());
    for (result, expected) in results.iter().zip(expected) {
        let values: Vec<_> = expected.iter().copied().map(SteelVal::IntV).collect();
        assert_eq!(*result, SteelVal::ListV(values.into()));
    }
}

#[test]
fn contextual_builtin_can_reenter_with_arguments() {
    fn call_from_host(vm: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
        let [callee, arg] = args else {
            panic!("expected a callee and one argument");
        };
        Some(vm.call_function_reentrant(callee, vec![arg.clone()]))
    }

    let mut engine = Engine::new_base();
    engine.register_value("call-from-host", SteelVal::BuiltIn(call_from_host));

    let result = engine
        .compile_and_run_raw_program("(+ 100 (call-from-host (lambda (x) (+ x 2)) 40))")
        .unwrap();
    assert_eq!(result, [SteelVal::IntV(142)]);
}

#[test]
fn contextual_builtin_error_retains_kind_and_gets_source_span() {
    fn reject_arguments(_vm: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
        Some(Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            format!("host builtin rejected {} arguments", args.len()),
        )))
    }

    let mut engine = Engine::new_base();
    engine.register_value("reject-arguments", SteelVal::BuiltIn(reject_arguments));
    engine.register_value("capture-arguments", SteelVal::BuiltIn(capture_arguments));

    let err = engine
        .compile_and_run_raw_program("(+ 10 (reject-arguments 20 30))")
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::ArityMismatch);
    assert!(
        err.to_string()
            .contains("host builtin rejected 2 arguments"),
        "{err}"
    );
    let span = err.span().expect("the VM should attach a source span");
    assert!(span.start() < span.end(), "{span:?}");

    let result = engine
        .compile_and_run_raw_program("(capture-arguments 42)")
        .unwrap();
    assert_eq!(result, [steel::list!(SteelVal::IntV(42))]);
}

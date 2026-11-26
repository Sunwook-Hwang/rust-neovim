//! Owner A (3면): Steel callbacks behind editor slots (`Callback` kind 4, keymap and
//! user-command script refs, schedule, defer, on_key) and the `Object` boundary used
//! by `ScriptFn`.

use core::cell::Cell;

use steel::gc::{Gc, ShareableMut};
use steel::rvals::{AsRefSteelVal, Custom, IntoSteelVal, SteelHashMap, SteelVector};
use steel::steel_vm::{VmCore, engine::Engine};
use steel::{HashMap, SteelErr, SteelVal};

use crate::decoration::ApiDict;
use crate::script::{Object, ScriptError, ScriptFn};

use super::runtime::generic;

type AutocmdMapTemplate = ([SteelVal; 7], HashMap<SteelVal, SteelVal>);

thread_local! {
    static FOREIGN_FACTORY: Cell<Option<i32>> = const { Cell::new(None) };
    static AUTOCMD_MAP_TEMPLATE: AutocmdMapTemplate = (
        ["id", "event", "file", "match", "buf", "data", "group"].map(|key| SteelVal::StringV(key.into())),
        HashMap::new(),
    );
}

#[derive(Clone, Debug)]
struct ForeignCallback {
    callback: ScriptFn,
    wrapper: Cell<Option<usize>>,
}
impl Custom for ForeignCallback {}

pub(super) fn install_foreign_factory(engine: &mut Engine) -> Result<(), SteelErr> {
    let mut values = engine.compile_and_run_raw_program(
        "(lambda (handle invoke) (lambda args (invoke handle args)))",
    )?;
    let factory = values
        .pop()
        .expect("the foreign callback factory is one expression");
    FOREIGN_FACTORY.set(Some(super::register_ref(factory)?));
    Ok(())
}

pub(super) fn clear_foreign_factory() {
    FOREIGN_FACTORY.set(None);
}

fn wrap_foreign_callback(callback: &ScriptFn) -> Result<SteelVal, SteelErr> {
    if FOREIGN_FACTORY.get().is_none() {
        super::runtime::with_engine(|_| Ok(()))?;
    }
    let factory = FOREIGN_FACTORY
        .get()
        .expect("engine initialized the callback factory");
    let handle = ForeignCallback {
        callback: callback.clone(),
        wrapper: Cell::new(None),
    }
    .into_steelval()?;
    let wrapper = super::call_ref_vec(
        factory,
        vec![handle.clone(), SteelVal::BuiltIn(invoke_foreign_callback)],
    )?;
    ForeignCallback::as_ref(&handle)?
        .wrapper
        .set(wrapper.as_ptr_usize());
    Ok(wrapper)
}

fn invoke_foreign_callback(
    ctx: &mut VmCore<'_>,
    args: &[SteelVal],
) -> Option<Result<SteelVal, SteelErr>> {
    Some((|| {
        let [handle, SteelVal::ListV(values)] = args else {
            return Err(generic("invalid foreign callback invocation"));
        };
        let callback = ForeignCallback::as_ref(handle)?;
        let _vm = super::push_vm_core(ctx);
        let args = values
            .iter()
            .map(steel_to_object)
            .collect::<Result<Vec<_>, _>>()?;
        let result = callback
            .callback
            .call(&args)
            .map_err(|err| generic(err.message))?;
        object_to_steel(&result)
    })())
}

/// [`Object`] -> Steel. `Dict` becomes a hash map, `Array` a vector, `Nil` void.
pub(crate) fn object_to_steel(o: &Object) -> Result<SteelVal, SteelErr> {
    Ok(match o {
        Object::Nil => SteelVal::Void,
        Object::Bool(b) => SteelVal::BoolV(*b),
        Object::Int(i) => SteelVal::IntV(
            isize::try_from(*i).map_err(|_| generic("integer out of range for Steel"))?,
        ),
        Object::Float(f) => SteelVal::NumV(*f),
        Object::Str(s) => SteelVal::StringV(s.as_str().into()),
        Object::Array(items) => SteelVal::VectorV(SteelVector::from_iter(
            items
                .iter()
                .map(object_to_steel)
                .collect::<Result<Vec<_>, _>>()?,
        )),
        Object::Dict(pairs) => {
            let mut map = HashMap::new();
            for (k, v) in pairs {
                map.insert(SteelVal::StringV(k.as_str().into()), object_to_steel(v)?);
            }
            SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
        }
        Object::Fn(f) => match f.engine() {
            crate::script::ScriptEngine::Steel => {
                super::refs::get(f.id()).ok_or_else(|| generic("stale Steel function reference"))?
            }
            _ => wrap_foreign_callback(f)?,
        },
    })
}

fn original_callback(value: &SteelVal) -> Option<ScriptFn> {
    let SteelVal::Closure(closure) = value else {
        return None;
    };
    let wrapper = value.as_ptr_usize()?;
    closure.captures().iter().find_map(|value| {
        let SteelVal::Custom(handle) = value else {
            return None;
        };
        let handle = handle.read();
        let foreign = handle.as_any_ref().downcast_ref::<ForeignCallback>()?;
        (foreign.wrapper.get() == Some(wrapper)).then(|| foreign.callback.clone())
    })
}

/// Steel -> [`Object`]. Procedures become [`ScriptFn`]s holding a new root.
pub(crate) fn steel_to_object(v: &SteelVal) -> Result<Object, SteelErr> {
    convert_value(v, &mut Vec::new())
}

fn convert_value(v: &SteelVal, vectors: &mut Vec<usize>) -> Result<Object, SteelErr> {
    Ok(match v {
        SteelVal::Void => Object::Nil,
        SteelVal::BoolV(b) => Object::Bool(*b),
        SteelVal::IntV(i) => Object::Int(*i as i64),
        SteelVal::NumV(f) => Object::Float(*f),
        SteelVal::CharV(c) => Object::Str(c.to_string()),
        SteelVal::StringV(s) | SteelVal::SymbolV(s) => Object::Str(s.as_str().to_owned()),
        SteelVal::VectorV(items) => Object::Array(
            items
                .iter()
                .map(|item| convert_value(item, vectors))
                .collect::<Result<_, _>>()?,
        ),
        SteelVal::MutableVector(items) => {
            let identity = items.as_ptr_usize();
            if vectors.contains(&identity) {
                return Err(generic("cannot convert a cyclic Steel vector"));
            }
            vectors.push(identity);
            let result = items.borrow(|items| {
                items
                    .iter()
                    .map(|item| convert_value(item, vectors))
                    .collect::<Result<_, _>>()
            });
            vectors.pop();
            Object::Array(result?)
        }
        SteelVal::ListV(items) => Object::Array(
            items
                .iter()
                .map(|item| convert_value(item, vectors))
                .collect::<Result<_, _>>()?,
        ),
        SteelVal::HashMapV(map) => Object::Dict(
            map.iter()
                .map(|(k, v)| {
                    let key = match k {
                        SteelVal::StringV(s) | SteelVal::SymbolV(s) => s.as_str().to_owned(),
                        SteelVal::IntV(i) => i.to_string(),
                        _ => return Err(generic("dictionary keys must be strings or symbols")),
                    };
                    Ok((key, convert_value(v, vectors)?))
                })
                .collect::<Result<_, _>>()?,
        ),
        f if f.is_function() => Object::Fn(match original_callback(f) {
            Some(callback) => callback,
            None => ScriptFn::from_steel_ref(super::register_ref(f.clone())?),
        }),
        other => {
            return Err(generic(format!(
                "cannot convert {} to an editor value",
                type_name(other)
            )));
        }
    })
}

fn type_name(v: &SteelVal) -> &'static str {
    match v {
        SteelVal::CustomStruct(_) => "struct",
        SteelVal::Custom(_) => "custom value",
        SteelVal::PortV(_) => "port",
        _ => "value",
    }
}

/// # Safety
/// `args` is the live argument dictionary built by the autocmd dispatcher.
pub(crate) unsafe fn call_autocmd_ref(id: i32, args: ApiDict) -> bool {
    let result: Result<bool, SteelErr> = (|| {
        let args = AUTOCMD_MAP_TEMPLATE.with(|(keys, template)| -> Result<SteelVal, SteelErr> {
            let mut map = template.new_from();
            // SAFETY: entries and keys are readable until we invoke the callback.
            for field in unsafe { core::slice::from_raw_parts(args.items, args.size) } {
                // SAFETY: the dispatcher uses static NUL-terminated field names.
                let index = match unsafe { crate::options::bytes(field.key.data) } {
                    b"id" => 0,
                    b"event" => 1,
                    b"file" => 2,
                    b"match" => 3,
                    b"buf" => 4,
                    b"data" => 5,
                    b"group" => 6,
                    _ => unreachable!("unexpected autocmd argument field"),
                };
                // SAFETY: the object is still live. Only data can contain arbitrary
                // editor values, including callbacks owned by another engine.
                let value = unsafe {
                    if index == 5 {
                        object_to_steel(&crate::script::api_object::from_api(&field.value))?
                    } else {
                        super::convert::object_to_steel(&field.value)
                    }
                };
                map.insert(keys[index].clone(), value);
            }
            Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))))
        })?;
        Ok(matches!(
            super::call_ref_vec(id, vec![args])?,
            SteelVal::BoolV(true)
        ))
    })();
    match result {
        Ok(detach) => detach,
        Err(error) => {
            crate::script::report_error("Steel callback", &super::error_text(&error));
            false
        }
    }
}

pub(crate) fn call_ref_discard(id: i32, args: &[Object]) {
    let result = args
        .iter()
        .map(object_to_steel)
        .collect::<Result<Vec<_>, _>>()
        .and_then(|args| super::call_ref_vec(id, args));
    if let Err(error) = result {
        crate::script::report_error("Steel callback", &super::error_text(&error));
    }
}

/// `ScriptFn::call` for the Steel engine.
pub(crate) fn call_ref_object(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    let to_script = |e: SteelErr| ScriptError::new(super::runtime::error_text(&e));
    let args = args
        .iter()
        .map(object_to_steel)
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_script)?;
    let result = super::call_ref_vec(id, args).map_err(to_script)?;
    steel_to_object(&result).map_err(to_script)
}

#[cfg(test)]
mod tests {
    use crate::script::{Object, ScriptError, ScriptFn};

    use super::*;

    #[test]
    fn foreign_callback_retains_its_reference_and_can_reenter_steel() {
        let inner = super::super::eval_str("(lambda (value) (+ value 2))").unwrap();
        let inner = ScriptFn::from_steel_ref(super::super::register_ref(inner).unwrap());
        let native = ScriptFn::from_closure(move |args| inner.call(args));
        let callable = object_to_steel(&Object::Fn(native)).unwrap();
        assert!(matches!(
            steel_to_object(&callable),
            Ok(Object::Fn(f)) if f.engine() == crate::script::ScriptEngine::Native
        ));

        let result = super::super::runtime::call_value(callable.clone(), vec![SteelVal::IntV(40)]);
        assert_eq!(result.unwrap(), SteelVal::IntV(42));
        drop(callable);
        super::super::shutdown();
    }

    #[test]
    fn dropping_a_foreign_callback_releases_its_nested_steel_root() {
        let inner = super::super::eval_str("(lambda () 42)").unwrap();
        let baseline = super::super::live_ref_count();
        let inner = ScriptFn::from_steel_ref(super::super::register_ref(inner).unwrap());
        let native = ScriptFn::from_closure(move |args| inner.call(args));
        let callable = object_to_steel(&Object::Fn(native)).unwrap();
        let reference = super::super::register_ref(callable).unwrap();

        super::super::free_ref(reference);

        assert_eq!(super::super::live_ref_count(), baseline);
        super::super::shutdown();
    }

    #[test]
    fn foreign_callback_errors_return_to_steel() {
        let err = ScriptFn::from_closure(|_| Err(ScriptError::new("failed native callback")));
        let callable = object_to_steel(&Object::Fn(err)).unwrap();
        let result = super::super::runtime::call_value(callable.clone(), vec![]).unwrap_err();
        assert!(result.to_string().contains("failed native callback"));
        assert_eq!(
            super::super::eval_str("(+ 40 2)").unwrap(),
            SteelVal::IntV(42)
        );
        drop(callable);
        super::super::shutdown();
    }
}

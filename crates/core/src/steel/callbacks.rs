//! Owner A (3면): Steel callbacks behind editor slots (`Callback` kind 4, keymap and
//! user-command script refs, schedule, defer, on_key) and the `Object` boundary used
//! by `ScriptFn`.

use steel::gc::Gc;
use steel::rvals::{SteelHashMap, SteelVector};
use steel::{HashMap, SteelErr, SteelVal};

use crate::script::{Object, ScriptError, ScriptFn};

use super::runtime::generic;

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
            _ => {
                return Err(generic(
                    "passing a Lua or native function to Steel is not supported yet",
                ));
            }
        },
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
        f if f.is_function() => {
            Object::Fn(ScriptFn::from_steel_ref(super::register_ref(f.clone())?))
        }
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

/// `ScriptFn::call` for the Steel engine.
pub(crate) fn call_ref_object(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    let to_script = |e: SteelErr| ScriptError::new(super::runtime::error_text(&e));
    let args = args
        .iter()
        .map(object_to_steel)
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_script)?;
    let result = super::call_ref(id, &args).map_err(to_script)?;
    steel_to_object(&result).map_err(to_script)
}

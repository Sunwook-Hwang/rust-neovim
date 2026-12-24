//! Lua objects are rooted by the Lua pattern userdata environment. Rust's
//! shared tree and bytecode reference them weakly, so a capture can refer back
//! to a pattern without creating a cycle across the Lua and Rust heaps.

use std::rc::Rc;

use mlua::{LightUserData, Lua, Table, Value};

use super::stack::Stack;

#[derive(Clone)]
pub(super) enum Constant {
    Immediate(Value),
    /// A string, copied: a Lua reference would take one of the few slots
    /// `mlua` has for them as long as the pattern lives.
    Bytes(Rc<[u8]>),
    Object {
        table: Table,
        key: LightUserData,
    },
    /// In a program: where the pattern's environment has the value.
    Slot(i32),
}

impl Constant {
    pub fn new(table: &Table, value: &Value) -> mlua::Result<Self> {
        match value {
            Value::Function(_)
            | Value::Thread(_)
            | Value::Table(_)
            | Value::UserData(_)
            | Value::LightUserData(_)
            | Value::Other(_) => {
                let key = LightUserData(value.to_pointer().cast_mut());
                table.raw_set(key, value.clone())?;
                Ok(Self::Object {
                    table: table.clone(),
                    key,
                })
            }
            Value::String(text) => Ok(Self::Bytes(Rc::from(&*text.as_bytes()))),
            _ => Ok(Self::Immediate(value.clone())),
        }
    }

    pub fn get(&self, lua: &Lua) -> mlua::Result<Value> {
        match self {
            Self::Immediate(value) => Ok(value.clone()),
            Self::Bytes(text) => Ok(Value::String(lua.create_string(text)?)),
            Self::Object { table, key } => table.raw_get(*key),
            Self::Slot(_) => Ok(Value::Nil),
        }
    }

    /// Puts the value into `environment` at `*slot`, unless it is as quick to
    /// make, and moves `*slot` on.
    pub fn settle(&mut self, lua: &Lua, environment: &Table, slot: &mut i32) -> mlua::Result<()> {
        if matches!(self, Self::Bytes(_) | Self::Object { .. }) {
            environment.raw_set(*slot, self.get(lua)?)?;
            *self = Self::Slot(*slot);
            *slot += 1;
        }
        Ok(())
    }

    /// Pushes the value; objects come from the pattern's environment.
    pub fn push(&self, stack: impl Stack, environment: i32) {
        match self {
            Self::Immediate(Value::Boolean(value)) => stack.push_bool(*value),
            Self::Immediate(Value::Integer(value)) => stack.push_number(*value as f64),
            Self::Immediate(Value::Number(value)) => stack.push_number(*value),
            Self::Immediate(_) => stack.push_nil(),
            Self::Bytes(text) => stack.push_bytes(text),
            Self::Object { key, .. } => stack.raw_get_address(environment, key.0 as usize),
            Self::Slot(slot) => stack.raw_geti(environment, *slot),
        }
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Self::Immediate(Value::Nil))
    }

    pub fn root(&self, environment: &Table) -> mlua::Result<()> {
        if let Self::Object { table, key } = self {
            environment.raw_set(*key, table.raw_get::<Value>(*key)?)?;
        }
        Ok(())
    }
}

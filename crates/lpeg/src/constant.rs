//! Lua objects are rooted by the Lua pattern userdata environment. Rust's
//! shared tree and bytecode reference them weakly, so a capture can refer back
//! to a pattern without creating a cycle across the Lua and Rust heaps.

use mlua::{LightUserData, Table, Value};

#[derive(Clone)]
pub(super) enum Constant {
    Immediate(Value),
    Object { table: Table, key: LightUserData },
}

impl Constant {
    pub fn new(table: &Table, value: &Value) -> mlua::Result<Self> {
        match value {
            Value::Function(_)
            | Value::Thread(_)
            | Value::Table(_)
            | Value::UserData(_)
            | Value::Other(_) => {
                let key = LightUserData(value.to_pointer().cast_mut());
                table.raw_set(key, value.clone())?;
                Ok(Self::Object {
                    table: table.clone(),
                    key,
                })
            }
            _ => Ok(Self::Immediate(value.clone())),
        }
    }

    pub fn get(&self) -> mlua::Result<Value> {
        match self {
            Self::Immediate(value) => Ok(value.clone()),
            Self::Object { table, key } => table.raw_get(*key),
        }
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Self::Immediate(Value::Nil))
    }

    pub fn root(&self, environment: &Table) -> mlua::Result<()> {
        if let Self::Object { key, .. } = self {
            environment.raw_set(*key, self.get()?)?;
        }
        Ok(())
    }
}

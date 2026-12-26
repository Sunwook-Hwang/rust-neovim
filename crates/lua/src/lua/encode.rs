//! Values as Lua values.
use super::*;
use crate::value::expression::evaluator::encode::{self, Fault, Shape, Sink, Written, refuse};
use core::ffi::CStr;

/// Pushes the parts of a value on the stack of Lua. A container that is not done has its table there,
/// with the key of the next value above it.
struct Pusher {
    lua: LuaStack,
    /// Whether an empty dictionary and nil are the special tables for them.
    special: bool,
    /// How many containers are not done.
    open: usize,
}

impl Pusher {
    fn open(&mut self, values: usize, pairs: usize) -> Written {
        let top = self.lua.get_top();
        if !self.lua.check_stack(top + 3) {
            super::converter_retired::reovim_lua_container_stack_error(top + 3);
            return refuse(Fault::Shown);
        }
        self.lua.create_table(values as i32, pairs as i32);
        self.open += 1;
        Ok(())
    }

    fn close(&mut self) {
        self.lua.raw_set(-3);
        self.open -= 1;
    }
}

impl Sink for Pusher {
    const SPECIALS: bool = true;

    fn nil(&mut self) {
        if self.special {
            self.lua.push_nil();
        } else {
            self.lua.push_nil_ref();
        }
    }

    fn boolean(&mut self, value: bool) {
        self.lua.push_bool(value);
    }

    fn number(&mut self, value: i64) {
        self.lua.push_number(value as f64);
    }

    fn unsigned(&mut self, value: u64) {
        self.lua.push_number(value as f64);
    }

    /// nvim gives the negated number as an unsigned one: -5 is 1.8446744073709552e+19 in Lua.
    fn negative(&mut self, magnitude: u64) {
        self.lua.push_number(magnitude.wrapping_neg() as f64);
    }

    fn float(&mut self, value: f64) -> Written {
        self.lua.push_number(value);
        Ok(())
    }

    fn string(&mut self, bytes: &[u8]) -> Written {
        self.lua.push_bytes(bytes);
        Ok(())
    }

    fn text(&mut self, bytes: &[u8]) -> Written {
        self.lua.push_bytes(bytes);
        Ok(())
    }

    fn ext(&mut self, _kind: i8, _bytes: &[u8]) -> Written {
        self.nil();
        Ok(())
    }

    fn blob(&mut self, bytes: &[u8]) {
        self.lua.push_bytes(bytes);
    }

    fn function(&mut self, name: Option<&CStr>, _global: bool) -> Result<bool, Box<Fault>> {
        // SAFETY: the name ends with a NUL; a function that is found is live.
        let function = name.and_then(|name| unsafe {
            userfunc::reovim_user_find_func(name.as_ptr().cast()).as_ref()
        });
        match function.filter(|function| function.flags & 0x800 != 0) {
            Some(function) => self.lua.push_ref(function.lua_ref),
            None => self.nil(),
        }
        Ok(false)
    }

    fn empty_list(&mut self) {
        self.lua.create_table(0, 0);
    }

    fn list(&mut self, len: usize) -> Written {
        self.open(len, 0)?;
        self.lua.push_number(1.0);
        Ok(())
    }

    fn next_value(&mut self) {
        let index = self.lua.to_number(-2);
        self.lua.raw_set(-3);
        self.lua.push_number(index + 1.0);
    }

    fn end_list(&mut self) {
        self.close();
    }

    fn empty_dict(&mut self) {
        if self.special {
            super::push_typed_table(self.lua, 0, 0, DICT_OBJECT);
        } else {
            self.lua.create_table(0, 0);
            self.lua.push_empty_dict_ref();
            self.lua.set_metatable(-2);
        }
    }

    fn dict(&mut self, len: usize) -> Written {
        self.open(0, len)
    }

    fn next_pair(&mut self) {
        self.lua.raw_set(-3);
    }

    fn end_dict(&mut self) {
        self.close();
    }

    /// The table of the container is still on the stack.
    fn inside_itself(&mut self, _shape: Shape, depth: usize) -> Written {
        self.lua.push_value(-((self.open - depth) as i32 * 2));
        Ok(())
    }

    fn unknown(&self) -> Fault {
        Fault::Unknown(c"_typval_encode_lua_convert_one_value()")
    }
}

/// Pushes `value` as a Lua value, with the special tables for nil and an empty dictionary when `flags`
/// has bit 0.
pub(super) fn push_value(lua: LuaStack, value: &Value, flags: i32) -> bool {
    let initial = lua.get_top();
    if !lua.check_stack(initial + 2) {
        super::converter_retired::reovim_lua_stack_error(initial + 4);
        return false;
    }
    let mut pusher = Pusher {
        lua,
        special: flags & 1 != 0,
        open: 0,
    };
    if let Err(failure) = encode::write_value(value, &mut pusher) {
        failure.report(c"");
        return false;
    }
    debug_assert_eq!(lua.get_top(), initial + 1);
    true
}

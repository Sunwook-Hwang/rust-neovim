//! What the editor knows about every builtin function: its name, how many arguments it takes and which
//! function runs it. `build.rs` makes the tables from `spec/eval.lua`.
//!
//! The functions themselves live in many crates; `builtin_functions` of `reovim-core`, which knows
//! every crate, names them for the evaluator.
use core::ffi::CStr;

/// The most arguments that a call takes.
pub const MAX_FUNC_ARGS: u8 = 20;

/// One builtin function.
pub struct Definition {
    pub name: &'static CStr,
    /// The fewest and the most arguments.
    pub min: u8,
    pub max: u8,
    /// The argument, from 1, that a method call gives its base to; 0 when it cannot be a method,
    /// `u8::MAX` for the last argument.
    pub base: u8,
    /// Whether Lua may call it in a fast event.
    pub fast: bool,
    pub function: Function,
}

include!(concat!(env!("OUT_DIR"), "/builtin_definitions.rs"));

/// The place of the builtin function `name` in `DEFINITIONS`.
pub fn find(name: &[u8]) -> Option<usize> {
    let position = usize::from(*POSITIONS.get(name.len())?);
    let letter = usize::from(*name.get(position)?);
    let [low, high] = RANGES[name.len()][letter].map(usize::from);
    (low..high).find(|&place| DEFINITIONS[place].name.to_bytes() == name)
}

#[cfg(test)]
mod tests {
    use super::{DEFINITIONS, find};

    #[test]
    fn every_name_is_found_and_no_other() {
        for (place, definition) in DEFINITIONS.iter().enumerate() {
            let name = definition.name.to_bytes();
            assert_eq!(find(name), Some(place), "{:?}", definition.name);
            assert_eq!(find(&name[..name.len() - 1]).filter(|&p| p == place), None);
            assert_eq!(find(&[name, b"x"].concat()).filter(|&p| p == place), None);
        }
        assert_eq!(find(b""), None);
        assert_eq!(find(&[b'a'; 300]), None);
    }
}

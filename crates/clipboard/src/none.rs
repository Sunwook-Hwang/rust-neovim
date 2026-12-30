//! A system whose clipboard only its terminals know.
use crate::{Clipboard, Look, Selection};

#[derive(Default)]
pub(crate) struct System;

pub(crate) fn there_is_one() -> bool {
    false
}

pub(crate) fn has_fast_look() -> bool {
    false
}

pub(crate) fn try_fast_look() -> Option<Look> {
    None
}

impl Clipboard for System {
    fn write(&mut self, _: Selection, _: &str) -> Result<(), String> {
        Err("this system has none".into())
    }

    fn read(&mut self, _: Selection) -> Result<Option<String>, String> {
        Err("this system has none".into())
    }
}

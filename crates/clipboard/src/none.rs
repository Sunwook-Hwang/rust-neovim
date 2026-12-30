//! A system whose clipboard only its terminals know.
use crate::{Clipboard, Selection};

#[derive(Default)]
pub(crate) struct System;

pub(crate) fn there_is_one() -> bool {
    false
}

impl Clipboard for System {
    fn write(&mut self, _: Selection, _: &str) -> Result<(), String> {
        Err("this system has none".into())
    }

    fn read(&mut self, _: Selection) -> Result<Option<String>, String> {
        Err("this system has none".into())
    }
}

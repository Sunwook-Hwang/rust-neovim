//! For-loop state owns its container and advances list watches before assignment.
use super::lvalue::OwnedValue;
use super::userfunc::OwnedXString;
use super::vars::{LetMode, TargetCount};
use super::*;
use crate::value::list_walk::ListWalk;
use core::ffi::CStr;
use reovim_features::ex_command::ExCommand;
use reovim_features::ex_eval::conditionals::LoopItems;
use reovim_features::safe_facade::TypvalKind;

pub struct ForInfo {
    targets: TargetCount,
    walk: Option<ListWalk>,
    blob_index: i32,
    /// The copy of a Blob that the loop walks.
    blob: OwnedValue,
    string: Option<Vec<u8>>,
    byte_index: usize,
}

impl ForInfo {
    fn new() -> Self {
        Self {
            targets: TargetCount::default(),
            walk: None,
            blob_index: 0,
            blob: OwnedValue::empty(),
            string: None,
            byte_index: 0,
        }
    }
}

pub type IterationHost = u8;

/// Checks whether a Vim `:for` header after the variable list starts with the `in` keyword
/// followed by NUL, space, or tab.
#[inline]
fn has_in_keyword(bytes: &[u8]) -> bool {
    bytes.len() >= 2
        && bytes[0] == b'i'
        && bytes[1] == b'n'
        && matches!(bytes.get(2).copied().unwrap_or(0), 0 | b' ' | b'\t')
}

pub(crate) fn reovim_iteration_eval(
    command: &mut ExCommand<'_>,
    skip: bool,
) -> Option<Box<ForInfo>> {
    let mut fi = Box::new(ForInfo::new());
    let context = &mut EvalArg::for_command(skip);
    let arg = command.arg_cstr();
    let (targets, end) = skip_targets(arg, false)?;
    fi.targets = targets;
    let mut cursor = Cursor::new(arg);
    cursor.advance_white(end);
    if !has_in_keyword(cursor.bytes()) {
        super::retired::hosts::reovim_iteration_diagnostic(0);
        return None;
    }
    cursor.advance_white(2);
    let _skip_guard = EmsgSkipGuard::enter(skip);
    let mut tv_val = userfunc::empty_value();
    let frame = EvaluatorFrame::new();
    let (complete, next) = eval0_of_command(&frame, cursor.rest(), &mut tv_val, Some(context));
    if let Some(next) = next {
        let next = offset_in_argument(command, next);
        command.set_next_in_arg(next);
    }
    if !complete {
        return None;
    }
    if skip {
        return Some(fi);
    }
    let tv_ref = TypvalRef::from_ref(&tv_val);
    match tv_ref.kind() {
        TypvalKind::List => {
            fi.walk = ListWalk::new(OwnedValue::take(&mut tv_val).as_ref());
        }
        TypvalKind::Blob => {
            // SAFETY: both are live values of this function, one the Blob, one empty.
            unsafe {
                if !tv_val.blob_ptr().is_null() {
                    crate::value::reovim_tv_blob_copy(tv_val.blob_ptr(), fi.blob.as_mut());
                }
            }
            safe_tv::clear_val(&mut tv_val);
        }
        TypvalKind::String => {
            let mut owned = Vec::new();
            if let Some(bytes) = tv_ref.as_nonnull_str_bytes() {
                owned.extend_from_slice(bytes);
            }
            owned.push(0);
            fi.string = Some(owned);
            safe_tv::clear_val(&mut tv_val);
        }
        _ => {
            super::retired::hosts::reovim_iteration_diagnostic(1);
            safe_tv::clear_val(&mut tv_val);
        }
    }
    Some(fi)
}

impl LoopItems for ForInfo {
    fn assign_next(&mut self, arg: &CStr) -> bool {
        let mut value = if let Some(walk) = &mut self.walk {
            let Some(value) = walk.step(OwnedValue::copy_of) else {
                return false;
            };
            value
        } else {
            let mut value = OwnedValue::empty();
            if let Some(text) = &self.string {
                let Some(character) = next_character(&text[self.byte_index..]) else {
                    return false;
                };
                self.byte_index += character.len();
                let string = OwnedXString::from_bytes(character).into_raw();
                *value.as_mut() = Value::new(TypedPayload::Text(string));
            } else {
                let index = self.blob_index as usize;
                let byte = safe_tv::with_blob_mut(self.blob.as_ref(), |blob| {
                    safe_tv::blob_bytes_mut(blob).get(index).copied()
                });
                let Some(byte) = byte.flatten() else {
                    return false;
                };
                self.blob_index += 1;
                ValueMut::from_value(value.as_mut()).set_number(i64::from(byte));
            }
            value
        };
        let mode = &LetMode::PLAIN;
        vars::let_vars(
            arg,
            value.as_mut(),
            self.walk.as_ref(),
            false,
            self.targets,
            mode,
        )
    }
}

/// The first character of `text`, with its composing characters; `text` ends with a NUL.
fn next_character(text: &[u8]) -> Option<&[u8]> {
    // SAFETY: `text` is NUL-terminated.
    let len = unsafe { crate::grapheme::reovim_utfc_ptr2len(text.as_ptr()) };
    text.get(..len as usize).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_in_keyword_matches_word_boundary() {
        assert!(has_in_keyword(b"in [1, 2]"));
        assert!(has_in_keyword(b"in\t[1]"));
        assert!(has_in_keyword(b"in"));
        assert!(!has_in_keyword(b"index"));
        assert!(!has_in_keyword(b"i"));
        assert!(!has_in_keyword(b""));
    }
}

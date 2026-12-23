//! For-loop state owns its container and advances list watches before assignment.
use super::lvalue::OwnedValue;
use super::*;
use crate::value::Watch;
use core::ffi::CStr;
use core::ops::DerefMut;
use reovim_features::safe_facade::TypvalKind;

/// Walks a List that scripts may change meanwhile. It keeps the List, which moves the walk on from
/// an item that is removed. The watch is in the List until the walk is dropped: `W` is a `Box` or a
/// borrow of a local variable, so that it stays where it is.
pub(super) struct ListWalk<W: DerefMut<Target = Watch>> {
    list: OwnedValue,
    watch: W,
}

/// A watch that no List has yet.
pub(super) const fn idle_watch() -> Watch {
    Watch {
        item: ptr::null_mut(),
        next: ptr::null_mut(),
    }
}

/// The item that a [`ListWalk`] is at, which a script may remove.
#[derive(Clone, Copy)]
pub struct ListItemRef<'w> {
    list: &'w Value,
    item: *const Value,
}

impl<'w> ListItemRef<'w> {
    /// The value of the item, while the List has it.
    pub(super) fn value(self) -> Option<&'w Value> {
        lvalue::list_value(self.list, self.item)
    }
}

impl<W: DerefMut<Target = Watch>> ListWalk<W> {
    /// Starts at the first item; `None` when `list` is not a List or null.
    pub(super) fn new(list: OwnedValue, mut watch: W) -> Option<Self> {
        let first = list.as_ref().as_list()?.first;
        // SAFETY: the reference in `list` keeps the List until `drop` takes the watch off it.
        unsafe { crate::value::reovim_tv_list_watch_add(list.list_ptr()?, &raw mut *watch) };
        watch.item = first;
        Some(Self { list, watch })
    }

    #[inline]
    fn node(&self) -> Option<&ListItem> {
        // SAFETY: the List never leaves a watch at an item that it removed.
        unsafe { self.watch.item.as_ref() }
    }

    /// A copy of the value of the current item, and the item itself.
    #[inline]
    pub(super) fn current(&self) -> Option<(OwnedValue, ListItemRef<'_>)> {
        let item = &self.node()?.value;
        let list = self.list.as_ref();
        Some((OwnedValue::copy_of(item), ListItemRef { list, item }))
    }

    /// Goes to the next item. When the current one was removed since `before`, which is what
    /// [`Self::position`] gave, the walk is there already.
    pub(super) fn advance_from(&mut self, before: *const ListItem) {
        if let Some(node) = self.node()
            && ptr::eq(node, before)
        {
            self.watch.item = node.next;
        }
    }

    /// What [`Self::current`] gives, going to the next item already.
    #[inline]
    fn step(&mut self) -> Option<(OwnedValue, ListItemRef<'_>)> {
        let node = self.node()?;
        let (value, item, next) = (
            OwnedValue::copy_of(&node.value),
            &raw const node.value,
            node.next,
        );
        self.watch.item = next;
        let list = self.list.as_ref();
        Some((value, ListItemRef { list, item }))
    }

    pub(super) fn position(&self) -> *const ListItem {
        self.watch.item
    }
}

impl<W: DerefMut<Target = Watch>> Drop for ListWalk<W> {
    fn drop(&mut self) {
        if let Some(list) = self.list.list_ptr() {
            // SAFETY: `new` added the watch to this List.
            unsafe { crate::value::reovim_tv_list_watch_remove(list, &raw mut *self.watch) };
        }
    }
}

pub struct ForInfo {
    semicolon: i32,
    count: i32,
    walk: Option<ListWalk<Box<Watch>>>,
    blob_index: i32,
    /// The copy of a Blob that the loop walks.
    blob: OwnedValue,
    string: Option<Vec<u8>>,
    byte_index: usize,
}

impl ForInfo {
    fn new() -> Self {
        Self {
            semicolon: 0,
            count: 0,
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
    arg: &CStr,
    error: &mut bool,
    command: Option<&mut crate::value::abi_types::ExCommand>,
    context: &mut EvalArg,
) -> Box<ForInfo> {
    let mut fi = Box::new(ForInfo::new());
    *error = true;
    let skip = context.flags & 1 == 0;
    let cmd_ptr = command.map_or(ptr::null_mut(), |c| ptr::from_mut(c).cast());
    // SAFETY: `arg`, `error`, `cmd_ptr`, and `context` are valid on the editor main thread; `fi` is heap-pinned in `Box`.
    unsafe {
        let expr = reovim_skip_var_list(
            arg.as_ptr().cast(),
            &raw mut fi.count,
            &raw mut fi.semicolon,
            false,
        );
        if expr.is_null() {
            return fi;
        }
        let expr = crate::text::reovim_text_skipwhite(expr);
        let tail = CStr::from_ptr(expr.cast()).to_bytes();
        if !has_in_keyword(tail) {
            super::retired::hosts::reovim_iteration_diagnostic(0);
            return fi;
        }
        if skip {
            reovim_base::editor_globals::add_emsg_skip(1);
        }
        let expr = crate::text::reovim_text_skipwhite(expr.add(2));
        let mut tv_val = userfunc::empty_value();
        if reovim_eval0(expr, &mut tv_val, cmd_ptr, context) == 1 {
            *error = false;
            if !skip {
                let tv_ref = TypvalRef::from_ref(&tv_val);
                match tv_ref.kind() {
                    TypvalKind::List => {
                        let list = OwnedValue::take(&mut tv_val);
                        fi.walk = ListWalk::new(list, Box::new(idle_watch()));
                    }
                    TypvalKind::Blob => {
                        if !tv_val.data.blob.is_null() {
                            crate::value::reovim_tv_blob_copy(tv_val.data.blob, fi.blob.as_mut());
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
            }
        }
        if skip {
            reovim_base::editor_globals::add_emsg_skip(-1);
        }
        fi
    }
}

pub(crate) fn reovim_iteration_next(fi: &mut ForInfo, arg: &CStr) -> bool {
    let arg_ptr = arg.as_ptr().cast_mut().cast();
    // SAFETY: `fi` is an active `ForInfo` owned by the enclosing `:for` loop and `arg_ptr` is a valid C string.
    unsafe {
        let index = fi.blob_index as usize;
        let byte = safe_tv::with_blob_mut(fi.blob.as_ref(), |blob| {
            safe_tv::blob_bytes_mut(blob).get(index).copied()
        });
        if let Some(byte) = byte {
            let Some(byte) = byte else {
                return false;
            };
            let mut tv = userfunc::empty_value();
            tv.lock = 2;
            ValueMut::from_value(&mut tv).set_number(i64::from(byte));
            fi.blob_index += 1;
            return super::retired::hosts::ex_let_vars(
                arg_ptr,
                &mut tv,
                1,
                fi.semicolon,
                fi.count,
                0,
                ptr::null_mut(),
            ) == 1;
        }
        if let Some(ref owned) = fi.string {
            if fi.byte_index >= owned.len() {
                return false;
            }
            let start = owned.as_ptr().add(fi.byte_index);
            let len = crate::grapheme::reovim_utfc_ptr2len(
                start,
                super::retired::hosts::utf_composinglike,
            ) as usize;
            if len == 0 {
                return false;
            }
            let mut stack_buf = [0u8; 64];
            let mut heap_buf = Vec::new();
            let ptr = if len < stack_buf.len() {
                stack_buf[..len].copy_from_slice(&owned[fi.byte_index..fi.byte_index + len]);
                stack_buf[len] = 0;
                stack_buf.as_mut_ptr()
            } else {
                heap_buf.reserve(len + 1);
                heap_buf.extend_from_slice(&owned[fi.byte_index..fi.byte_index + len]);
                heap_buf.push(0);
                heap_buf.as_mut_ptr()
            };
            let mut tv = Value {
                kind: STRING,
                lock: 2,
                data: Payload { string: ptr },
            };
            fi.byte_index += len;
            return super::retired::hosts::ex_let_vars(
                arg_ptr,
                &mut tv,
                1,
                fi.semicolon,
                fi.count,
                0,
                ptr::null_mut(),
            ) == 1;
        }
        let Some((mut value, item)) = fi.walk.as_mut().and_then(ListWalk::step) else {
            return false;
        };
        vars::reovim_vars_let_from(
            arg_ptr,
            value.as_mut_ptr(),
            Some(&item),
            0,
            fi.semicolon,
            fi.count,
            0,
            ptr::null_mut(),
        ) == 1
    }
}

/// Ends the loop, which gives back what it walks.
pub(crate) fn reovim_iteration_free(fi: Option<Box<ForInfo>>) {
    drop(fi);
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

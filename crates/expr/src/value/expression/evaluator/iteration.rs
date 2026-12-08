//! For-loop state owns its container and advances list watches before assignment.
use super::*;
use crate::value::Watch;
use core::ffi::CStr;

pub struct ForInfo {
    semicolon: i32,
    count: i32,
    watch: Watch,
    list: *mut List,
    blob_index: i32,
    blob: *mut Blob,
    string: Option<Vec<u8>>,
    byte_index: usize,
}

impl ForInfo {
    fn new() -> Self {
        Self {
            semicolon: 0,
            count: 0,
            watch: Watch {
                item: ptr::null_mut(),
                next: ptr::null_mut(),
            },
            list: ptr::null_mut(),
            blob_index: 0,
            blob: ptr::null_mut(),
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

/// # Safety
/// Host services and arguments obey the pinned native `:for` loop contract.
pub unsafe extern "C" fn reovim_iteration_eval(
    _host: *const IterationHost,
    arg: *const u8,
    error: *mut bool,
    command: *mut c_void,
    context: *mut EvalArg,
) -> *mut c_void {
    // SAFETY: Caller passes valid `arg`, writable `error`, and live `EvalArg` on the editor thread.
    unsafe {
        let fi = Box::into_raw(Box::new(ForInfo::new()));
        *error = true;
        let skip = (*context).flags & 1 == 0;
        let expr = reovim_skip_var_list(
            arg,
            ptr::addr_of_mut!((*fi).count),
            ptr::addr_of_mut!((*fi).semicolon),
            false,
        );
        if expr.is_null() {
            return fi.cast();
        }
        let expr = crate::text::reovim_text_skipwhite(expr);
        let tail = CStr::from_ptr(expr.cast()).to_bytes();
        if !has_in_keyword(tail) {
            super::retired::hosts::reovim_iteration_diagnostic(0);
            return fi.cast();
        }
        if skip {
            reovim_base::editor_globals::add_emsg_skip(1);
        }
        let expr = crate::text::reovim_text_skipwhite(expr.add(2));
        let mut tv = core::mem::MaybeUninit::<Value>::uninit();
        let tv = tv.as_mut_ptr();
        if reovim_eval0(expr, tv, command, context) == 1 {
            *error = false;
            if !skip {
                match (*tv).kind {
                    LIST => {
                        let list = (*tv).data.list;
                        if list.is_null() {
                            crate::value::typval_retired::entry_tv_clear(tv);
                        } else {
                            (*fi).list = list;
                            crate::value::reovim_tv_list_watch_add(
                                list,
                                ptr::addr_of_mut!((*fi).watch),
                            );
                            (*fi).watch.item = (*list).first;
                        }
                    }
                    BLOB => {
                        if !(*tv).data.blob.is_null() {
                            let mut copy = core::mem::MaybeUninit::<Value>::uninit();
                            crate::value::reovim_tv_blob_copy((*tv).data.blob, copy.as_mut_ptr());
                            (*fi).blob = (*copy.as_ptr()).data.blob;
                        }
                        crate::value::typval_retired::entry_tv_clear(tv);
                    }
                    STRING => {
                        let mut owned = Vec::new();
                        if !(*tv).data.string.is_null() {
                            owned.extend_from_slice(
                                CStr::from_ptr((*tv).data.string.cast()).to_bytes(),
                            );
                        }
                        owned.push(0);
                        (*fi).string = Some(owned);
                        crate::value::typval_retired::entry_tv_clear(tv);
                    }
                    _ => {
                        super::retired::hosts::reovim_iteration_diagnostic(1);
                        crate::value::typval_retired::entry_tv_clear(tv);
                    }
                }
            }
        }
        if skip {
            reovim_base::editor_globals::add_emsg_skip(-1);
        }
        fi.cast()
    }
}

/// # Safety
/// `state` must be a live `ForInfo` returned by `reovim_iteration_eval`, and `arg` a valid target var list.
pub unsafe extern "C" fn reovim_iteration_next(
    _host: *const IterationHost,
    state: *mut c_void,
    arg: *mut u8,
) -> bool {
    // SAFETY: `state` is an active `ForInfo` owned by the enclosing `:for` loop.
    unsafe {
        let fi = &mut *state.cast::<ForInfo>();
        if !fi.blob.is_null() {
            if fi.blob_index >= (*fi.blob).array.len {
                return false;
            }
            let byte = *(*fi.blob)
                .array
                .data
                .cast::<u8>()
                .add(fi.blob_index as usize);
            let mut tv = Value {
                kind: NUMBER,
                lock: 2,
                data: Payload {
                    number: i64::from(byte),
                },
            };
            fi.blob_index += 1;
            return super::retired::hosts::ex_let_vars(
                arg,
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
                arg,
                &mut tv,
                1,
                fi.semicolon,
                fi.count,
                0,
                ptr::null_mut(),
            ) == 1;
        }
        let item = fi.watch.item;
        if item.is_null() {
            return false;
        }
        fi.watch.item = (*item).next;
        super::retired::hosts::ex_let_vars(
            arg,
            ptr::addr_of_mut!((*item).value),
            1,
            fi.semicolon,
            fi.count,
            0,
            ptr::null_mut(),
        ) == 1
    }
}

/// # Safety
/// `state` must be null or a `ForInfo` returned by `reovim_iteration_eval`, freed at most once.
pub unsafe extern "C" fn reovim_iteration_free(_host: *const IterationHost, state: *mut c_void) {
    // SAFETY: Reclaims the `Box<ForInfo>` allocated in `reovim_iteration_eval` after detaching list watch.
    unsafe {
        let fi = state.cast::<ForInfo>();
        if fi.is_null() {
            return;
        }
        if !(*fi).list.is_null() {
            crate::value::reovim_tv_list_watch_remove((*fi).list, ptr::addr_of_mut!((*fi).watch));
            crate::value::reovim_tv_list_unref((*fi).list);
        } else if !(*fi).blob.is_null() {
            crate::value::reovim_tv_blob_unref((*fi).blob);
        }
        drop(Box::from_raw(fi));
    }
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

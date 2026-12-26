//! Recursive value locks share Native depth state across reentrant diagnostics.
use super::*;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicI32, Ordering};
/// Pure Safe Rust lock mutation preserving `VAR_FIXED` (2) immutability.
fn change_lock(value: &mut i32, lock: bool) {
    if *value != 2 {
        *value = i32::from(lock);
    }
}

/// Pure Safe Rust guard checking whether a container's lock may be mutated under `check_refs`.
#[inline]
fn can_mutate_container_lock(refs: i32, check_refs: bool) -> bool {
    !(check_refs && refs > 1)
}

/// Pure Safe Rust check whether `item_lock` should recurse into child elements (`deep < 0 || deep > 1`).
#[inline]
fn should_recurse_lock(deep: i32) -> bool {
    !(0..=1).contains(&deep)
}
/// How deep the lock under way is inside containers.
static DEPTH: AtomicI32 = AtomicI32::new(0);

/// `tv_item_lock()`: locks or unlocks a value, and what is in it `deep` levels down, or all of it when
/// that is negative. With `check_refs`, a container that others refer to as well stays as it is. A value that
/// was never set, as a call with too many arguments leaves it, ends nvim here.
pub fn item_lock(value: &mut Value, deep: i32, lock: bool, check_refs: bool) {
    if DEPTH.load(Ordering::Relaxed) >= 100 {
        crate::message::emsg_cstr(c"E743: Variable nested too deep for (un)lock");
        return;
    }
    if deep == 0 {
        return;
    }
    DEPTH.fetch_add(1, Ordering::Relaxed);
    change_lock(&mut value.lock, lock);
    let inside = deep.wrapping_sub(1);
    if let Some(blob) = value.as_blob_mut() {
        if can_mutate_container_lock(blob.refs, check_refs) {
            change_lock(&mut blob.lock, lock);
        }
    } else if let Some(list) = value.as_list_mut() {
        if can_mutate_container_lock(list.refs, check_refs) {
            change_lock(&mut list.lock, lock);
            let mut at = 0;
            while should_recurse_lock(deep)
                && let Some(value) = list.items.get_mut(at)
            {
                item_lock(value, inside, lock, check_refs);
                at += 1;
            }
        }
    } else if let Some(dict) = value.as_dict_mut() {
        if can_mutate_container_lock(dict.refs, check_refs) {
            change_lock(&mut dict.lock, lock);
            if should_recurse_lock(deep) {
                dict.for_each_item_mut(|item| {
                    item_lock(&mut item.value, inside, lock, check_refs);
                });
            }
        }
    }
    DEPTH.fetch_sub(1, Ordering::Relaxed);
}

/// The text of `value` in the buffer that all calls of a kind share, as `tv_get_string()` and, when
/// `checked`, `tv_get_string_chk()` give it.
fn get_string(value: &Value, checked: bool) -> *const u8 {
    std::thread_local! {
        static BUFFERS: [UnsafeCell<NumberBuffer>; 2] =
            const { [UnsafeCell::new([0; 65]), UnsafeCell::new([0; 65])] };
    }
    let buffer = BUFFERS.with(|buffers| buffers[usize::from(checked)].get());
    // SAFETY: the buffer lives as long as the thread. A text in it is read before the next call.
    let text = value.text(unsafe { &mut *buffer });
    let text = if checked { text } else { text.or(Some(c"")) };
    text.map_or(ptr::null(), |text| text.as_ptr().cast())
}
macro_rules! support{($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Original Native support arguments and host-owned buffers remain valid for this call.
 #[allow(unused_variables)]
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$body}}
};}
support!(reovim_value_bool,(value:*const Value)->i64,{
    (*value).get_number(None)
});
support!(reovim_value_bool_checked,(value:*const Value,error:*mut bool)->i64,{
    (*value).get_number(error.as_mut())
});
support!(reovim_value_number,(value:*const Value)->i64,{
    (*value).get_number(Some(&mut false))
});
support!(reovim_value_get_string,(value:*const Value)->*const u8,{
    value.as_ref().map_or_else(crate::value::host::empty, |v| get_string(v, false))
});
support!(reovim_value_string_checked,(value:*const Value)->*const u8,{
    value.as_ref().map_or(ptr::null(), |v| get_string(v, true))
});
support!(reovim_value_string_buffer_checked,(value:*const Value,buffer:*mut u8)->*const u8,{
    let text = (*value).text(&mut *buffer.cast::<NumberBuffer>());
    text.map_or(ptr::null(), |text| text.as_ptr().cast())
});
support!(reovim_value_string_buffer,(value:*const Value,buffer:*mut u8)->*const u8,{
    let text = (*value).text(&mut *buffer.cast::<NumberBuffer>());
    text.unwrap_or_default().as_ptr().cast()
});

pub mod clear;

//! Retired `decoration.c` (REOVIM_RUST_CORE): its C entry points, its globals, the
//! `reovim_decoration_host` / `reovim_decoration_lifecycle_host` tables and the `static`
//! callbacks those tables named now live here. Every scalar is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/deco_retired_decoration_verify.py`).
use crate::decoration::{self, ApiData, ApiDict, ApiObject, ApiPair, ApiString};
use crate::decoration_lifecycle as lifecycle;
use crate::startup::globals_retired;
use core::{
    ffi::c_void,
    mem,
    sync::atomic::{AtomicI32, Ordering},
};
use reovim_base::typed_refs::{LiveBuffer, LiveWindow};

// Globals of the retired file.
/// `static int sign_add_id = 0;`
pub(crate) static SIGN_ADD_ID: AtomicI32 = AtomicI32::new(0);

#[inline]
pub(crate) fn next_sign_add_id() -> i32 {
    SIGN_ADD_ID.fetch_add(1, Ordering::Relaxed)
}

// Values of the C enums the ported callbacks used.
const K_MT_META_SIGN_TEXT: usize = 3;

/// `buf_meta_total(buf, index)`.
fn meta(buffer: LiveBuffer<'_>, index: usize) -> u32 {
    buffer.extmark_meta()[index]
}

// `static` callbacks of the retired file, ported one to one.
pub(crate) fn sign_meta(buffer: LiveBuffer<'_>) -> u32 {
    meta(buffer, K_MT_META_SIGN_TEXT)
}
/// Safe Rust check for whether `namespace` is visible in `window` (`ns_in_win`).
pub fn is_namespace_visible(namespace: u32, window: LiveWindow<'_>) -> bool {
    // SAFETY: `namespace_localscope` and `window.NS_SET` are live `Set(uint32_t)` headers.
    unsafe {
        let has = |set: *mut c_void| {
            crate::maps::reovim_set_has(
                set.cast(),
                (&raw const namespace).cast(),
                mem::size_of::<u32>(),
                0,
            )
        };
        !has(globals_retired::namespace_localscope.get().cast())
            || has(window.field_ptr(reovim_state::typed_refs::win::NS_SET))
    }
}
pub(crate) fn has_folding(window: LiveWindow<'_>, line: i32) -> bool {
    crate::fold::closed_fold(window, line).is_some()
}
/// `PUT_C(*dict, key, value)`.
pub(crate) fn put_dict(dict: &mut ApiDict, key: &core::ffi::CStr, value: ApiObject) {
    assert!(dict.size < dict.capacity, "API dict is full");
    // SAFETY: `items` holds `capacity` slots, and the one at `size` is within them.
    unsafe {
        let slot = dict.items.add(dict.size);
        dict.size += 1;
        slot.write(ApiPair {
            key: ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.count_bytes(),
            },
            value,
        });
    }
}
/// `CSTR_TO_ARENA_OBJ(arena, text)`.
pub unsafe extern "C" fn arena_text(arena: *mut c_void, text: *const u8) -> ApiObject {
    // SAFETY: Caller passes null or a live NUL-terminated C string in `text`.
    let text_cstr = (!text.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(text.cast()) });
    // SAFETY: Caller passes a live `Arena` pointer.
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: crate::script::api_build::arena_bytes(
                    arena.cast::<crate::allocation::Arena>().as_mut(),
                    text_cstr.map_or(&[], core::ffi::CStr::to_bytes),
                ),
            },
        }
    }
}

// C entry points of the retired `decoration.c`.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `decoration.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("decor_conceal_line",decor_conceal_line,(wp:*mut c_void,row:i32,check_cursor:bool)->bool,decoration::reovim_decor_conceal_line(LiveWindow::from_raw(wp).expect("live window"),row,check_cursor));
entry!("win_lines_concealed",win_lines_concealed,(wp:*mut c_void)->bool,lifecycle::lines_concealed(LiveWindow::from_raw(wp).expect("live window")));

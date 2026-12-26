//! Retired `decoration.c` (REOVIM_RUST_CORE): its C entry points, its globals, the
//! `reovim_decoration_host` / `reovim_decoration_lifecycle_host` tables and the `static`
//! callbacks those tables named now live here. Every scalar is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/deco_retired_decoration_verify.py`).
use crate::allocation::xrealloc;
use crate::decoration::{
    self, ApiData, ApiDict, ApiObject, ApiPair, ApiString, DecorRange, DecorState,
    InlineDecoration, InlineHighlight, MarkPos, NativeVec, RangeSlot, SignHighlight, SignTextAttrs,
    VirtChunk, VirtLine, VirtText,
};
use crate::decoration_lifecycle as lifecycle;
use crate::startup::globals_retired;
use core::{
    ffi::c_void,
    mem, ptr,
    sync::atomic::{AtomicI32, AtomicPtr, AtomicU32, Ordering},
};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow};

// Globals of the retired file.
const INVALID_DECOR: u32 = u32::MAX;
/// `uint32_t decor_freelist = UINT32_MAX;`
static DECOR_FREELIST: AtomicU32 = AtomicU32::new(INVALID_DECOR);
/// `DecorVirtText *to_free_virt = NULL;`
static TO_FREE_VIRT: AtomicPtr<VirtText> = AtomicPtr::new(ptr::null_mut());
/// `uint32_t to_free_sh = UINT32_MAX;`
static TO_FREE_SH: AtomicU32 = AtomicU32::new(INVALID_DECOR);
/// `static int sign_add_id = 0;`
pub(crate) static SIGN_ADD_ID: AtomicI32 = AtomicI32::new(0);

#[inline]
pub(crate) fn freelist_head() -> u32 {
    DECOR_FREELIST.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_freelist_head(index: u32) {
    DECOR_FREELIST.store(index, Ordering::Relaxed);
}

#[inline]
pub(crate) fn pending_virt_head() -> *mut VirtText {
    TO_FREE_VIRT.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_pending_virt_head(ptr: *mut VirtText) {
    TO_FREE_VIRT.store(ptr, Ordering::Relaxed);
}

#[inline]
pub(crate) fn take_pending_virt() -> *mut VirtText {
    TO_FREE_VIRT.swap(ptr::null_mut(), Ordering::Relaxed)
}

#[inline]
pub(crate) fn pending_sign_head() -> u32 {
    TO_FREE_SH.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_pending_sign_head(index: u32) {
    TO_FREE_SH.store(index, Ordering::Relaxed);
}

#[inline]
pub(crate) fn take_pending_sign() -> u32 {
    TO_FREE_SH.swap(INVALID_DECOR, Ordering::Relaxed)
}

#[inline]
pub(crate) fn next_sign_add_id() -> i32 {
    SIGN_ADD_ID.fetch_add(1, Ordering::Relaxed)
}

// Values of the C enums the ported callbacks used.
const K_MT_META_SIGN_TEXT: usize = 3;

/// `kv_push(v, value)`: grow to `capacity ? capacity << 1 : 8` when full and append `value`.
fn push_value<T>(v: &mut NativeVec<T>, value: T) {
    // SAFETY: `v` is an editor-owned `NativeVec` whose `items` buffer is allocated via `xrealloc`.
    unsafe {
        if v.size == v.capacity {
            v.capacity = if v.capacity != 0 { v.capacity << 1 } else { 8 };
            v.items = xrealloc(v.items.cast(), mem::size_of::<T>() * v.capacity).cast();
        }
        let slot = v.items.add(v.size);
        v.size += 1;
        slot.write(value);
    }
}
/// `buf_meta_total(buf, index)`: `b_marktree` is an inline `MarkTree[1]`.
fn meta(buffer: LiveBuffer<'_>, index: usize) -> u32 {
    buffer.read(crate::decoration::BUF_MARKTREE_META)[index]
}

// `static` callbacks of the retired file, ported one to one.
pub(crate) fn push_sign(item: SignHighlight) {
    // SAFETY: `decor_items` is the main-thread `NativeVec<SignHighlight>` global.
    let items = unsafe {
        &mut *globals_retired::decor_items
            .get()
            .cast::<NativeVec<SignHighlight>>()
    };
    push_value(items, item);
}
pub(crate) fn sign_meta(buffer: LiveBuffer<'_>) -> u32 {
    meta(buffer, K_MT_META_SIGN_TEXT)
}
pub(crate) fn push_range_slot(state: &mut DecorState, range: DecorRange) {
    push_value(&mut state.slots, RangeSlot::Range(range));
}
pub(crate) fn push_range_index(state: &mut DecorState) {
    push_value(&mut state.indices, 0);
}
pub(crate) fn meta_total(buffer: LiveBuffer<'_>, index: usize) -> u32 {
    meta(buffer, index)
}
/// Safe Rust check for whether `namespace` is visible in `window` (`ns_in_win`).
pub(crate) fn is_namespace_visible(namespace: u32, window: LiveWindow<'_>) -> bool {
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
/// `ns_in_win` (static inline in `api/extmark.h`).
pub unsafe extern "C" fn visible_namespace(namespace: u32, window: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `win_T` pointer.
    let Some(win) = (unsafe { LiveWindow::from_raw(window) }) else {
        return false;
    };
    is_namespace_visible(namespace, win)
}
pub(crate) fn has_folding(window: LiveWindow<'_>, line: i32) -> bool {
    crate::fold::closed_fold(window, line).is_some()
}
/// `kv_splice(*destination, lines)`.
pub(crate) fn splice_lines(destination: &mut NativeVec<VirtLine>, lines: NativeVec<VirtLine>) {
    let len = lines.size;
    if len == 0 {
        return;
    }
    // SAFETY: `destination` and `lines` are live `NativeVec<VirtLine>` buffers on the main thread.
    unsafe {
        if destination.capacity < destination.size + len {
            destination.capacity = (destination.size + len).next_power_of_two();
            destination.items = xrealloc(
                destination.items.cast(),
                mem::size_of::<VirtLine>() * destination.capacity,
            )
            .cast();
        }
        core::slice::from_raw_parts_mut(destination.items.add(destination.size), len)
            .copy_from_slice(core::slice::from_raw_parts(lines.items, len));
        destination.size += len;
    }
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
fn cstr_as_string(text: Option<&core::ffi::CStr>) -> ApiString {
    match text {
        None => ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
        Some(cstr) => ApiString {
            data: cstr.as_ptr().cast_mut().cast(),
            size: cstr.count_bytes(),
        },
    }
}

// C entry points of the retired `decoration.c`, calling the Rust kernels directly.
macro_rules! safe_entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 #[unsafe(export_name = $c)] pub extern "C" fn $name($($arg:$ty),*)->$ret{$body}
}}
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `decoration.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("decor_redraw",decor_redraw,(buf:*mut c_void,row1:i32,row2:i32,col1:i32,decor:InlineDecoration),decoration::decor_redraw(LiveBuffer::from_raw(buf).expect("non-null buffer"),row1,row2,col1,decor));
entry!("decor_redraw_sh",decor_redraw_sh,(buf:*mut c_void,row1:i32,row2:i32,sh:SignHighlight),decoration::redraw_sign(&decoration::Decorations,LiveBuffer::from_raw(buf).expect("non-null buffer"),row1,row2,sh));
safe_entry!("decor_put_sh",decor_put_sh,(item:SignHighlight)->u32,decoration::decor_put_sh(item));
safe_entry!("decor_put_vt",decor_put_vt,(vt:VirtText,next:*mut VirtText)->*mut VirtText,lifecycle::put_vt(vt,next));
safe_entry!("decor_sh_from_inline",decor_sh_from_inline,(item: InlineHighlight)->SignHighlight,decoration::reovim_decor_sh_from_inline(item));
entry!("buf_put_decor",buf_put_decor,(buf:*mut c_void,decor:InlineDecoration,row:i32,row2:i32),decoration::buf_put_decor(&mut LiveBufferMut::from_raw(buf).expect("non-null buffer"),decor,row,row2));
entry!("buf_put_decor_sh",buf_put_decor_sh,(buf:*mut c_void,sh:*mut SignHighlight,row1:i32,row2:i32),decoration::put_sign(&decoration::Decorations,&mut LiveBufferMut::from_raw(buf).expect("non-null buffer"),&mut *sh,row1,row2));
entry!("buf_decor_remove",buf_decor_remove,(buf:*mut c_void,row1:i32,row2:i32,col1:i32,decor:InlineDecoration,free:bool),decoration::buf_decor_remove(&mut LiveBufferMut::from_raw(buf).expect("non-null buffer"),row1,row2,col1,decor,free));
entry!("buf_remove_decor_sh",buf_remove_decor_sh,(buf:*mut c_void,row1:i32,row2:i32,sh:*mut SignHighlight),decoration::remove_sign(&decoration::Decorations,&mut LiveBufferMut::from_raw(buf).expect("non-null buffer"),row1,row2,&*sh));
safe_entry!("decor_free",decor_free,(decor:InlineDecoration)->(),decoration::decor_free(decor));
safe_entry!("decor_state_invalidate",decor_state_invalidate,(buf:*mut c_void)->(),lifecycle::reovim_decor_state_invalidate(buf));
safe_entry!("decor_check_to_be_deleted",decor_check_to_be_deleted,()->(),decoration::reovim_decor_check_to_be_deleted());
entry!("decor_state_free",decor_state_free,(state:*mut DecorState),lifecycle::reovim_decor_state_free(&mut *state));
entry!("clear_virttext",clear_virttext,(text:*mut NativeVec<VirtChunk>),decoration::reovim_clear_virttext(text));
entry!("clear_virtlines",clear_virtlines,(lines:*mut NativeVec<VirtLine>),decoration::clear_virtlines(&mut *lines));
safe_entry!(
    "decor_check_invalid_glyphs",
    decor_check_invalid_glyphs,
    () -> (),
    decoration::reovim_decor_check_invalid_glyphs()
);
entry!("next_virt_text_chunk",next_virt_text_chunk,(vt:NativeVec<VirtChunk>,pos:*mut usize,attr:*mut i32)->*mut u8,decoration::next_virt_chunk(&vt,&mut *pos,&mut *attr).map_or(ptr::null_mut(),|text|text.as_ptr().cast_mut().cast()));
entry!("decor_find_virttext",decor_find_virttext,(buf:*mut c_void,row:i32,ns_id:u64)->*mut VirtText,decoration::reovim_decor_find_virttext(buf,row,ns_id));
entry!("decor_redraw_reset",decor_redraw_reset,(wp:*mut c_void,state:*mut DecorState)->bool,decoration::redraw_reset_in(LiveWindow::from_raw(wp).expect("non-null window"),&mut *state));
entry!("decor_virt_pos",decor_virt_pos,(decor:*const DecorRange)->bool,lifecycle::virt_pos(&*decor));
entry!("decor_virt_pos_kind",decor_virt_pos_kind,(decor:*const DecorRange)->i32,lifecycle::virt_pos_kind(&*decor));
entry!("decor_redraw_start",decor_redraw_start,(wp:*mut c_void,top_row:i32,state:*mut DecorState)->bool,decoration::redraw_start(&decoration::Decorations,LiveWindow::from_raw(wp).expect("non-null window"),top_row,&mut *state));
entry!("decor_redraw_line",decor_redraw_line,(wp:*mut c_void,row:i32,state:*mut DecorState),decoration::redraw_line_in(LiveWindow::from_raw(wp).expect("non-null window"),row,&mut *state));
entry!("decor_has_more_decorations",decor_has_more_decorations,(state:*mut DecorState,row:i32)->bool,decoration::has_more_decorations_in(&*state,row));
entry!("decor_range_add_virt",decor_range_add_virt,(state:*mut DecorState,start_row:i32,start_col:i32,end_row:i32,end_col:i32,vt:*mut VirtText,owned:bool),decoration::add_virtual_ptr(&decoration::Decorations,&mut *state,MarkPos{row:start_row,col:start_col},MarkPos{row:end_row,col:end_col},vt,(*vt).priority,(*vt).flags,owned));
entry!("decor_range_add_sh",decor_range_add_sh,(state:*mut DecorState,start_row:i32,start_col:i32,end_row:i32,end_col:i32,sh:*mut SignHighlight,owned:bool,ns:u32,mark_id:u32,subpriority:u16),decoration::add_sign(&decoration::Decorations,&mut *state,MarkPos{row:start_row,col:start_col},MarkPos{row:end_row,col:end_col},&*sh,owned,ns,mark_id,subpriority));
entry!("decor_init_draw_col",decor_init_draw_col,(win_col:i32,hidden:bool,item:*mut DecorRange),decoration::init_range_draw_col(win_col,hidden,&mut *item));
entry!("decor_recheck_draw_col",decor_recheck_draw_col,(win_col:i32,hidden:bool,state:*mut DecorState),decoration::recheck_draw_col_in(&mut *state,win_col,hidden));
entry!("decor_redraw_col_impl",decor_redraw_col_impl,(wp:*mut c_void,col:i32,win_col:i32,hidden:bool,state:*mut DecorState,max_col_last:i32)->i32,decoration::redraw_col(&decoration::Decorations,LiveWindow::from_raw(wp).expect("non-null window"),col,win_col,hidden,&mut *state,max_col_last));
entry!("decor_conceal_line",decor_conceal_line,(wp:*mut c_void,row:i32,check_cursor:bool)->bool,decoration::reovim_decor_conceal_line(LiveWindow::from_raw(wp).expect("live window"),row,check_cursor));
entry!("win_lines_concealed",win_lines_concealed,(wp:*mut c_void)->bool,lifecycle::lines_concealed(LiveWindow::from_raw(wp).expect("live window")));
entry!("sign_item_cmp",sign_item_cmp,(p1:*const c_void,p2:*const c_void)->i32,{
    let a = &*p1.cast::<decoration::SignItem>();
    let b = &*p2.cast::<decoration::SignItem>();
    let (sa, sb) = (&*a.sign, &*b.sign);
    decoration::compare_sign_keys(sa.priority, a.id, sa.sign_add_id, sb.priority, b.id, sb.sign_add_id)
});
entry!("decor_redraw_signs",decor_redraw_signs,(wp:*mut c_void,buf:*mut c_void,row:i32,sattrs:*mut SignTextAttrs,line_id:*mut i32,cul_id:*mut i32,num_id:*mut i32),decoration::reovim_decor_redraw_signs(wp,buf,row,sattrs,line_id,cul_id,num_id));
safe_entry!("decor_find_sign",decor_find_sign,(decor:InlineDecoration)->*mut SignHighlight,decoration::decor_find_sign(decor));
entry!("buf_signcols_count_range",buf_signcols_count_range,(buf:*mut c_void,row1:i32,row2:i32,add:i32,clear:i32),{
    let mut b = LiveBufferMut::from_raw(buf).expect("non-null buffer");
    let recount = match clear {
        -1 => decoration::SignRecount::Enter,
        0 => decoration::SignRecount::Added(add),
        _ => decoration::SignRecount::Leave,
    };
    decoration::buf_signcols_count_range(&mut b, row1, row2, recount);
});
entry!("decor_redraw_end",decor_redraw_end,(state:*mut DecorState),lifecycle::redraw_end(&mut *state));
entry!("decor_redraw_eol",decor_redraw_eol,(wp:*mut c_void,state:*mut DecorState,eol_attr:*mut i32,eol_col:i32)->bool,decoration::redraw_eol_in(LiveWindow::from_raw(wp).expect("non-null window"),&mut *state,&mut *eol_attr,eol_col));
entry!("decor_virt_lines",decor_virt_lines,(wp:*mut c_void,start_row:i32,end_row:i32,num_below:*mut i32,lines:*mut NativeVec<VirtLine>,apply_folds:bool)->i32,decoration::decor_virt_lines(LiveWindow::from_raw(wp).expect("live window"),start_row,end_row,num_below.as_mut(),lines.as_mut(),apply_folds));
entry!("decor_to_dict_legacy",decor_to_dict_legacy,(dict:*mut ApiDict,decor:InlineDecoration,hl_name:bool,arena:*mut c_void),decoration::decor_to_dict_legacy(&mut *dict,decor,hl_name,arena.cast::<reovim_base::allocation::Arena>().as_mut()));
entry!("decor_type_flags",decor_type_flags,(decor:InlineDecoration)->u16,decoration::reovim_decor_type_flags(decor));
safe_entry!("hl_group_name",hl_group_name,(hl_id:i32,hl_name:bool)->ApiObject,lifecycle::hl_group_name(hl_id,hl_name));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_freelist_and_pending_sign_take_reset() {
        let orig_fl = freelist_head();
        let orig_sh = pending_sign_head();
        set_freelist_head(42);
        assert_eq!(freelist_head(), 42);
        set_freelist_head(orig_fl);

        set_pending_sign_head(7);
        assert_eq!(take_pending_sign(), 7);
        assert_eq!(pending_sign_head(), INVALID_DECOR);
        set_pending_sign_head(orig_sh);
    }
}

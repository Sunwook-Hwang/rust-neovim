//! Retired `decoration.c` (REOVIM_RUST_CORE): its C entry points, its globals, the
//! `reovim_decoration_host` / `reovim_decoration_lifecycle_host` tables and the `static`
//! callbacks those tables named now live here. Every scalar is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/deco_retired_decoration_verify.py`).
use crate::allocation::{Arena, xrealloc};
use crate::decoration::{
    self, ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString, DecorRange, DecorState,
    DecorationHost, InlineDecoration, InlineHighlight, MarkPos, NativeVec, RangeSlot,
    SignHighlight, SignTextAttrs, VirtChunk, VirtLine, VirtText,
};
use crate::decoration_lifecycle::{self as lifecycle, Host as LifecycleHost};
use crate::startup::globals_retired;
use core::{ffi::c_void, mem, ptr};

unsafe extern "C" {
    static reovim_array_host: crate::garray::ArrayHost;
    static reovim_grid_host: u8;
}
use crate::fold::retired::{entry_hasAnyFolding as hasAnyFolding, entry_hasFolding as hasFolding};

// Globals of the retired file.
/// `uint32_t decor_freelist = UINT32_MAX;`
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static mut decor_freelist: u32 = u32::MAX;
/// `DecorVirtText *to_free_virt = NULL;`
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static mut to_free_virt: *mut VirtText = ptr::null_mut();
/// `uint32_t to_free_sh = UINT32_MAX;`
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static mut to_free_sh: u32 = u32::MAX;
/// `static int sign_add_id = 0;`
static mut SIGN_ADD_ID: i32 = 0;

// Values of the C enums the ported callbacks used.
const K_MT_META_SIGN_TEXT: usize = 3;
/// `offsetof(win_T, w_ns_set)`.
const WIN_NS_SET: usize = 48;

/// `kv_pushp(v)`: grow to `capacity ? capacity << 1 : 8` when full, return the new slot.
unsafe fn push_slot<T>(v: *mut NativeVec<T>) -> *mut T {
    unsafe {
        if (*v).size == (*v).capacity {
            (*v).capacity = if (*v).capacity != 0 {
                (*v).capacity << 1
            } else {
                8
            };
            (*v).items = xrealloc((*v).items.cast(), mem::size_of::<T>() * (*v).capacity).cast();
        }
        let slot = (*v).items.add((*v).size);
        (*v).size += 1;
        slot
    }
}
/// `buf_meta_total(buf, index)`: `b_marktree` is an inline `MarkTree[1]`.
unsafe fn meta(buffer: *mut c_void, index: usize) -> u32 {
    unsafe {
        let tree = buffer
            .cast::<u8>()
            .add(reovim_decoration_host.buf_marktree)
            .cast::<crate::marktree::Tree>();
        (*tree).meta[index]
    }
}

// `static` callbacks of the retired file, ported one to one.
unsafe extern "C" fn any_folding(window: *mut c_void) -> bool {
    unsafe { hasAnyFolding(window) != 0 }
}
unsafe extern "C" fn reserve_sign() -> *mut SignHighlight {
    unsafe { push_slot((&raw mut globals_retired::decor_items).cast()) }
}
unsafe extern "C" fn sign_meta(buffer: *mut c_void) -> u32 {
    unsafe { meta(buffer, K_MT_META_SIGN_TEXT) }
}
unsafe extern "C" fn reserve_slot(state: *mut DecorState) -> *mut RangeSlot {
    unsafe { push_slot(&raw mut (*state).slots) }
}
unsafe extern "C" fn reserve_index(state: *mut DecorState) {
    unsafe {
        push_slot(&raw mut (*state).indices);
    }
}
unsafe extern "C" fn meta_total(buffer: *mut c_void, index: i32) -> u32 {
    unsafe { meta(buffer, index as usize) }
}
/// `ns_in_win` (static inline in `api/extmark.h`).
unsafe extern "C" fn visible_namespace(namespace: u32, window: *mut c_void) -> bool {
    unsafe {
        let has = |set: *mut u8| {
            crate::maps::reovim_set_has(
                set.cast(),
                (&raw const namespace).cast(),
                mem::size_of::<u32>(),
                0,
                &raw const reovim_array_host,
            )
        };
        !has((&raw mut globals_retired::namespace_localscope).cast())
            || has(window.cast::<u8>().add(WIN_NS_SET))
    }
}
unsafe extern "C" fn has_folding(window: *mut c_void, line: i32) -> bool {
    unsafe { hasFolding(window, line, ptr::null_mut(), ptr::null_mut()) }
}
/// `kv_splice(*destination, lines)`.
unsafe extern "C" fn splice_lines(
    destination: *mut NativeVec<VirtLine>,
    lines: NativeVec<VirtLine>,
) {
    unsafe {
        let v = &mut *destination;
        let len = lines.size;
        if len > 0 {
            if v.capacity < v.size + len {
                // kv_roundup32
                let mut capacity = v.size + len;
                capacity -= 1;
                for shift in [1, 2, 4, 8, 16] {
                    capacity |= capacity >> shift;
                }
                capacity += 1;
                v.capacity = capacity;
                v.items = xrealloc(v.items.cast(), mem::size_of::<VirtLine>() * v.capacity).cast();
            }
            ptr::copy_nonoverlapping(lines.items, v.items.add(v.size), len);
            v.size += len;
        }
    }
}
/// `PUT_C(*dict, key, value)`.
unsafe extern "C" fn put_dict(dict: *mut ApiDict, key: *const u8, value: ApiObject) {
    unsafe {
        let slot = (*dict).items.add((*dict).size);
        (*dict).size += 1;
        slot.write(ApiPair {
            key: cstr_as_string(key),
            value,
        });
    }
}
/// `CSTR_TO_ARENA_OBJ(arena, text)`.
unsafe extern "C" fn arena_text(arena: *mut c_void, text: *const u8) -> ApiObject {
    unsafe {
        ApiObject {
            kind: 4,
            data: ApiData {
                string: crate::api::helpers::arena_string(
                    &crate::api::helpers::reovim_api_helpers_host,
                    arena.cast(),
                    cstr_as_string(text),
                ),
            },
        }
    }
}
unsafe fn cstr_as_string(text: *const u8) -> ApiString {
    unsafe {
        if text.is_null() {
            ApiString {
                data: ptr::null_mut(),
                size: 0,
            }
        } else {
            ApiString {
                data: text.cast_mut(),
                size: core::ffi::CStr::from_ptr(text.cast()).count_bytes(),
            }
        }
    }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for DecorationHost {}
unsafe impl Sync for LifecycleHost {}

/// `reovim_decoration_lifecycle_host` of the retired `decoration.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_decoration_lifecycle_host: LifecycleHost = LifecycleHost {
    allocation: (&raw const crate::foundations::memory_retired::reovim_allocation_host).cast(),
    decoration: &raw const reovim_decoration_host,
    state: (&raw mut globals_retired::decor_state).cast(),
    groups: (&raw const crate::highlight_group::retired::reovim_highlight_group_boundary_host)
        .cast(),
    any_folding,
};

/// `reovim_decoration_host` of the retired `decoration.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_decoration_host: DecorationHost = DecorationHost {
    items: (&raw mut globals_retired::decor_items).cast(),
    freelist: &raw mut decor_freelist,
    pending_virtual: &raw mut to_free_virt,
    pending_sign: &raw mut to_free_sh,
    running: (&raw const globals_retired::decor_state)
        .wrapping_byte_add(mem::offset_of!(DecorState, running_provider))
        .cast(),
    state_window: (&raw mut globals_retired::decor_state)
        .wrapping_byte_add(mem::offset_of!(DecorState, window))
        .cast(),
    reserve_sign,
    windows: (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast(),
    sign_add_id: &raw mut SIGN_ADD_ID,
    win_min_sign_width: 676,
    win_nrwidth_width: 10920,
    win_nrwidth_line_count: 10912,
    buf_sign_count: 12440,
    buf_sign_max: 12432,
    views: &raw const crate::storage::change::retired::reovim_storage_view_host,
    sign_meta,
    buf_marktree: 12504,
    win_conceallevel: 1128,
    win_sign_width: 672,
    buf_sign_auto: 12476,
    reserve_slot,
    reserve_index,
    visible_namespace,
    meta_total,
    provider_host: (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST.0).cast(),
    has_folding,
    splice_lines,
    put_dict,
    arena_string: arena_text,
    // The Rust exports take `*mut Arena` where the host spells `Arena *` as `void *`.
    text_array: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(NativeVec<VirtChunk>, bool, *mut Arena) -> ApiArray,
            unsafe extern "C" fn(NativeVec<VirtChunk>, bool, *mut c_void) -> ApiArray,
        >(crate::api::extmark::reovim_api_virt_text_to_array_native)
    },
    arena_array: unsafe {
        mem::transmute::<
            unsafe extern "C-unwind" fn(*mut Arena, usize) -> ApiArray,
            unsafe extern "C" fn(*mut c_void, usize) -> ApiArray,
        >(crate::api::incoming::reovim_api_direct_arena_array)
    },
    highlight_modes: (&raw const globals_retired::hl_mode_str).cast(),
    virtual_positions: (&raw const globals_retired::virt_text_pos_str).cast(),
    groups: (&raw const crate::highlight_group::retired::reovim_highlight_group_boundary_host)
        .cast(),
    grids: (&raw const reovim_grid_host).cast(),
    screen: (&raw const crate::screen::retired::reovim_screen_host).cast(),
    marktree: (&raw const crate::marktree::retired::REOVIM_MARKTREE_HOST).cast(),
    lifecycle: &raw const reovim_decoration_lifecycle_host,
    signs: (&raw const crate::signs::retired::reovim_sign_host).cast(),
    extmarks: (&raw const crate::extmark::native::REOVIM_EXTMARK_HOST.0).cast(),
};

const HOST: *const DecorationHost = &raw const reovim_decoration_host;
const LIFECYCLE: *const LifecycleHost = &raw const reovim_decoration_lifecycle_host;

// C entry points of the retired `decoration.c`, calling the Rust kernels directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `decoration.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("bufhl_add_hl_pos_offset",bufhl_add_hl_pos_offset,(buf:*mut c_void,src_id:i32,hl_id:i32,pos_start:MarkPos,pos_end:MarkPos,offset:i32),decoration::reovim_bufhl_add_hl_pos_offset(buf,src_id,hl_id,pos_start,pos_end,offset,HOST));
entry!("decor_redraw",decor_redraw,(buf:*mut c_void,row1:i32,row2:i32,col1:i32,decor:InlineDecoration),decoration::reovim_decor_redraw(buf,row1,row2,col1,decor,HOST));
entry!("decor_redraw_sh",decor_redraw_sh,(buf:*mut c_void,row1:i32,row2:i32,sh:SignHighlight),decoration::reovim_decor_redraw_sh(buf,row1,row2,sh,HOST));
entry!("decor_put_sh",decor_put_sh,(item:SignHighlight)->u32,decoration::reovim_decor_put_sh(item,HOST));
entry!("decor_put_vt",decor_put_vt,(vt:VirtText,next:*mut VirtText)->*mut VirtText,lifecycle::reovim_decor_put_vt(vt,next,LIFECYCLE));
entry!("decor_sh_from_inline",decor_sh_from_inline,(item:InlineHighlight)->SignHighlight,decoration::reovim_decor_sh_from_inline(item,HOST));
entry!("buf_put_decor",buf_put_decor,(buf:*mut c_void,decor:InlineDecoration,row:i32,row2:i32),decoration::reovim_buf_put_decor(buf,decor,row,row2,HOST));
entry!("buf_put_decor_sh",buf_put_decor_sh,(buf:*mut c_void,sh:*mut SignHighlight,row1:i32,row2:i32),decoration::reovim_buf_put_decor_sh(buf,sh,row1,row2,HOST));
entry!("buf_decor_remove",buf_decor_remove,(buf:*mut c_void,row1:i32,row2:i32,col1:i32,decor:InlineDecoration,free:bool),decoration::reovim_buf_decor_remove(buf,row1,row2,col1,decor,free,HOST));
entry!("buf_remove_decor_sh",buf_remove_decor_sh,(buf:*mut c_void,row1:i32,row2:i32,sh:*mut SignHighlight),decoration::reovim_buf_remove_decor_sh(buf,row1,row2,sh,HOST));
entry!("decor_free",decor_free,(decor:InlineDecoration),decoration::reovim_decor_free(decor,HOST));
entry!("decor_state_invalidate",decor_state_invalidate,(buf:*mut c_void),lifecycle::reovim_decor_state_invalidate(buf,LIFECYCLE));
entry!(
    "decor_check_to_be_deleted",
    decor_check_to_be_deleted,
    (),
    decoration::reovim_decor_check_to_be_deleted(HOST)
);
entry!("decor_state_free",decor_state_free,(state:*mut DecorState),lifecycle::reovim_decor_state_free(state,LIFECYCLE));
entry!("clear_virttext",clear_virttext,(text:*mut NativeVec<VirtChunk>),decoration::reovim_clear_virttext(text,HOST));
entry!("clear_virtlines",clear_virtlines,(lines:*mut NativeVec<VirtLine>),decoration::reovim_clear_virtlines(lines,HOST));
entry!(
    "decor_check_invalid_glyphs",
    decor_check_invalid_glyphs,
    (),
    decoration::reovim_decor_check_invalid_glyphs(HOST)
);
entry!("next_virt_text_chunk",next_virt_text_chunk,(vt:NativeVec<VirtChunk>,pos:*mut usize,attr:*mut i32)->*mut u8,decoration::reovim_next_virt_text_chunk(vt,pos,attr,HOST));
entry!("decor_find_virttext",decor_find_virttext,(buf:*mut c_void,row:i32,ns_id:u64)->*mut VirtText,decoration::reovim_decor_find_virttext(buf,row,ns_id,HOST));
entry!("decor_redraw_reset",decor_redraw_reset,(wp:*mut c_void,state:*mut DecorState)->bool,decoration::reovim_decor_redraw_reset(wp,state,HOST));
entry!("decor_virt_pos",decor_virt_pos,(decor:*const DecorRange)->bool,lifecycle::reovim_decor_virt_pos(decor));
entry!("decor_virt_pos_kind",decor_virt_pos_kind,(decor:*const DecorRange)->i32,lifecycle::reovim_decor_virt_pos_kind(decor));
entry!("decor_redraw_start",decor_redraw_start,(wp:*mut c_void,top_row:i32,state:*mut DecorState)->bool,decoration::reovim_decor_redraw_start(wp,top_row,state,HOST));
entry!("decor_redraw_line",decor_redraw_line,(wp:*mut c_void,row:i32,state:*mut DecorState),decoration::reovim_decor_redraw_line(wp,row,state,HOST));
entry!("decor_has_more_decorations",decor_has_more_decorations,(state:*mut DecorState,row:i32)->bool,decoration::reovim_decor_has_more_decorations(state,row,HOST));
entry!("decor_range_add_virt",decor_range_add_virt,(state:*mut DecorState,start_row:i32,start_col:i32,end_row:i32,end_col:i32,vt:*mut VirtText,owned:bool),decoration::reovim_decor_range_add_virt(state,start_row,start_col,end_row,end_col,vt,owned,HOST));
entry!("decor_range_add_sh",decor_range_add_sh,(state:*mut DecorState,start_row:i32,start_col:i32,end_row:i32,end_col:i32,sh:*mut SignHighlight,owned:bool,ns:u32,mark_id:u32,subpriority:u16),decoration::reovim_decor_range_add_sh(state,start_row,start_col,end_row,end_col,sh,owned,ns,mark_id,subpriority,HOST));
entry!("decor_init_draw_col",decor_init_draw_col,(win_col:i32,hidden:bool,item:*mut DecorRange),decoration::reovim_decor_init_draw_col(win_col,hidden,item,HOST));
entry!("decor_recheck_draw_col",decor_recheck_draw_col,(win_col:i32,hidden:bool,state:*mut DecorState),decoration::reovim_decor_recheck_draw_col(win_col,hidden,state,HOST));
entry!("decor_redraw_col_impl",decor_redraw_col_impl,(wp:*mut c_void,col:i32,win_col:i32,hidden:bool,state:*mut DecorState,max_col_last:i32)->i32,decoration::reovim_decor_redraw_col_impl(wp,col,win_col,hidden,state,max_col_last,HOST));
entry!("decor_conceal_line",decor_conceal_line,(wp:*mut c_void,row:i32,check_cursor:bool)->bool,decoration::reovim_decor_conceal_line(wp,row,check_cursor,HOST));
entry!("win_lines_concealed",win_lines_concealed,(wp:*mut c_void)->bool,lifecycle::reovim_win_lines_concealed(wp,LIFECYCLE));
entry!("sign_item_cmp",sign_item_cmp,(p1:*const c_void,p2:*const c_void)->i32,decoration::reovim_sign_item_cmp(p1,p2,HOST));
entry!("decor_redraw_signs",decor_redraw_signs,(wp:*mut c_void,buf:*mut c_void,row:i32,sattrs:*mut SignTextAttrs,line_id:*mut i32,cul_id:*mut i32,num_id:*mut i32),decoration::reovim_decor_redraw_signs(wp,buf,row,sattrs,line_id,cul_id,num_id,HOST));
entry!("decor_find_sign",decor_find_sign,(decor:InlineDecoration)->*mut SignHighlight,decoration::reovim_decor_find_sign(decor,HOST));
entry!("buf_signcols_count_range",buf_signcols_count_range,(buf:*mut c_void,row1:i32,row2:i32,add:i32,clear:i32),decoration::reovim_buf_signcols_count_range(buf,row1,row2,add,clear,HOST));
entry!("decor_redraw_end",decor_redraw_end,(state:*mut DecorState),lifecycle::reovim_decor_redraw_end(state));
entry!("decor_redraw_eol",decor_redraw_eol,(wp:*mut c_void,state:*mut DecorState,eol_attr:*mut i32,eol_col:i32)->bool,decoration::reovim_decor_redraw_eol(wp,state,eol_attr,eol_col,HOST));
entry!("decor_virt_lines",decor_virt_lines,(wp:*mut c_void,start_row:i32,end_row:i32,num_below:*mut i32,lines:*mut NativeVec<VirtLine>,apply_folds:bool)->i32,decoration::reovim_decor_virt_lines(wp,start_row,end_row,num_below,lines,apply_folds,HOST));
entry!("decor_to_dict_legacy",decor_to_dict_legacy,(dict:*mut ApiDict,decor:InlineDecoration,hl_name:bool,arena:*mut c_void),decoration::reovim_decor_to_dict_legacy(dict,decor,hl_name,arena,HOST));
entry!("decor_type_flags",decor_type_flags,(decor:InlineDecoration)->u16,decoration::reovim_decor_type_flags(decor,HOST));
entry!("hl_group_name",hl_group_name,(hl_id:i32,hl_name:bool)->ApiObject,lifecycle::reovim_hl_group_name(hl_id,hl_name,LIFECYCLE));

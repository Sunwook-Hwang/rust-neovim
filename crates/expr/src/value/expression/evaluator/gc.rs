//! Iterative container marking shares the native GC stacks and allocation contract.
use super::retired::hosts;
use super::*;
use crate::value::expression::{DictWatcher, Partial};
use reovim_features::safe_facade::TypvalRef;
use reovim_state::typed_refs::{
    BufferRef, BufferTag, FieldOffset, TabpageRef, WindowRef, buf, tab, win,
};

#[repr(C)]
pub struct HashStack {
    table: *mut HashTable,
    previous: *mut HashStack,
}

#[repr(C)]
pub struct ListStack {
    list: *mut List,
    previous: *mut ListStack,
}

pub type GcHost = u8;

const BUF_CFU_CB: FieldOffset<BufferTag, Callback> =
    FieldOffset::new(crate::value::window::CLEANUP_B_CFU_CB);
const BUF_OFU_CB: FieldOffset<BufferTag, Callback> =
    FieldOffset::new(crate::value::window::CLEANUP_B_OFU_CB);
const BUF_TSRFU_CB: FieldOffset<BufferTag, Callback> =
    FieldOffset::new(crate::value::window::CLEANUP_B_TSRFU_CB);
const BUF_FFU_CB: FieldOffset<BufferTag, Callback> =
    FieldOffset::new(crate::value::window::CLEANUP_B_FFU_CB);
const BUF_CPT_CB: FieldOffset<BufferTag, *mut Callback> =
    FieldOffset::new(crate::value::window::CLEANUP_B_P_CPT_CB);
const BUF_CPT_COUNT: FieldOffset<BufferTag, i32> =
    FieldOffset::new(crate::value::window::CLEANUP_B_P_CPT_COUNT);
/// `offsetof(Channel, on_data)`, `on_stderr`, `on_exit`
const CHANNEL_OFFSETS: [usize; 3] = [1856, 1920, 1984];
/// `offsetof(timer_T, callback)`
const TIMER_OFFSET: usize = 224;

/// Pure Safe Rust check: two GC copy IDs match iff their upper bits (ignoring bit 0) match.
#[inline]
const fn is_unreachable_copy_id(item_copy_id: i32, current_id: i32) -> bool {
    (item_copy_id & !1) != (current_id & !1)
}

/// Pure Safe Rust shrink calculation for `exestack` when unused capacity exceeds 500 slots.
#[inline]
fn exestack_shrink_target(len: i32, maxlen: i32, growsize: i32) -> Option<i32> {
    if maxlen - len <= 500 {
        return None;
    }
    let growth = (len / 2).max(growsize);
    let target = len + growth;
    (target < maxlen).then_some(target)
}

fn callback(
    cb: &mut Callback,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: `cb` is a live `Callback` on the editor main thread; `data.pointer` is active when `kind == 2`.
    unsafe {
        match cb.kind {
            0 | 1 => false,
            2 => {
                let tv = Value {
                    kind: PARTIAL,
                    lock: 0,
                    data: Payload {
                        pointer: cb.data.pointer,
                    },
                };
                reovim_gc_item(&tv, id, hash.as_mut(), list.as_mut())
            }
            3 => hosts::abort(),
            _ => unreachable!(),
        }
    }
}

fn set_ref_in_item_dict(
    dict: Option<&mut Dict>,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    let Some(dict) = dict else {
        return false;
    };
    if dict.copy_id == id {
        return false;
    }
    dict.copy_id = id;
    // SAFETY: `dict`, `hash`, and `list` obey the iterative GC marking contract.
    unsafe {
        if hash.is_null() {
            return reovim_gc_hash(ptr::addr_of_mut!(dict.table), id, list);
        }
        let node = Box::into_raw(Box::new(HashStack {
            table: ptr::addr_of_mut!(dict.table),
            previous: *hash,
        }));
        *hash = node;
        let head = ptr::addr_of_mut!(dict.watchers);
        let mut cur = (*head).next;
        while cur != head {
            let watcher = cur
                .cast::<u8>()
                .sub(core::mem::offset_of!(DictWatcher, node))
                .cast::<DictWatcher>();
            let _ = callback(&mut (*watcher).callback, id, hash, list);
            cur = (*cur).next;
        }
        false
    }
}

fn set_ref_in_item_list(
    value: Option<&mut List>,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    let Some(value) = value else {
        return false;
    };
    if value.copy_id == id {
        return false;
    }
    value.copy_id = id;
    let value_ptr = core::ptr::from_mut(value);
    // SAFETY: `value`, `hash`, and `list` obey the iterative GC marking contract.
    unsafe {
        if list.is_null() {
            return reovim_gc_list(value_ptr, id, hash);
        }
        let node = Box::into_raw(Box::new(ListStack {
            list: value_ptr,
            previous: *list,
        }));
        *list = node;
        false
    }
}

fn set_ref_in_item_partial(
    partial: Option<&mut Partial>,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    let Some(partial) = partial else {
        return false;
    };
    if partial.copy_id == id {
        return false;
    }
    partial.copy_id = id;
    // SAFETY: `partial` is a live `Partial` whose `argv[0..argc]` are initialized `Value`s.
    unsafe {
        let mut abort =
            userfunc::reovim_user_set_ref_in_func(partial.name, partial.func.cast(), id);
        if !partial.dict.is_null() {
            let tv = Value {
                kind: DICT,
                lock: 0,
                data: Payload { dict: partial.dict },
            };
            abort = abort || reovim_gc_item(&tv, id, hash.as_mut(), list.as_mut());
        }
        for i in 0..partial.argc {
            abort = abort
                || reovim_gc_item(
                    &*partial.argv.add(i as usize),
                    id,
                    hash.as_mut(),
                    list.as_mut(),
                );
        }
        abort
    }
}

pub(crate) fn reovim_gc_item(
    tv: &Value,
    id: i32,
    hash: Option<&mut *mut HashStack>,
    list: Option<&mut *mut ListStack>,
) -> bool {
    let hash_ptr = hash.map_or(ptr::null_mut(), ptr::from_mut);
    let list_ptr = list.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `tv` is an initialized `Value` on the editor main thread; optional stack pointers are live.
    unsafe {
        match tv.kind {
            DICT => set_ref_in_item_dict(tv.data.dict.as_mut(), id, hash_ptr, list_ptr),
            LIST => set_ref_in_item_list(tv.data.list.as_mut(), id, hash_ptr, list_ptr),
            FUNC => userfunc::reovim_user_set_ref_in_func(tv.data.string, ptr::null_mut(), id),
            PARTIAL => set_ref_in_item_partial(
                tv.data.pointer.cast::<Partial>().as_mut(),
                id,
                hash_ptr,
                list_ptr,
            ),
            _ => false,
        }
    }
}

/// # Safety
/// `table` is a live `HashTable*` and `list` is null or a valid GC list stack pointer on the editor main thread.
pub unsafe fn reovim_gc_hash(
    mut table: *mut HashTable,
    id: i32,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: `table` is a live `HashTable` and `hash` nodes are `Box`-allocated in `set_ref_in_item_dict`.
    unsafe {
        let mut hash = ptr::null_mut::<HashStack>();
        let mut abort = false;
        loop {
            if !abort {
                let mut todo = (*table).used;
                let mut slot = (*table).array;
                while todo > 0 {
                    if !(*slot).key.is_null() && (*slot).key != crate::value::host::removed() {
                        todo -= 1;
                        abort = abort
                            || reovim_gc_item(
                                &(*crate::value::dict_slot_item(slot)).value,
                                id,
                                Some(&mut hash),
                                list.as_mut(),
                            );
                    }
                    slot = slot.add(1);
                }
            }
            if hash.is_null() {
                break;
            }
            let node = Box::from_raw(hash);
            table = node.table;
            hash = node.previous;
        }
        abort
    }
}

/// # Safety
/// `list` is null or a live `List*` and `hash` is null or a valid GC hash stack pointer on the editor main thread.
pub unsafe fn reovim_gc_list(mut list: *mut List, id: i32, hash: *mut *mut HashStack) -> bool {
    // SAFETY: `list` is null or a live `List` and `stack` nodes are `Box`-allocated in `set_ref_in_item_list`.
    unsafe {
        let mut stack = ptr::null_mut::<ListStack>();
        let mut abort = false;
        loop {
            let mut item = if list.is_null() {
                ptr::null_mut()
            } else {
                (*list).first
            };
            while !item.is_null() {
                if abort {
                    break;
                }
                abort = reovim_gc_item(&(*item).value, id, hash.as_mut(), Some(&mut stack));
                item = (*item).next;
            }
            if stack.is_null() {
                break;
            }
            let node = Box::from_raw(stack);
            list = node.list;
            stack = node.previous;
        }
        abort
    }
}

fn free_unref_items(id: i32) -> bool {
    // SAFETY: Runs on the editor main thread with exclusive access to the global GC dict/list chains.
    unsafe {
        let mut freed = false;
        *crate::value::host::in_free().cast_mut() = true;
        let mut dict = *crate::value::host::gc_dict();
        while !dict.is_null() {
            if is_unreachable_copy_id((*dict).copy_id, id) {
                crate::value::reovim_tv_dict_free_contents(dict);
                freed = true;
            }
            dict = (*dict).used_next;
        }
        let mut list = *crate::value::host::gc_list();
        while !list.is_null() {
            if is_unreachable_copy_id((*list).copy_id, id) && (*list).watch.is_null() {
                crate::value::reovim_tv_list_free_contents(list);
                freed = true;
            }
            list = (*list).used_next;
        }
        let mut dict = *crate::value::host::gc_dict();
        while !dict.is_null() {
            let next = (*dict).used_next;
            if is_unreachable_copy_id((*dict).copy_id, id) {
                crate::value::reovim_tv_dict_free_dict(dict);
            }
            dict = next;
        }
        let mut list = *crate::value::host::gc_list();
        while !list.is_null() {
            let next = (*list).used_next;
            if is_unreachable_copy_id((*list).copy_id, id) && (*list).watch.is_null() {
                crate::value::reovim_tv_list_free_list(list);
            }
            list = next;
        }
        *crate::value::host::in_free().cast_mut() = false;
        freed
    }
}

pub fn reovim_gc_globals(id: i32) -> i32 {
    // SAFETY: Global variable table is live on the editor main thread.
    unsafe {
        i32::from(reovim_gc_hash(
            hosts::reovim_gc_global_table(),
            id,
            ptr::null_mut(),
        ))
    }
}

pub fn reovim_gc_vimvars(id: i32) -> bool {
    // SAFETY: Vim variable table is live on the editor main thread.
    unsafe { reovim_gc_hash(hosts::reovim_gc_vim_table(), id, ptr::null_mut()) }
}

pub fn reovim_gc_scripts(id: i32) -> bool {
    // SAFETY: Script variable tables `1..=count` are live on the editor main thread.
    unsafe {
        let mut abort = false;
        for i in 1..=hosts::reovim_gc_script_count() {
            abort = abort || reovim_gc_hash(hosts::reovim_gc_script_table(i), id, ptr::null_mut());
        }
        abort
    }
}

pub fn collect(testing: bool) -> bool {
    // SAFETY: Invokes `reovim_gc_collect` with the canonical GC host on the editor main thread.
    unsafe {
        reovim_gc_collect(
            crate::value::expression::evaluator::eval_host::gc(),
            testing,
        )
    }
}

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_collect(_host: *const GcHost, testing: bool) -> bool {
    // SAFETY: Runs full mark-and-sweep GC over all editor roots on the main thread.
    unsafe {
        if !testing {
            reovim_base::editor_globals::set_want_garbage_collect(false);
            reovim_base::editor_globals::set_may_garbage_collect(false);
            *hosts::garbage_collect_at_exit_ptr() = false;
        }
        let stack = hosts::exestack.get().cast::<GArray>();
        if let Some(target) =
            exestack_shrink_target((*stack).len, (*stack).maxlen, (*stack).growsize)
        {
            let bytes = (*stack).itemsize as usize * target as usize;
            let resized = reovim_base::array_host::realloc((*stack).data.cast(), bytes);
            (*stack).maxlen = target;
            (*stack).data = resized.cast();
        }
        let id = super::retired::get_copyID();
        let mut abort = userfunc::reovim_user_set_ref_in_previous_funccal(id);
        abort = abort || reovim_gc_scripts(id);
        let mut buffer = *crate::startup::globals_retired::firstbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        while let Some(buf_ref) = BufferRef::from_raw(buffer) {
            abort = abort
                || reovim_gc_item(&*buf_ref.field(buf::SCOPE_VARIABLE).cast(), id, None, None);
            for cb_ptr in [
                buf_ref.field(buf::PROMPT_CALLBACK).cast::<Callback>(),
                buf_ref.field(buf::PROMPT_INTERRUPT).cast::<Callback>(),
                buf_ref.field(BUF_CFU_CB),
                buf_ref.field(BUF_OFU_CB),
                buf_ref.field(BUF_TSRFU_CB),
                buf_ref.field(buf::TAGFUNC_CB).cast::<Callback>(),
                buf_ref.field(BUF_FFU_CB),
            ] {
                abort = abort || callback(&mut *cb_ptr, id, ptr::null_mut(), ptr::null_mut());
            }
            let cpt = buf_ref.read(BUF_CPT_CB);
            if !abort && !cpt.is_null() {
                abort = abort
                    || crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_ref_cpt(
                        cpt.cast(),
                        buf_ref.read(BUF_CPT_COUNT),
                        id,
                    );
            }
            buffer = buf_ref.read(buf::NEXT);
        }
        abort = abort || crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_ref_funcs(id);
        abort = abort || hosts::set_ref_in_opfunc(id);
        abort = abort || crate::upcalls_features::reovim_upcall_feat_tag_set_ref_in_tagfunc(id);
        abort = abort || hosts::set_ref_in_findfunc(id);
        let curtab_ptr = *crate::startup::globals_retired::curtab
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let firstwin_ptr = *crate::startup::globals_retired::firstwin
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let mut tab = hosts::first_tabpage();
        while let Some(tab_ref) = TabpageRef::from_raw(tab) {
            let mut window = if tab == curtab_ptr {
                firstwin_ptr
            } else {
                tab_ref.read(tab::FIRST)
            };
            while let Some(win_ref) = WindowRef::from_raw(window) {
                abort =
                    abort || reovim_gc_item(&*win_ref.field(win::WINVAR).cast(), id, None, None);
                window = win_ref.read(win::NEXT);
            }
            tab = tab_ref.read(tab::NEXT);
        }
        for i in 0..hosts::reovim_gc_autocmd_count() {
            if let Some(win_ref) = WindowRef::from_raw(hosts::reovim_gc_autocmd_window(i).cast()) {
                abort =
                    abort || reovim_gc_item(&*win_ref.field(win::WINVAR).cast(), id, None, None);
            }
        }
        let mut cursor = ptr::null();
        loop {
            cursor = hosts::reovim_gc_register_next(cursor);
            if cursor.is_null() {
                break;
            }
        }
        let mut cursor = ptr::null();
        loop {
            cursor = hosts::reovim_gc_mark_next(cursor);
            if cursor.is_null() {
                break;
            }
        }
        let mut tab = hosts::first_tabpage();
        while let Some(tab_ref) = TabpageRef::from_raw(tab) {
            abort = abort || reovim_gc_item(&*tab_ref.field(tab::WINVAR).cast(), id, None, None);
            tab = tab_ref.read(tab::NEXT);
        }
        abort = abort || reovim_gc_globals(id) != 0;
        abort = abort || userfunc::reovim_user_set_ref_in_call_stack(id);
        abort = abort || userfunc::reovim_user_set_ref_in_functions(id);
        extern "C" fn gc_mark_channel(channel: *mut c_void, ctx: *mut c_void) {
            // SAFETY: `channel` is a live `Channel` pointer from `ChannelTable` and `ctx` points to GC `id: i32`.
            unsafe {
                let id = *ctx.cast::<i32>();
                let channel = channel.cast::<u8>();
                let _ = reovim_set_ref_in_callback_reader(
                    channel.add(CHANNEL_OFFSETS[0]).cast(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                let _ = reovim_set_ref_in_callback_reader(
                    channel.add(CHANNEL_OFFSETS[1]).cast(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                let _ = callback(
                    &mut *channel.add(CHANNEL_OFFSETS[2]).cast::<Callback>(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
        }
        crate::event::channel::for_each(gc_mark_channel, ptr::addr_of!(id).cast_mut().cast());
        let timers = hosts::timers_ptr().cast::<crate::maps::Map>();
        let timer_count = (*timers).set.hash.keys as usize;
        if timer_count > 0 {
            let slice =
                core::slice::from_raw_parts((*timers).values.cast::<*mut u8>(), timer_count);
            for &timer in slice {
                let _ = callback(
                    &mut *timer.add(TIMER_OFFSET).cast::<Callback>(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
        }
        abort = abort || userfunc::reovim_user_set_ref_in_func_args(id);
        abort = abort || reovim_gc_vimvars(id);
        abort = abort || crate::upcalls_features::reovim_upcall_feat_qf_set_ref_in_quickfix(id);
        if !abort {
            let freed = free_unref_items(id);
            userfunc::reovim_user_free_unref_funccal(id, i32::from(testing)) || freed
        } else {
            if hosts::p_verbose() > 0 {
                hosts::reovim_gc_aborted();
            }
            false
        }
    }
}

pub(crate) fn reovim_f_garbagecollect(args: &mut [Value], _ret: &mut Value) {
    reovim_base::editor_globals::set_want_garbage_collect(true);
    if let Some(arg0) = args.first()
        && TypvalRef::from_ref(arg0).get_number_or_minus_one() == 1
    {
        // SAFETY: Global `garbage_collect_at_exit` flag is live on the editor main thread.
        unsafe {
            *hosts::garbage_collect_at_exit_ptr() = true;
        }
    }
}

pub mod direct {
    pub use super::{reovim_gc_hash as set_ref_in_ht, reovim_gc_list as set_ref_in_list_items};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_id_reachability_ignores_lowest_bit() {
        assert!(!is_unreachable_copy_id(4, 4));
        assert!(!is_unreachable_copy_id(4, 5));
        assert!(!is_unreachable_copy_id(5, 4));
        assert!(is_unreachable_copy_id(2, 4));
        assert!(is_unreachable_copy_id(6, 4));
    }

    #[test]
    fn exestack_shrink_target_only_shrinks_when_slack_exceeds_500() {
        assert_eq!(exestack_shrink_target(100, 600, 10), None);
        assert_eq!(exestack_shrink_target(100, 601, 10), Some(150));
        assert_eq!(exestack_shrink_target(10, 600, 20), Some(30));
        assert_eq!(exestack_shrink_target(100, 601, 600), None);
    }
}

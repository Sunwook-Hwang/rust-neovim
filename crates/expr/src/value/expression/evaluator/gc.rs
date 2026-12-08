//! Iterative container marking shares the native GC stacks and allocation contract.
use super::retired::hosts;
use super::*;
use crate::value::expression::{DictWatcher, Partial};
use reovim_features::safe_facade::TypvalRef;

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

/// `offsetof(buf_T, b_next)`, `b_bufvar + di_tv`, `b_prompt_callback`, `b_prompt_interrupt`,
/// `b_cfu_cb`, `b_ofu_cb`, `b_tsrfu_cb`, `b_tfu_cb`, `b_ffu_cb`, `b_p_cpt_cb`, `b_p_cpt_count`
pub(super) const BUFFER_OFFSETS: [usize; 11] = [
    120, 11136, 11184, 11200, 10288, 10312, 10912, 10336, 10360, 10264, 10272,
];
/// `offsetof(tabpage_T, tp_next)`, `tp_firstwin`, `tp_winvar + di_tv`
const TAB_OFFSETS: [usize; 3] = [8, 40, 192];
/// `offsetof(win_T, w_next)`, `w_winvar + di_tv`
const WINDOW_OFFSETS: [usize; 2] = [112, 4128];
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

unsafe fn callback(
    cb: *mut Callback,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: `cb` is a live `Callback` on the editor main thread.
    unsafe {
        match (*cb).kind {
            0 | 1 => false,
            2 => {
                let mut tv = Value {
                    kind: PARTIAL,
                    lock: 0,
                    data: Payload {
                        pointer: (*cb).data.pointer,
                    },
                };
                set_ref_in_item(&mut tv, id, hash, list)
            }
            3 => hosts::abort(),
            _ => unreachable!(),
        }
    }
}

unsafe fn set_ref_in_item_dict(
    dict: *mut Dict,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: `dict`, `hash`, and `list` obey the iterative GC marking contract.
    unsafe {
        if dict.is_null() || (*dict).copy_id == id {
            return false;
        }
        (*dict).copy_id = id;
        if hash.is_null() {
            return reovim_gc_hash(ptr::null(), ptr::addr_of_mut!((*dict).table), id, list);
        }
        let node = Box::into_raw(Box::new(HashStack {
            table: ptr::addr_of_mut!((*dict).table),
            previous: *hash,
        }));
        *hash = node;
        let head = ptr::addr_of_mut!((*dict).watchers);
        let mut cur = (*head).next;
        while cur != head {
            let watcher = cur
                .cast::<u8>()
                .sub(core::mem::offset_of!(DictWatcher, node))
                .cast::<DictWatcher>();
            let _ = callback(ptr::addr_of_mut!((*watcher).callback), id, hash, list);
            cur = (*cur).next;
        }
        false
    }
}

unsafe fn set_ref_in_item_list(
    value: *mut List,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: `value`, `hash`, and `list` obey the iterative GC marking contract.
    unsafe {
        if value.is_null() || (*value).copy_id == id {
            return false;
        }
        (*value).copy_id = id;
        if list.is_null() {
            return reovim_gc_list(ptr::null(), value, id, hash);
        }
        let node = Box::into_raw(Box::new(ListStack {
            list: value,
            previous: *list,
        }));
        *list = node;
        false
    }
}

unsafe fn set_ref_in_item_partial(
    partial: *mut Partial,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: `partial` is a live `Partial` whose `argv[0..argc]` are initialized `Value`s.
    unsafe {
        if partial.is_null() || (*partial).copy_id == id {
            return false;
        }
        (*partial).copy_id = id;
        let mut abort =
            userfunc::reovim_user_set_ref_in_func((*partial).name, (*partial).func.cast(), id);
        if !(*partial).dict.is_null() {
            let mut tv = Value {
                kind: DICT,
                lock: 0,
                data: Payload {
                    dict: (*partial).dict,
                },
            };
            abort = abort || set_ref_in_item(&mut tv, id, hash, list);
        }
        for i in 0..(*partial).argc {
            abort = abort || set_ref_in_item((*partial).argv.add(i as usize), id, hash, list);
        }
        abort
    }
}

unsafe fn set_ref_in_item(
    tv: *mut Value,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: `tv` points to an initialized `Value` on the editor main thread.
    unsafe {
        match (*tv).kind {
            DICT => set_ref_in_item_dict((*tv).data.dict, id, hash, list),
            LIST => set_ref_in_item_list((*tv).data.list, id, hash, list),
            FUNC => userfunc::reovim_user_set_ref_in_func((*tv).data.string, ptr::null_mut(), id),
            PARTIAL => set_ref_in_item_partial((*tv).data.pointer.cast(), id, hash, list),
            _ => false,
        }
    }
}

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_hash(
    _host: *const GcHost,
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
                            || set_ref_in_item(
                                ptr::addr_of_mut!((*crate::value::dict_slot_item(slot)).value),
                                id,
                                &mut hash,
                                list,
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
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_list(
    _host: *const GcHost,
    mut list: *mut List,
    id: i32,
    hash: *mut *mut HashStack,
) -> bool {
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
                abort = set_ref_in_item(ptr::addr_of_mut!((*item).value), id, hash, &mut stack);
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

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_item(
    _host: *const GcHost,
    tv: *mut Value,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    // SAFETY: Forwards validated GC item marking parameters to `set_ref_in_item`.
    unsafe { set_ref_in_item(tv, id, hash, list) }
}

unsafe fn free_unref_items(id: i32) -> bool {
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

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_globals(host: *const GcHost, id: i32) -> i32 {
    // SAFETY: Global variable table is live on the editor main thread.
    unsafe {
        i32::from(reovim_gc_hash(
            host,
            hosts::reovim_gc_global_table(),
            id,
            ptr::null_mut(),
        ))
    }
}

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_vimvars(host: *const GcHost, id: i32) -> bool {
    // SAFETY: Vim variable table is live on the editor main thread.
    unsafe { reovim_gc_hash(host, hosts::reovim_gc_vim_table(), id, ptr::null_mut()) }
}

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_scripts(host: *const GcHost, id: i32) -> bool {
    // SAFETY: Script variable tables `1..=count` are live on the editor main thread.
    unsafe {
        let mut abort = false;
        for i in 1..=hosts::reovim_gc_script_count() {
            abort = abort
                || reovim_gc_hash(host, hosts::reovim_gc_script_table(i), id, ptr::null_mut());
        }
        abort
    }
}

pub unsafe fn collect(testing: bool) -> bool {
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
pub unsafe extern "C" fn reovim_gc_collect(host: *const GcHost, testing: bool) -> bool {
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
        abort = abort || reovim_gc_scripts(host, id);
        let mut buffer = (*crate::startup::globals_retired::firstbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>())
        .cast::<u8>();
        while !buffer.is_null() {
            abort = abort
                || set_ref_in_item(
                    buffer.add(BUFFER_OFFSETS[1]).cast(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            for &offset in &BUFFER_OFFSETS[2..9] {
                abort = abort
                    || callback(
                        buffer.add(offset).cast(),
                        id,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
            }
            let cpt = *buffer.add(BUFFER_OFFSETS[9]).cast::<*mut Callback>();
            if !abort && !cpt.is_null() {
                abort = abort
                    || crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_ref_cpt(
                        cpt.cast(),
                        *buffer.add(BUFFER_OFFSETS[10]).cast::<i32>(),
                        id,
                    );
            }
            buffer = *buffer.add(BUFFER_OFFSETS[0]).cast::<*mut u8>();
        }
        abort = abort || crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_ref_funcs(id);
        abort = abort || hosts::set_ref_in_opfunc(id);
        abort = abort || crate::upcalls_features::reovim_upcall_feat_tag_set_ref_in_tagfunc(id);
        abort = abort || hosts::set_ref_in_findfunc(id);
        let mut tab = hosts::first_tabpage().cast::<u8>();
        while !tab.is_null() {
            let mut window = if tab
                == (*crate::startup::globals_retired::curtab
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>())
                .cast::<u8>()
            {
                (*crate::startup::globals_retired::firstwin
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>())
                .cast::<u8>()
            } else {
                *tab.add(TAB_OFFSETS[1]).cast::<*mut u8>()
            };
            while !window.is_null() {
                abort = abort
                    || set_ref_in_item(
                        window.add(WINDOW_OFFSETS[1]).cast(),
                        id,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                window = *window.add(WINDOW_OFFSETS[0]).cast::<*mut u8>();
            }
            tab = *tab.add(TAB_OFFSETS[0]).cast::<*mut u8>();
        }
        for i in 0..hosts::reovim_gc_autocmd_count() {
            let window = hosts::reovim_gc_autocmd_window(i);
            if !window.is_null() {
                abort = abort
                    || set_ref_in_item(
                        window.add(WINDOW_OFFSETS[1]).cast(),
                        id,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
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
        let mut tab = hosts::first_tabpage().cast::<u8>();
        while !tab.is_null() {
            abort = abort
                || set_ref_in_item(
                    tab.add(TAB_OFFSETS[2]).cast(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            tab = *tab.add(TAB_OFFSETS[0]).cast::<*mut u8>();
        }
        abort = abort || reovim_gc_globals(host, id) != 0;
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
                    channel.add(CHANNEL_OFFSETS[2]).cast(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
        }
        crate::event::channel::for_each(gc_mark_channel, ptr::addr_of!(id).cast_mut().cast());
        let timers = hosts::timers.get().cast::<crate::maps::Map>();
        let timer_count = (*timers).set.hash.keys as usize;
        if timer_count > 0 {
            let slice =
                core::slice::from_raw_parts((*timers).values.cast::<*mut u8>(), timer_count);
            for &timer in slice {
                let _ = callback(
                    timer.add(TIMER_OFFSET).cast(),
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
        }
        abort = abort || userfunc::reovim_user_set_ref_in_func_args(id);
        abort = abort || reovim_gc_vimvars(host, id);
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

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_f_garbagecollect(
    _host: *const GcHost,
    args: *mut Value,
    _ret: *mut Value,
) {
    // SAFETY: Caller supplies valid Vimscript `args` on the editor main thread.
    unsafe {
        reovim_base::editor_globals::set_want_garbage_collect(true);
        if (*args).kind != UNKNOWN && TypvalRef::from_ref(&*args).get_number_or_minus_one() == 1 {
            *hosts::garbage_collect_at_exit_ptr() = true;
        }
    }
}

pub mod direct {
    use super::{HashStack, HashTable, List, ListStack, reovim_gc_hash, reovim_gc_list};

    pub unsafe fn set_ref_in_ht(table: *mut HashTable, id: i32, list: *mut *mut ListStack) -> bool {
        // SAFETY: Forwards to `reovim_gc_hash` with the canonical GC host.
        unsafe { reovim_gc_hash(crate::host_tables::gc(), table, id, list) }
    }

    pub unsafe fn set_ref_in_list_items(
        list: *mut List,
        id: i32,
        hash: *mut *mut HashStack,
    ) -> bool {
        // SAFETY: Forwards to `reovim_gc_list` with the canonical GC host.
        unsafe { reovim_gc_list(crate::host_tables::gc(), list, id, hash) }
    }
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

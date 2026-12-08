//! Iterative container marking shares the native GC stacks and allocation contract.
use super::retired::hosts;
use super::*;
use crate::value::expression::{CallbackKind, DictWatcher, Partial};
use reovim_features::safe_facade::{TypvalKind, TypvalRef};
use reovim_state::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveRef, WindowRef, buf, tab, win,
};

#[repr(C)]
pub struct HashStack {
    table: *mut HashTable,
    previous: *mut HashStack,
}

impl HashStack {
    #[inline]
    fn push(head: &mut *mut Self, table: *mut HashTable) {
        *head = Box::into_raw(Box::new(Self {
            table,
            previous: *head,
        }));
    }
}

#[repr(C)]
pub struct ListStack {
    list: *mut List,
    previous: *mut ListStack,
}

impl ListStack {
    #[inline]
    fn push(head: &mut *mut Self, list: *mut List) {
        *head = Box::into_raw(Box::new(Self {
            list,
            previous: *head,
        }));
    }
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
const BUFFER_CALLBACK_OFFSETS: [FieldOffset<BufferTag, Callback>; 7] = [
    FieldOffset::new(buf::PROMPT_CALLBACK.offset()),
    FieldOffset::new(buf::PROMPT_INTERRUPT.offset()),
    BUF_CFU_CB,
    BUF_OFU_CB,
    BUF_TSRFU_CB,
    FieldOffset::new(buf::TAGFUNC_CB.offset()),
    BUF_FFU_CB,
];
/// `offsetof(Channel, on_data)`, `on_stderr`
const CHANNEL_READER_OFFSETS: [usize; 2] = [1856, 1920];
/// `offsetof(Channel, on_exit)`
const CHANNEL_EXIT_OFFSET: usize = 1984;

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

/// Pure Safe Rust intrusive-chain traversal helper (`next` is read before `visit`).
#[inline]
fn walk_gc_chain<T>(
    mut cur: *mut T,
    next: impl Fn(*mut T) -> *mut T,
    mut visit: impl FnMut(*mut T),
) {
    while !cur.is_null() {
        let nxt = next(cur);
        visit(cur);
        cur = nxt;
    }
}

fn callback(
    cb: &Callback,
    id: i32,
    hash: Option<&mut *mut HashStack>,
    list: Option<&mut *mut ListStack>,
) -> bool {
    match CallbackKind::from_raw(cb.kind) {
        Some(CallbackKind::None | CallbackKind::Func) => false,
        Some(CallbackKind::Partial) => {
            // SAFETY: `CallbackKind::Partial` (`cb.kind == 2`) guarantees `cb.data.pointer` is active.
            let pointer = unsafe { cb.data.pointer };
            let tv = Value {
                kind: PARTIAL,
                lock: 0,
                data: Payload { pointer },
            };
            reovim_gc_item(&tv, id, hash, list)
        }
        Some(CallbackKind::Lua) => std::process::abort(),
        Some(CallbackKind::Script4 | CallbackKind::Script5) | None => unreachable!(),
    }
}

fn set_ref_in_item_dict(
    dict: Option<&mut Dict>,
    id: i32,
    hash: Option<&mut *mut HashStack>,
    mut list: Option<&mut *mut ListStack>,
) -> bool {
    let Some(dict) = dict else {
        return false;
    };
    if dict.copy_id == id {
        return false;
    }
    dict.copy_id = id;
    let Some(head) = hash else {
        let list_ptr = list.map_or(ptr::null_mut(), ptr::from_mut);
        // SAFETY: `dict.table` is live and `list_ptr` is null or a valid GC list stack.
        return unsafe { reovim_gc_hash(&raw mut dict.table, id, list_ptr) };
    };
    HashStack::push(head, &raw mut dict.table);
    // SAFETY: `dict.watchers` is an initialized circular `DictWatcher` list on the editor main thread.
    unsafe {
        let watchers_head = &raw mut dict.watchers;
        let mut cur = (*watchers_head).next;
        while cur != watchers_head {
            let watcher = cur
                .cast::<u8>()
                .wrapping_sub(core::mem::offset_of!(DictWatcher, node))
                .cast::<DictWatcher>();
            let _ = callback(&(*watcher).callback, id, Some(head), list.as_deref_mut());
            cur = (*cur).next;
        }
    }
    false
}

fn set_ref_in_item_list(
    value: Option<&mut List>,
    id: i32,
    hash: Option<&mut *mut HashStack>,
    list: Option<&mut *mut ListStack>,
) -> bool {
    let Some(value) = value else {
        return false;
    };
    if value.copy_id == id {
        return false;
    }
    value.copy_id = id;
    let value_ptr = core::ptr::from_mut(value);
    if let Some(head) = list {
        ListStack::push(head, value_ptr);
        return false;
    }
    let hash_ptr = hash.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `value_ptr` is a live `List*` and `hash_ptr` is null or a valid GC hash stack.
    unsafe { reovim_gc_list(value_ptr, id, hash_ptr) }
}

fn set_ref_in_item_partial(
    partial: Option<&mut Partial>,
    id: i32,
    mut hash: Option<&mut *mut HashStack>,
    mut list: Option<&mut *mut ListStack>,
) -> bool {
    let Some(partial) = partial else {
        return false;
    };
    if partial.copy_id == id {
        return false;
    }
    partial.copy_id = id;
    // SAFETY: `partial` is a live `Partial` whose `argv[0..argc]` are initialized `Value`s.
    let (mut abort, argv) = unsafe {
        let abort = userfunc::reovim_user_set_ref_in_func(partial.name, partial.func.cast(), id);
        let argv = if partial.argc > 0 && !partial.argv.is_null() {
            core::slice::from_raw_parts(partial.argv, partial.argc as usize)
        } else {
            &[]
        };
        (abort, argv)
    };
    if !partial.dict.is_null() {
        let tv = Value {
            kind: DICT,
            lock: 0,
            data: Payload { dict: partial.dict },
        };
        abort = abort || reovim_gc_item(&tv, id, hash.as_deref_mut(), list.as_deref_mut());
    }
    for arg in argv {
        if abort {
            break;
        }
        abort = reovim_gc_item(arg, id, hash.as_deref_mut(), list.as_deref_mut());
    }
    abort
}

pub(crate) fn reovim_gc_item(
    tv: &Value,
    id: i32,
    hash: Option<&mut *mut HashStack>,
    list: Option<&mut *mut ListStack>,
) -> bool {
    let tv_ref = TypvalRef::from_ref(tv);
    // SAFETY: `tv` is an initialized `Value` on the editor main thread; container pointers are valid.
    unsafe {
        match tv_ref.kind() {
            TypvalKind::Dict => set_ref_in_item_dict(
                tv_ref.as_dict_ptr().and_then(|p| p.as_mut()),
                id,
                hash,
                list,
            ),
            TypvalKind::List => set_ref_in_item_list(
                tv_ref.as_list_ptr().and_then(|p| p.as_mut()),
                id,
                hash,
                list,
            ),
            TypvalKind::Func => {
                userfunc::reovim_user_set_ref_in_func(tv.data.string, ptr::null_mut(), id)
            }
            TypvalKind::Partial => set_ref_in_item_partial(
                tv_ref
                    .as_partial_ptr()
                    .and_then(|p| p.cast::<Partial>().as_mut()),
                id,
                hash,
                list,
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
    let removed = crate::value::host::removed();
    let mut hash = ptr::null_mut::<HashStack>();
    let mut abort = false;
    // SAFETY: `table` is a live `HashTable` and `hash` nodes are `Box`-allocated in `set_ref_in_item_dict`.
    unsafe {
        loop {
            if !abort {
                let cap = (*table).mask + 1;
                let array = (*table).array;
                let mut todo = (*table).used;
                for idx in 0..cap {
                    if todo == 0 || abort {
                        break;
                    }
                    let slot = array.add(idx);
                    if (*slot).is_live(removed) {
                        todo -= 1;
                        abort = reovim_gc_item(
                            &(*crate::value::dict_slot_item(slot)).value,
                            id,
                            Some(&mut hash),
                            list.as_mut(),
                        );
                    }
                }
            }
            if hash.is_null() {
                break;
            }
            let node = Box::from_raw(hash);
            table = node.table;
            hash = node.previous;
        }
    }
    abort
}

/// # Safety
/// `list` is null or a live `List*` and `hash` is null or a valid GC hash stack pointer on the editor main thread.
pub unsafe fn reovim_gc_list(mut list: *mut List, id: i32, hash: *mut *mut HashStack) -> bool {
    let mut stack = ptr::null_mut::<ListStack>();
    let mut abort = false;
    // SAFETY: `list` is null or a live `List` and `stack` nodes are `Box`-allocated in `set_ref_in_item_list`.
    unsafe {
        loop {
            if !abort && !list.is_null() {
                let mut item = (*list).first;
                while !item.is_null() {
                    if reovim_gc_item(&(*item).value, id, hash.as_mut(), Some(&mut stack)) {
                        abort = true;
                        break;
                    }
                    item = (*item).next;
                }
            }
            if stack.is_null() {
                break;
            }
            let node = Box::from_raw(stack);
            list = node.list;
            stack = node.previous;
        }
    }
    abort
}

fn free_unref_items(id: i32) -> bool {
    // SAFETY: Runs on the editor main thread with exclusive access to the global GC dict/list chains.
    unsafe {
        let mut freed = false;
        *crate::value::host::in_free().cast_mut() = true;
        walk_gc_chain(
            *crate::value::host::gc_dict(),
            |d| (*d).used_next,
            |dict| {
                if is_unreachable_copy_id((*dict).copy_id, id) {
                    crate::value::reovim_tv_dict_free_contents(dict);
                    freed = true;
                }
            },
        );
        walk_gc_chain(
            *crate::value::host::gc_list(),
            |l| (*l).used_next,
            |list| {
                if is_unreachable_copy_id((*list).copy_id, id) && (*list).watch.is_null() {
                    crate::value::reovim_tv_list_free_contents(list);
                    freed = true;
                }
            },
        );
        walk_gc_chain(
            *crate::value::host::gc_dict(),
            |d| (*d).used_next,
            |dict| {
                if is_unreachable_copy_id((*dict).copy_id, id) {
                    crate::value::reovim_tv_dict_free_dict(dict);
                }
            },
        );
        walk_gc_chain(
            *crate::value::host::gc_list(),
            |l| (*l).used_next,
            |list| {
                if is_unreachable_copy_id((*list).copy_id, id) && (*list).watch.is_null() {
                    crate::value::reovim_tv_list_free_list(list);
                }
            },
        );
        *crate::value::host::in_free().cast_mut() = false;
        freed
    }
}

pub fn reovim_gc_globals(id: i32) -> i32 {
    let table = hosts::reovim_gc_global_table();
    // SAFETY: Global variable table is live on the editor main thread.
    i32::from(unsafe { reovim_gc_hash(table, id, ptr::null_mut()) })
}

pub fn reovim_gc_vimvars(id: i32) -> bool {
    let table = hosts::reovim_gc_vim_table();
    // SAFETY: Vim variable table is live on the editor main thread.
    unsafe { reovim_gc_hash(table, id, ptr::null_mut()) }
}

pub fn reovim_gc_scripts(id: i32) -> bool {
    let mut abort = false;
    for i in 1..=hosts::reovim_gc_script_count() {
        let table = hosts::reovim_gc_script_table(i);
        // SAFETY: Script variable table `i` in `1..=count` is live on the editor main thread.
        abort = abort || unsafe { reovim_gc_hash(table, id, ptr::null_mut()) };
    }
    abort
}

pub fn collect(testing: bool) -> bool {
    gc_collect_inner(testing)
}

/// # Safety
/// Host services and C-owned GC stacks satisfy the pinned marking contract.
pub unsafe extern "C" fn reovim_gc_collect(_host: *const GcHost, testing: bool) -> bool {
    gc_collect_inner(testing)
}

fn set_garbage_collect_at_exit(enabled: bool) {
    // SAFETY: Global `garbage_collect_at_exit` flag is live on the editor main thread.
    unsafe {
        *hosts::garbage_collect_at_exit_ptr() = enabled;
    }
}

fn maybe_shrink_exestack() {
    // SAFETY: `hosts::exestack` is the initialized main-thread `GArray` stack.
    unsafe {
        let stack = hosts::exestack.get().cast::<GArray>();
        if let Some(target) =
            exestack_shrink_target((*stack).len, (*stack).maxlen, (*stack).growsize)
        {
            let bytes = (*stack).itemsize as usize * target as usize;
            let resized = reovim_base::array_host::realloc((*stack).data.cast(), bytes);
            (*stack).maxlen = target;
            (*stack).data = resized.cast();
        }
    }
}

fn gc_mark_scope_tv<Tag>(
    owner: LiveRef<'_, Tag>,
    offset: FieldOffset<Tag, c_void>,
    id: i32,
) -> bool {
    let tv = owner.read(FieldOffset::<Tag, Value>::new(offset.offset()));
    reovim_gc_item(&tv, id, None, None)
}

fn gc_mark_buffer_callbacks(live_buf: LiveBuffer<'_>, id: i32) -> bool {
    let mut abort = false;
    for offset in BUFFER_CALLBACK_OFFSETS {
        let cb = live_buf.read(offset);
        abort = abort || callback(&cb, id, None, None);
    }
    abort
}

fn drain_gc_cursor(mut step: impl FnMut(*const c_void) -> *const c_void) {
    let mut cursor = step(ptr::null());
    while !cursor.is_null() {
        cursor = step(cursor);
    }
}

extern "C" fn gc_mark_channel(channel: *mut c_void, ctx: *mut c_void) {
    // SAFETY: `channel` is a live `Channel` pointer from `ChannelTable` and `ctx` points to GC `id: i32`.
    unsafe {
        let id = *ctx.cast::<i32>();
        let channel = channel.cast::<u8>();
        for offset in CHANNEL_READER_OFFSETS {
            let _ = reovim_set_ref_in_callback_reader(
                channel.add(offset).cast(),
                id,
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
        let _ = callback(
            &*channel.add(CHANNEL_EXIT_OFFSET).cast::<Callback>(),
            id,
            None,
            None,
        );
    }
}

fn gc_collect_inner(testing: bool) -> bool {
    if !testing {
        reovim_base::editor_globals::set_want_garbage_collect(false);
        reovim_base::editor_globals::set_may_garbage_collect(false);
        set_garbage_collect_at_exit(false);
    }
    maybe_shrink_exestack();
    // SAFETY: Allocates the next monotonically increasing GC copy ID on the editor main thread.
    let id = unsafe { super::retired::get_copyID() };
    let mut abort = userfunc::reovim_user_set_ref_in_previous_funccal(id);
    abort = abort || reovim_gc_scripts(id);
    for live_buf in crate::value::window::host::buffers_live_iter() {
        abort = abort || gc_mark_scope_tv(live_buf, buf::SCOPE_VARIABLE, id);
        abort = abort || gc_mark_buffer_callbacks(live_buf, id);
        let cpt = live_buf.read(BUF_CPT_CB);
        if !abort && !cpt.is_null() {
            let cpt_count = live_buf.read(BUF_CPT_COUNT);
            // SAFETY: `cpt` is a non-null array of `cpt_count` completion callbacks on `live_buf`.
            let cpt_abort = unsafe {
                crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_ref_cpt(
                    cpt.cast(),
                    cpt_count,
                    id,
                )
            };
            abort |= cpt_abort;
        }
    }
    if !abort {
        // SAFETY: Completion callback list is initialized on the editor main thread.
        abort = unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_ref_funcs(id) };
    }
    if !abort {
        // SAFETY: `opfunc` global state is initialized on the editor main thread.
        abort = unsafe { hosts::set_ref_in_opfunc(id) };
    }
    if !abort {
        // SAFETY: `tagfunc` global state is initialized on the editor main thread.
        abort = unsafe { crate::upcalls_features::reovim_upcall_feat_tag_set_ref_in_tagfunc(id) };
    }
    if !abort {
        // SAFETY: `findfunc` global state is initialized on the editor main thread.
        abort = unsafe { hosts::set_ref_in_findfunc(id) };
    }
    let curtab = crate::value::window::host::curtab_live();
    for live_tab in crate::value::window::host::tabpages_live_iter() {
        let first_win = if curtab.is_some_and(|ct| ct == live_tab) {
            crate::value::window::host::firstwin_live()
        } else {
            live_tab.first_win()
        };
        for live_win in core::iter::successors(first_win, |w| w.next()) {
            abort = abort || gc_mark_scope_tv(live_win, win::WINVAR, id);
        }
    }
    for i in 0..hosts::reovim_gc_autocmd_count() {
        if let Some(win_ref) = WindowRef::from_raw(hosts::reovim_gc_autocmd_window(i).cast()) {
            // SAFETY: `reovim_gc_autocmd_window(i)` returns a live `win_T*` on the main thread.
            let live_win = unsafe { win_ref.as_live() };
            abort = abort || gc_mark_scope_tv(live_win, win::WINVAR, id);
        }
    }
    drain_gc_cursor(|c| {
        // SAFETY: Main-thread register iterator yields null or the next opaque register cursor.
        unsafe { hosts::reovim_gc_register_next(c) }
    });
    drain_gc_cursor(|c| {
        // SAFETY: Main-thread mark iterator yields null or the next opaque mark cursor.
        unsafe { hosts::reovim_gc_mark_next(c) }
    });
    for live_tab in crate::value::window::host::tabpages_live_iter() {
        abort = abort || gc_mark_scope_tv(live_tab, tab::WINVAR, id);
    }
    abort = abort || reovim_gc_globals(id) != 0;
    abort = abort || userfunc::reovim_user_set_ref_in_call_stack(id);
    abort = abort || userfunc::reovim_user_set_ref_in_functions(id);
    // SAFETY: Iterates live channels on the editor main thread, passing `&id` as callback cookie.
    unsafe {
        crate::event::channel::for_each(gc_mark_channel, ptr::addr_of!(id).cast_mut().cast());
    }
    super::timer::for_each_timer_callback(|cb| {
        let _ = callback(cb, id, None, None);
    });
    abort = abort || userfunc::reovim_user_set_ref_in_func_args(id);
    abort = abort || reovim_gc_vimvars(id);
    if !abort {
        // SAFETY: Quickfix stack state is initialized on the editor main thread.
        abort = unsafe { crate::upcalls_features::reovim_upcall_feat_qf_set_ref_in_quickfix(id) };
    }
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

pub(crate) fn reovim_f_garbagecollect(args: &mut [Value], _ret: &mut Value) {
    reovim_base::editor_globals::set_want_garbage_collect(true);
    if let Some(arg0) = args.first()
        && TypvalRef::from_ref(arg0).get_number_or_minus_one() == 1
    {
        set_garbage_collect_at_exit(true);
    }
}

pub mod direct {
    pub use super::{reovim_gc_hash as set_ref_in_ht, reovim_gc_list as set_ref_in_list_items};
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{CallbackPayload, ScalarSnapshot};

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

    #[test]
    fn callback_none_and_func_do_not_abort() {
        for kind in [CallbackKind::None, CallbackKind::Func] {
            let cb = Callback {
                data: CallbackPayload {
                    pointer: ptr::null_mut(),
                },
                kind: kind as i32,
            };
            assert!(!callback(&cb, 4, None, None));
        }
    }

    #[test]
    fn gc_item_skips_scalars_and_null_containers() {
        for tv in [
            Value::unknown(),
            Value::from_scalar(ScalarSnapshot::Number(42), 0),
            Value::from_scalar(ScalarSnapshot::Float(1.5), 0),
            Value::from_scalar(ScalarSnapshot::Bool(1), 0),
            Value::from_scalar(ScalarSnapshot::NullContainer(DICT), 0),
            Value::from_scalar(ScalarSnapshot::NullContainer(LIST), 0),
            Value {
                kind: PARTIAL,
                lock: 0,
                data: Payload {
                    pointer: ptr::null_mut(),
                },
            },
        ] {
            assert!(!reovim_gc_item(&tv, 4, None, None));
        }
    }

    #[test]
    fn walk_gc_chain_handles_empty_chain() {
        walk_gc_chain::<i32>(ptr::null_mut(), |_| unreachable!(), |_| unreachable!());
    }
}

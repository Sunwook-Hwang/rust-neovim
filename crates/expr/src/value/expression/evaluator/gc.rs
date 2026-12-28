//! The garbage collection: marks the containers that something leads to, and frees the others.
use super::retired::hosts;
use super::scope::VarScope;
use super::*;
use crate::value::TypedPayload;
use crate::value::expression::Partial;
use crate::value::window::scope_vars;
use core::cell::Cell;
use reovim_base::arena::TabpageId;
use reovim_features::safe_facade::TypvalRef;
use reovim_state::typed_refs::{BufferTag, FieldOffset, LiveBuffer, LiveRef, WindowRef, buf, win};

/// The containers that were marked and whose values are still to be looked at.
struct Marking<'a> {
    id: i32,
    dicts: Vec<&'a Dict>,
    lists: Vec<&'a List>,
}

impl<'a> Marking<'a> {
    const fn new(id: i32) -> Self {
        Self {
            id,
            dicts: Vec::new(),
            lists: Vec::new(),
        }
    }

    /// Marks the container in `value`, which is new then.
    fn value(&mut self, value: &'a Value) {
        match value.kind {
            DICT => {
                if let Some(dict) = value.as_dict() {
                    self.dict(dict);
                }
            }
            LIST => {
                if let Some(list) = value.as_list()
                    && self.is_new(&list.copy_id)
                {
                    self.lists.push(list);
                }
            }
            FUNC => {
                if let Some(name) = value.as_text() {
                    userfunc::set_ref_in_named_func(name, self.id);
                }
            }
            PARTIAL => {
                if let Some(partial) = value.as_partial() {
                    self.partial(partial);
                }
            }
            _ => {}
        }
    }

    fn is_new(&self, copy_id: &Cell<i32>) -> bool {
        copy_id.replace(self.id) != self.id
    }

    fn dict(&mut self, dict: &'a Dict) {
        if self.is_new(&dict.copy_id) {
            self.dicts.push(dict);
        }
    }

    fn partial(&mut self, partial: &'a Partial) {
        if !self.is_new(&partial.copy_id) {
            return;
        }
        match &partial.function {
            PartialFunction::Named(name) => {
                userfunc::set_ref_in_named_func(name.as_cstr(), self.id);
            }
            PartialFunction::Bound(function) => {
                userfunc::set_ref_in_func_scoped(function, self.id);
            }
        }
        if let Some(dict) = &partial.dict {
            self.dict(dict);
        }
        for arg in &partial.args {
            self.value(arg);
        }
    }

    fn callback(&mut self, callback: &'a Callback) {
        match callback {
            Callback::None | Callback::Func(_) => {}
            Callback::Partial(partial) => self.partial(partial),
            Callback::Lua(_) => std::process::abort(),
            Callback::Native(_) => unreachable!(),
        }
    }

    fn items(&mut self, dict: &'a Dict) {
        for (item, _) in dict.items() {
            self.value(&item.value);
        }
    }

    /// Looks at the values of what was marked, until nothing new turns up.
    fn finish(mut self) {
        loop {
            if let Some(dict) = self.dicts.pop() {
                self.items(dict);
                for watcher in dict.watchers() {
                    self.callback(&watcher.callback);
                }
            } else if let Some(list) = self.lists.pop() {
                for value in list.iter() {
                    self.value(value);
                }
            } else {
                return;
            }
        }
    }
}

/// Marks what `value` leads to with `id`.
pub(crate) fn mark(value: &Value, id: i32) {
    let mut marking = Marking::new(id);
    marking.value(value);
    marking.finish();
}

/// Marks what the items of `dict` lead to, but not `dict`, which is the one of a scope.
fn mark_items(dict: &Dict, id: i32) {
    let mut marking = Marking::new(id);
    marking.items(dict);
    marking.finish();
}

/// Marks what `callback` refers to.
pub(crate) fn mark_callback(callback: &Callback, id: i32) {
    let mut marking = Marking::new(id);
    marking.callback(callback);
    marking.finish();
}

pub type GcHost = u8;

/// `offsetof(Channel, on_data)`, `on_stderr`
const CHANNEL_READER_OFFSETS: [usize; 2] = reovim_state::event::channel_facade::READERS;
/// `offsetof(Channel, on_exit)`
const CHANNEL_EXIT_OFFSET: usize = reovim_state::event::channel_facade::EXIT_CALLBACK;

/// Pure Safe Rust check: two GC copy IDs match iff their upper bits (ignoring bit 0) match.
#[inline]
const fn is_unreachable_copy_id(item_copy_id: i32, current_id: i32) -> bool {
    (item_copy_id & !1) != (current_id & !1)
}

fn mark_callback_reader(reader: &CallbackReader, id: i32) {
    mark_callback(&reader.callback, id);
    mark(&Value::new(TypedPayload::Dict(reader.dict.ptr())), id);
}

pub fn collect(testing: bool) -> bool {
    gc_collect_inner(testing)
}

/// Marks the variables of a buffer, a window or a tab page.
fn mark_scope(scope: Option<OwnedDict>, id: i32) {
    if let Some(scope) = scope {
        mark(&scope.as_value(), id);
    }
}

extern "C" fn gc_mark_channel(channel: *mut c_void, ctx: *mut c_void) {
    // SAFETY: `channel` is a live `Channel` pointer from `ChannelTable` and `ctx` points to GC `id: i32`.
    unsafe {
        let id = *ctx.cast::<i32>();
        let channel = channel.cast::<u8>();
        for offset in CHANNEL_READER_OFFSETS {
            mark_callback_reader(&*channel.add(offset).cast::<CallbackReader>(), id);
        }
        mark_callback(&*channel.add(CHANNEL_EXIT_OFFSET).cast::<Callback>(), id);
    }
}

fn gc_collect_inner(testing: bool) -> bool {
    if !testing {
        reovim_base::editor_globals::set_want_garbage_collect(false);
        reovim_base::editor_globals::set_may_garbage_collect(false);
        reovim_base::editor_globals::set_garbage_collect_at_exit(false);
    }
    crate::value::execution_stack::shrink();
    let id = super::next_copy_id();
    userfunc::mark_kept_calls(id);
    for script in 1..=crate::value::script_table::count() {
        if let Some(variables) = crate::value::script_table::variables(script) {
            mark_items(&variables, id);
        }
    }
    for live_buf in crate::value::window::host::buffers_live_iter() {
        mark_scope(scope_vars::of_buffer(live_buf), id);
    }
    crate::option_callbacks::any(|callback| {
        mark_callback(callback, id);
        false
    });
    for live_win in reovim_base::live_state::all_windows() {
        mark_scope(scope_vars::of_window(live_win), id);
    }
    for i in 0..hosts::reovim_gc_autocmd_count() {
        if let Some(win_ref) = WindowRef::from_raw(hosts::reovim_gc_autocmd_window(i).cast()) {
            // SAFETY: `reovim_gc_autocmd_window(i)` returns a live `win_T*` on the main thread.
            let live_win = unsafe { win_ref.as_live() };
            mark_scope(scope_vars::of_window(live_win), id);
        }
    }
    for live_tab in TabpageId::all() {
        mark_scope(scope_vars::of_tab(live_tab), id);
    }
    if let Some(globals) = VarScope::Global.dict() {
        globals.with(|globals| mark_items(globals, id));
    }
    userfunc::mark_running_calls(id);
    userfunc::mark_functions(id);
    // SAFETY: Iterates live channels on the editor main thread, passing `&id` as callback cookie.
    unsafe {
        crate::event::channel::for_each(gc_mark_channel, ptr::addr_of!(id).cast_mut().cast());
    }
    super::timer::for_each_timer_callback(|callback| mark_callback(callback, id));
    userfunc::mark_exposed_arguments(id);
    if let Some(vim) = VarScope::Vim.dict() {
        vim.with(|vim| mark_items(vim, id));
    }
    crate::upcalls_features::reovim_upcall_feat_qf_set_ref_in_quickfix(id);
    let freed =
        crate::value::chain::free_unreachable(|copy_id| is_unreachable_copy_id(copy_id, id));
    userfunc::reovim_user_free_unref_funccal(id, i32::from(testing)) || freed
}

pub fn reovim_f_garbagecollect(args: &mut [Value], _ret: &mut Value) {
    reovim_base::editor_globals::set_want_garbage_collect(true);
    if let Some(arg0) = args.first()
        && TypvalRef::from_ref(arg0).get_number_or_zero() == 1
    {
        reovim_base::editor_globals::set_garbage_collect_at_exit(true);
    }
}

/// Whether the List or Dict in `value` is in itself, at any depth.
pub fn contains_itself(value: &Value) -> bool {
    let id = next_copy_id();
    match value.kind {
        DICT => value.as_dict().is_some_and(|dict| {
            mark_items(dict, id);
            dict.copy_id.get() == id
        }),
        LIST => value.as_list().is_some_and(|list| {
            for value in list.iter() {
                mark(value, id);
            }
            list.copy_id.get() == id
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{FuncName, ScalarSnapshot};

    #[test]
    fn copy_id_reachability_ignores_lowest_bit() {
        assert!(!is_unreachable_copy_id(4, 4));
        assert!(!is_unreachable_copy_id(4, 5));
        assert!(!is_unreachable_copy_id(5, 4));
        assert!(is_unreachable_copy_id(2, 4));
        assert!(is_unreachable_copy_id(6, 4));
    }

    #[test]
    fn a_callback_by_name_marks_nothing() {
        for callback in [Callback::None, Callback::Func(FuncName::new(c"F"))] {
            let mut marking = Marking::new(4);
            marking.callback(&callback);
            assert!(marking.dicts.is_empty() && marking.lists.is_empty());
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
            Value::new(TypedPayload::Partial(ptr::null_mut())),
        ] {
            let mut marking = Marking::new(4);
            marking.value(&tv);
            assert!(marking.dicts.is_empty() && marking.lists.is_empty());
        }
    }
}

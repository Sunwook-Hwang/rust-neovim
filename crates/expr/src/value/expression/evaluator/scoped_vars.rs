//! `getbufvar()`, `getwinvar()`, `gettabvar()` and their setters: variables and options of a
//! buffer, window or tab page other than the current one.
use super::*;
use crate::value::window::{SwitchWin, find_win_by_nr_live_view, host};
use reovim_features::safe_facade::TypvalRef;
use reovim_state::typed_refs::{
    BufferRef, FieldOffset, LiveBuffer, LiveRef, LiveTabpage, LiveWindow, TabpageRef, buf, tab, win,
};

/// The object whose variable or option is read.
#[derive(Clone, Copy)]
enum Scope<'a> {
    Buffer(LiveBuffer<'a>),
    Window(LiveWindow<'a>),
    Tab(LiveTabpage<'a>),
}

/// The value of a scope's own dictionary item: a Dictionary holding its variables.
fn scope_dict_value<Tag>(owner: LiveRef<'_, Tag>, item: FieldOffset<Tag, c_void>) -> Value {
    owner.read(FieldOffset::<Tag, Value>::new(item.offset()))
}

impl Scope<'_> {
    fn variables(self) -> Value {
        match self {
            Self::Buffer(b) => scope_dict_value(b, buf::SCOPE_VARIABLE),
            Self::Window(w) => scope_dict_value(w, win::WINVAR),
            Self::Tab(t) => scope_dict_value(t, tab::WINVAR),
        }
    }

    /// Stores the variable `name` in `ret`, or the whole scope dictionary for an empty name.
    fn copy_variable(self, name: &CStr, ret: &mut Value) -> bool {
        let variables = self.variables();
        if name.is_empty() {
            safe_tv::copy_temporary(&variables, ret);
            return true;
        }
        let item = safe_tv::dict_ref(&variables).and_then(|d| d.find_item(name.to_bytes()));
        if let Some(item) = item {
            safe_tv::copy_temporary(&item.value, ret);
        }
        item.is_some()
    }

    /// Stores the option `&option` in `ret`, or all local options for a bare `&`.
    fn copy_option(self, e: &EvaluatorFrame, option: &CStr, ret: &mut Value) -> bool {
        let _current = match self {
            Self::Buffer(b) => Some(CurrentBuffer::switch(b.raw())),
            Self::Window(_) | Self::Tab(_) => None,
        };
        if option.to_bytes() == b"&" {
            let for_buffer = matches!(self, Self::Buffer(_));
            // SAFETY: the current buffer and window are live; the result is a new Dictionary or null.
            let dict = unsafe { crate::options::reovim_get_winbuf_options(i32::from(for_buffer)) };
            if dict.is_null() {
                return false;
            }
            let options = Value {
                kind: DICT,
                lock: 0,
                data: Payload { dict },
            };
            options.clone_into(ret);
            return true;
        }
        let mut name = option.as_ptr().cast::<u8>();
        // SAFETY: `name` points into the NUL-terminated `option`, and `ret` is a live value.
        unsafe { parser::eval_option(e, &mut name, ret, true) != 0 }
    }

    /// The value `name` has in this scope, stored in `ret`. False if there is none.
    fn copy_named(self, e: &EvaluatorFrame, name: &CStr, ret: &mut Value) -> bool {
        // "t:" has no options: there "&name" is an ordinary, never existing variable.
        if strip_option_prefix(name).is_some() && !matches!(self, Self::Tab(_)) {
            self.copy_option(e, name, ret)
        } else {
            self.copy_variable(name, ret)
        }
    }
}

/// Makes a buffer current without entering it; the previous one is current again on drop.
struct CurrentBuffer(Option<BufferRef>);

impl CurrentBuffer {
    fn switch(target: BufferRef) -> Self {
        let previous = host::curbuf_live().map(LiveBuffer::raw);
        host::set_current_buffer(Some(target));
        Self(previous)
    }
}

impl Drop for CurrentBuffer {
    fn drop(&mut self) {
        host::set_current_buffer(self.0);
    }
}

/// Enters a buffer through a window that shows it, or the autocommand window; left on drop.
struct AutocmdBuffer(AutoCommandSave);

impl AutocmdBuffer {
    fn enter(target: LiveBuffer<'_>) -> Self {
        let mut saved = empty_autocmd_save();
        // SAFETY: `target` is a live buffer and `saved` receives the state `drop` restores.
        unsafe { eval_host::prepare_buffer(&mut saved, target.as_ptr()) };
        Self(saved)
    }
}

impl Drop for AutocmdBuffer {
    fn drop(&mut self) {
        // SAFETY: `self.0` was filled by `prepare_buffer` in `enter` and is restored once.
        unsafe { eval_host::restore_buffer(&mut self.0) };
    }
}

/// Runs `f` with `window` of `tab` current, switching without display updates or autocommands
/// if it is not the current one. `None` if the switch failed.
fn in_window<R>(
    window: LiveWindow<'_>,
    tab: Option<LiveTabpage<'_>>,
    f: impl FnOnce() -> R,
) -> Option<R> {
    struct Restore(SwitchWin);
    impl Drop for Restore {
        fn drop(&mut self) {
            crate::value::window::restore_win_live(&mut self.0, true);
        }
    }
    if tab == host::curtab_live() && Some(window) == host::curwin_live() {
        return Some(f());
    }
    let mut saved = Restore(SwitchWin::default());
    let switched =
        crate::value::window::switch_win_live(&mut saved.0, Some(window.raw()), tab, true) != 0;
    switched.then(f)
}

/// Runs `lookup` with errors suppressed; it leaves its result in `ret`. Without a result `ret`
/// becomes `default`, or an empty string.
fn value_or_default(
    default: Option<&Value>,
    ret: &mut Value,
    lookup: impl FnOnce(&mut Value) -> bool,
) {
    let _emsg_off = EmsgOffGuard::enter();
    ret.kind = STRING;
    ret.data.string = ptr::null_mut();
    if !lookup(ret)
        && let Some(default) = default
    {
        safe_tv::copy_temporary(default, ret);
    }
}

fn tab_argument<'a>(arg: &Value) -> Option<LiveTabpage<'a>> {
    crate::value::window::find_tabpage_live(safe_tv::get_number(arg) as i32)
}

fn window_argument<'a>(arg: &Value, tab: Option<LiveTabpage<'a>>) -> Option<LiveWindow<'a>> {
    find_win_by_nr_live_view(
        TypvalRef::from_ref(arg).get_number_or_minus_one() as i32,
        tab,
    )
}

fn window_value(tab: Option<LiveTabpage<'_>>, window: &Value, rest: &[Value], ret: &mut Value) {
    let window = window_argument(window, tab);
    let mut buf = [0u8; 65];
    let name = rest
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut buf));
    value_or_default(rest.get(1), ret, |ret| {
        let (Some(name), Some(window), true) = (name, window, tab.is_some()) else {
            return false;
        };
        let e = EvaluatorFrame::new();
        in_window(window, tab, || {
            Scope::Window(window).copy_named(&e, name, ret)
        })
        .unwrap_or(false)
    });
}

pub(crate) fn reovim_f_getwinvar(args: &mut [Value], ret: &mut Value) {
    if let [window, rest @ ..] = args {
        window_value(host::curtab_live(), window, rest, ret);
    }
}

pub(crate) fn reovim_f_gettabwinvar(args: &mut [Value], ret: &mut Value) {
    if let [tab, window, rest @ ..] = args {
        window_value(tab_argument(tab), window, rest, ret);
    }
}

pub(crate) fn reovim_f_getbufvar(args: &mut [Value], ret: &mut Value) {
    let [buffer, name, rest @ ..] = args else {
        return;
    };
    let mut buf = [0u8; 65];
    let name = safe_tv::get_string_buf(name, &mut buf);
    let buffer = buffer_builtins::reovim_tv_get_buf_from_arg(buffer);
    value_or_default(rest.first(), ret, |ret| {
        let (Some(name), Some(buffer)) = (name, buffer) else {
            return false;
        };
        Scope::Buffer(buffer).copy_named(&EvaluatorFrame::new(), name, ret)
    });
}

pub(crate) fn reovim_f_gettabvar(args: &mut [Value], ret: &mut Value) {
    let [tab, name, rest @ ..] = args else {
        return;
    };
    let mut buf = [0u8; 65];
    let name = safe_tv::get_string_buf(name, &mut buf);
    let tab = tab_argument(tab);
    // The first window of the current tab page is not stored in the tab page itself.
    let window = tab.and_then(|t| {
        t.first_win()
            .filter(|_| tab != host::curtab_live())
            .or_else(host::firstwin_live)
    });
    value_or_default(rest.first(), ret, |ret| {
        let (Some(name), Some(live_tab), Some(window)) = (name, tab, window) else {
            return false;
        };
        let e = EvaluatorFrame::new();
        in_window(window, tab, || {
            Scope::Tab(live_tab).copy_named(&e, name, ret)
        })
        .unwrap_or(false)
    });
}

/// Sets `x:name`, `x` being the current buffer, window or tab page.
fn set_scoped_variable(scope: u8, name: &CStr, value: &mut Value) {
    let mut stack = [0u8; 128];
    let mut heap = Vec::new();
    let full = format_scoped_var_name(scope, name.to_bytes(), &mut stack, &mut heap);
    // SAFETY: `full` is backed by a live NUL-terminated buffer of length `full.len()` across `set_var`.
    unsafe { eval_host::set_var(full.as_ptr(), full.len(), value, true) };
}

fn set_window_value(tab: Option<LiveTabpage<'_>>, args: &mut [Value]) {
    let [window, name, value, ..] = args else {
        return;
    };
    let window = window_argument(window, tab);
    let mut buf = [0u8; 65];
    let (Some(name), Some(window)) = (safe_tv::get_string_buf(name, &mut buf), window) else {
        return;
    };
    in_window(window, tab, || match strip_option_prefix(name) {
        Some(option) => set_option_from_tv(&EvaluatorFrame::new(), option, value),
        None => set_scoped_variable(b'w', name, value),
    });
}

pub(crate) fn reovim_f_setwinvar(args: &mut [Value], _ret: &mut Value) {
    if !safe_tv::is_secure() {
        set_window_value(host::curtab_live(), args);
    }
}

pub(crate) fn reovim_f_settabwinvar(args: &mut [Value], _ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    if let [tab, rest @ ..] = args {
        set_window_value(tab_argument(tab), rest);
    }
}

pub(crate) fn reovim_f_setbufvar(args: &mut [Value], _ret: &mut Value) {
    let [buffer, name, value, ..] = args else {
        return;
    };
    if safe_tv::is_secure() || !crate::value::expression::check_str_or_nr_val(buffer) {
        return;
    }
    let mut buf = [0u8; 65];
    let Some(name) = safe_tv::get_string_buf(name, &mut buf) else {
        return;
    };
    let Some(buffer) = buffer_builtins::reovim_tv_get_buf(buffer, 0) else {
        return;
    };
    if let Some(option) = strip_option_prefix(name) {
        let _entered = AutocmdBuffer::enter(buffer);
        set_option_from_tv(&EvaluatorFrame::new(), option, value);
    } else {
        let _current = CurrentBuffer::switch(buffer.raw());
        set_scoped_variable(b'b', name, value);
    }
}

pub(crate) fn reovim_f_settabvar(args: &mut [Value], _ret: &mut Value) {
    let [target, name, value, ..] = args else {
        return;
    };
    if safe_tv::is_secure() {
        return;
    }
    let target = tab_argument(target);
    let mut buf = [0u8; 65];
    let (Some(name), Some(target)) = (safe_tv::get_string_buf(name, &mut buf), target) else {
        return;
    };
    let original = host::curtab_live().map(LiveTabpage::raw);
    let last_used = TabpageRef::from_raw(host::lastused_tabpage_ptr());
    host::goto_tabpage_live(target, false, false);
    set_scoped_variable(b't', name, value);
    // Setting the variable can run a dictionary watcher that closes either tab page.
    let still_open =
        |tab: Option<TabpageRef>| host::tabpages_live_iter().find(|t| Some(t.raw()) == tab);
    if let Some(original) = still_open(original) {
        host::goto_tabpage_live(original, false, false);
        if still_open(last_used).is_some() {
            host::set_lastused_tabpage(last_used);
        }
    }
}

//! Native callbacks for the `_defaults` autocmds (`defaults.lua` L542-1106) in Steel mode.
//!
//! Each [`AutocmdAction::Callback`] tag in [`crate::runtime_rs::defaults::autocmds`] maps to an
//! [`Installer`] that registers the autocmd with a Rust closure and runs any startup side effect
//! the Lua block runs next to it (the OSC 11 / DECRQSS / XTGETTCAP terminal queries). API calls go
//! through the Lua internal channel so option `last_set_sid` matches `vim.o` in Lua mode.

use core::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use crate::api::autocmd::{AutocmdOptions, create_autocmd, del_autocmd};
use crate::runtime_rs::defaults::autocmds::{
    AutocmdSpec, is_shell_exit_ok, osc_color_reply, terminal_exit_message_for_channel,
};
use crate::runtime_rs::defaults::termresponse::{
    DECRQSS_PROBE_RGB, DecrqssVerdict, OSC11_DSR_QUERY, decrqss_probe_query,
    decrqss_truecolor_verdict, format_osc_progress, is_dark_rgb, parse_color, parse_osc11,
    parse_xtgettcap_reply, xtgettcap_query,
};
use crate::runtime_rs::lsp::api::{self, int};
use crate::runtime_rs::uv;
use crate::script::{AutocmdEvent, NativeEvent, NativeResult, Object, ScriptFn, native};

/// What the host learned about the attached UI before the autocmds are installed.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TtyInfo {
    /// `ui.rgb` of the first UI with `stdout_tty` (`defaults.lua` L790-797).
    pub(super) rgb: bool,
}

/// Registers one default autocmd (and its startup side effects) natively.
pub(super) type Installer = fn(&AutocmdSpec, TtyInfo);

/// The native installer for a callback tag, `None` for an unknown tag.
pub(super) fn installer(tag: &str) -> Option<Installer> {
    Some(match tag {
        "vim._core.log.check_log_file" => install_log_check,
        "defaults.enable_ctx_menu" => install_ctx_menu,
        "defaults.terminal_autoclose" => install_terminal_autoclose,
        "defaults.terminal_exitmsg" => install_terminal_exitmsg,
        "defaults.terminal_osc_color" => install_terminal_osc_color,
        "defaults.terminal_osc133_prompt" => install_terminal_osc133_prompt,
        "defaults.terminal_open" => install_terminal_open,
        "defaults.swapfile_exists" => install_swapfile_exists,
        "defaults.tty_osc11_background" => install_osc11_background,
        "defaults.tty_osc11_cleanup" => install_osc11_cleanup,
        "defaults.tty_decrqss_truecolor" => install_truecolor,
        "defaults.progress_osc9_4" => install_progress,
        _ => return None,
    })
}

const SID_LUA: i64 = -8;
const EXITMSG_NS: &str = "nvim.terminal.exitmsg";
const PROMPT_NS: &str = "nvim.terminal.prompt";

thread_local! {
    static OSC11_AUTOCMD: Cell<Option<i64>> = const { Cell::new(None) };
    static DID_DSR_RESPONSE: Cell<bool> = const { Cell::new(false) };
}

// ---- small API helpers -------------------------------------------------------------------

fn call(name: &str, args: &[Object]) -> Object {
    api::call(name, args).unwrap_or(Object::Nil)
}

fn field<'a>(obj: &'a Object, key: &str) -> Option<&'a Object> {
    match obj {
        Object::Dict(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

fn str_of(obj: Option<&Object>) -> &str {
    match obj {
        Some(Object::Str(s)) => s,
        _ => "",
    }
}

fn s(v: &str) -> Object {
    Object::Str(v.to_owned())
}

fn dict(pairs: &[(&str, Object)]) -> Object {
    Object::Dict(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
    )
}

fn sequence(ev: &AutocmdEvent) -> &str {
    str_of(field(&ev.data, "sequence"))
}

fn vvar(name: &str) -> Object {
    call("nvim_get_vvar", &[s(name)])
}

fn buf_opt(buf: i32, name: &str) -> Object {
    api::buf_option(i64::from(buf), name).unwrap_or(Object::Nil)
}

fn global_opt(name: &str) -> Object {
    api::global_option(name).unwrap_or(Object::Nil)
}

fn set_global_opt(name: &str, value: Object) {
    let _ = api::call(
        "nvim_set_option_value",
        &[s(name), value, Object::Dict(Vec::new())],
    );
}

fn namespace(name: &str) -> i64 {
    int(&call("nvim_create_namespace", &[s(name)]))
}

fn ui_send(content: &str) {
    let _ = api::call("nvim_ui_send", &[s(content)]);
}

/// `vim.notify(msg, WARN, opts)` as the default `vim.notify` renders it, without entering Lua.
fn warn(msg: &str, truncate: bool) {
    let mut opts = vec![("err".to_owned(), Object::Bool(false))];
    if truncate {
        opts.push(("_truncate".to_owned(), Object::Bool(true)));
    }
    let _ = api::call(
        "nvim_echo",
        &[
            Object::Array(vec![Object::Array(vec![s(msg), s("WarningMsg")])]),
            Object::Bool(true),
            Object::Dict(opts),
        ],
    );
}

/// `vim.defer_fn(f, ms)`: a one-shot timer that runs `f` on the main loop.
fn defer(ms: u64, f: impl FnOnce() + 'static) {
    let _ = uv::timer_once(ms, move || {
        let _ = uv::schedule(f);
    });
}

fn autocmd(
    event: &str,
    opts: AutocmdOptions<'_>,
    f: impl Fn(&AutocmdEvent) -> NativeResult + 'static,
) -> Option<i64> {
    let cb = native::register(move |ev: &NativeEvent<'_>| match ev {
        NativeEvent::Autocmd(ev) => f(ev),
        _ => NativeResult::Keep,
    });
    create_autocmd(&[event], opts, ScriptFn::native(cb)).ok()
}

pub(super) fn from_spec(
    spec: &AutocmdSpec,
    f: impl Fn(&AutocmdEvent) -> NativeResult + 'static,
) -> Option<i64> {
    let patterns: Vec<&str> = spec.pattern.into_iter().collect();
    let opts = AutocmdOptions {
        group: spec.group.map(|g| Object::Str(g.to_owned())),
        pattern: &patterns,
        buffer: None,
        desc: spec.desc,
        once: spec.once,
        nested: spec.nested,
    };
    autocmd(spec.event, opts, f)
}

fn run_ex(cmd: &str) {
    let _ = api::command(cmd);
}

// ---- log check (`vim._core.log.check_log_file`) ------------------------------------------

fn install_log_check(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |_| {
        check_log_file();
        NativeResult::Keep
    });
}

/// `require('vim._core.log').check_log_file()`.
pub(super) fn check_log_file() {
    if str_of(Some(&call(
        "nvim_call_function",
        &[s("mode"), Object::Array(Vec::new())],
    ))) == "c"
    {
        return;
    }
    let Ok(wanted) = std::env::var("__NVIM_LOG_FILE_WANT") else {
        return;
    };
    let actual = std::env::var("NVIM_LOG_FILE").unwrap_or_default();
    let msg = if actual.is_empty() {
        format!("log: {wanted:?} not accessible, logging disabled (stderr)")
    } else if actual != wanted {
        format!("log: {wanted:?} not accessible, logging to: {actual:?}")
    } else {
        return;
    };
    defer(100, move || warn(&msg, false));
}

// ---- nvim.popupmenu / nvim.cmdwin ----------------------------------------------------------

fn install_ctx_menu(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |_| {
        super::defaults::run_steel("(defaults/popupmenu-enable)");
        NativeResult::Keep
    });
}

// ---- nvim.terminal ---------------------------------------------------------------------------

fn term_close_status() -> i64 {
    int(field(&vvar("event"), "status").unwrap_or(&Object::Nil))
}

fn install_terminal_autoclose(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |ev| {
        if term_close_status() != 0 {
            return NativeResult::Keep;
        }
        let channel = int(&buf_opt(ev.buf, "channel"));
        let info = call("nvim_get_chan_info", &[Object::Int(channel)]);
        let argv: Vec<&str> = match field(&info, "argv") {
            Some(Object::Array(items)) => items.iter().map(|a| str_of(Some(a))).collect(),
            _ => Vec::new(),
        };
        if is_shell_exit_ok(0, &argv, str_of(Some(&global_opt("shell")))) {
            let _ = api::call(
                "nvim_buf_delete",
                &[
                    Object::Int(i64::from(ev.buf)),
                    dict(&[("force", Object::Bool(true))]),
                ],
            );
        }
        NativeResult::Keep
    });
}

fn set_terminal_exitmsg(buf: i32, msg: &str, pos: i64) {
    let _ = api::call(
        "nvim_buf_set_extmark",
        &[
            Object::Int(i64::from(buf)),
            Object::Int(namespace(EXITMSG_NS)),
            Object::Int(pos),
            Object::Int(0),
            dict(&[
                (
                    "virt_text",
                    Object::Array(vec![Object::Array(vec![s(msg)])]),
                ),
                ("virt_text_pos", s("overlay")),
            ]),
        ],
    );
}

fn install_terminal_exitmsg(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |ev| {
        let buf = ev.buf;
        if !call("nvim_buf_is_valid", &[Object::Int(i64::from(buf))]).is_truthy() {
            return NativeResult::Keep;
        }
        let pos = int(field(&ev.data, "pos").unwrap_or(&Object::Nil));
        let marks = call(
            "nvim_buf_get_extmarks",
            &[
                Object::Int(i64::from(buf)),
                Object::Int(namespace(EXITMSG_NS)),
                Object::Int(0),
                Object::Int(-1),
                Object::Dict(Vec::new()),
            ],
        );
        let has_exitmsg = matches!(&marks, Object::Array(items) if !items.is_empty());
        let channel = u64::try_from(int(&buf_opt(buf, "channel"))).unwrap_or(0);
        let status = i32::try_from(term_close_status()).unwrap_or(-1);
        let msg = terminal_exit_message_for_channel(channel, status);

        if str_of(Some(&buf_opt(buf, "buftype"))) != "terminal" || has_exitmsg {
            // TermClose may be queued before TermOpen; let TermOpen display the message.
            let opts = AutocmdOptions {
                group: None,
                pattern: &[],
                buffer: Some(buf),
                desc: None,
                once: true,
                nested: false,
            };
            autocmd("TermOpen", opts, move |_| {
                set_terminal_exitmsg(buf, &msg, pos);
                NativeResult::Keep
            });
            return NativeResult::Keep;
        }
        set_terminal_exitmsg(buf, &msg, pos);
        NativeResult::Keep
    });
}

fn install_terminal_osc_color(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |ev| {
        let channel = int(&buf_opt(ev.buf, "channel"));
        if channel == 0 {
            return NativeResult::Keep;
        }
        let osc = match sequence(ev) {
            "\x1b]10;?" => 10,
            "\x1b]11;?" => 11,
            _ => return NativeResult::Keep,
        };
        let dark = str_of(Some(&global_opt("background"))) == "dark";
        let terminator = str_of(field(&ev.data, "terminator"));
        let reply = format!("{}{terminator}", osc_color_reply(osc, dark));
        let _ = api::call("nvim_chan_send", &[Object::Int(channel), s(&reply)]);
        NativeResult::Keep
    });
}

fn install_terminal_osc133_prompt(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |ev| {
        if !sequence(ev).starts_with("\x1b]133;A") {
            return NativeResult::Keep;
        }
        let lnum = match field(&ev.data, "cursor") {
            Some(Object::Array(pos)) => pos.first().map_or(0, int),
            _ => 0,
        };
        if lnum >= 1 {
            let _ = api::call(
                "nvim_buf_set_extmark",
                &[
                    Object::Int(i64::from(ev.buf)),
                    Object::Int(namespace(PROMPT_NS)),
                    Object::Int(lnum - 1),
                    Object::Int(0),
                    dict(&[("right_gravity", Object::Bool(false))]),
                ],
            );
        }
        NativeResult::Keep
    });
}

fn install_terminal_open(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |ev| {
        run_ex(
            "setlocal nomodifiable undolevels=-1 textwidth=0 nowrap nolist nonumber norelativenumber signcolumn=no foldcolumn=0",
        );
        run_ex("let &l:scrollback = &scrollback < 0 ? 10000 : (&scrollback < 1 ? 1 : &scrollback)");
        run_ex(
            "let &l:winhighlight = (empty(&winhighlight) ? '' : &winhighlight . ',') . 'StatusLine:StatusLineTerm,StatusLineNC:StatusLineTermNC'",
        );
        let buf = Object::Int(i64::from(ev.buf));
        for (lhs, dir, desc) in [
            ("[[", -1, "Jump [count] shell prompts backward"),
            ("]]", 1, "Jump [count] shell prompts forward"),
        ] {
            let rhs =
                super::defaults::steel_keys(&format!("(defaults/terminal-jump-prompt {dir})"));
            for mode in ["n", "x", "o"] {
                let _ = api::call(
                    "nvim_buf_set_keymap",
                    &[
                        buf.clone(),
                        s(mode),
                        s(lhs),
                        s(&rhs),
                        dict(&[("noremap", Object::Bool(true)), ("desc", s(desc))]),
                    ],
                );
            }
        }
        // A reused terminal buffer drops the previous exit message.
        let _ = api::call(
            "nvim_buf_clear_namespace",
            &[
                buf,
                Object::Int(namespace(EXITMSG_NS)),
                Object::Int(0),
                Object::Int(-1),
            ],
        );
        NativeResult::Keep
    });
}

// ---- nvim.swapfile ---------------------------------------------------------------------------

fn install_swapfile_exists(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |_| {
        let info = call(
            "nvim_call_function",
            &[s("swapinfo"), Object::Array(vec![vvar("swapname")])],
        );
        let user = uv::os::get_passwd()
            .map(|p| p.username.to_string_lossy().into_owned())
            .unwrap_or_default();
        let pid = int(field(&info, "pid").unwrap_or(&Object::Nil));
        let foreign_user = !cfg!(windows) && str_of(field(&info, "user")) != user;
        if field(&info, "error").is_some() || pid <= 0 || foreign_user {
            let _ = api::call("nvim_set_vvar", &[s("swapchoice"), s("")]);
            return NativeResult::Keep;
        }
        let _ = api::call("nvim_set_vvar", &[s("swapchoice"), s("e")]);
        warn(
            &format!("W325: Ignoring swapfile from Nvim process {pid}"),
            true,
        );
        NativeResult::Keep
    });
}

// ---- nvim.tty --------------------------------------------------------------------------------

fn option_was_set(name: &str) -> bool {
    let info = call(
        "nvim_get_option_info2",
        &[s(name), Object::Dict(Vec::new())],
    );
    field(&info, "was_set").is_some_and(Object::is_truthy)
}

/// `setoption('termguicolors', true)` (`defaults.lua` L808-829): set after startup so
/// `OptionSet` fires, and never over a value the user set.
fn enable_termguicolors() {
    if option_was_set("termguicolors") {
        return;
    }
    if int(&vvar("vim_did_enter")) == 1 {
        set_global_opt("termguicolors", Object::Bool(true));
        return;
    }
    let opts = AutocmdOptions {
        group: Some(s("nvim.tty")),
        pattern: &[],
        buffer: None,
        desc: None,
        once: true,
        nested: true,
    };
    autocmd("VimEnter", opts, |_| {
        enable_termguicolors();
        NativeResult::Keep
    });
}

fn install_osc11_background(spec: &AutocmdSpec, _: TtyInfo) {
    DID_DSR_RESPONSE.set(false);
    let id = from_spec(spec, |ev| {
        let resp = sequence(ev);
        if resp == "\x1b[0n" {
            // The background reply may still follow an out-of-order DSR reply: keep listening.
            DID_DSR_RESPONSE.set(true);
            return NativeResult::Keep;
        }
        if let Some((r, g, b)) = parse_osc11(resp)
            && let (Some(r), Some(g), Some(b)) = (parse_color(r), parse_color(g), parse_color(b))
        {
            let bg = if is_dark_rgb(r, g, b) {
                "dark"
            } else {
                "light"
            };
            set_global_opt("background", s(bg));
        }
        NativeResult::Keep
    });
    OSC11_AUTOCMD.set(id);
}

/// Registers the `VimEnter` cleanup, then sends OSC 11 + DSR and waits up to 100 ms for the
/// DSR reply (`defaults.lua` L944-991).
fn install_osc11_cleanup(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |_| {
        let Some(id) = OSC11_AUTOCMD.get() else {
            return NativeResult::Keep;
        };
        let info = call(
            "nvim_get_option_info2",
            &[s("background"), Object::Dict(Vec::new())],
        );
        let was_set = field(&info, "was_set").is_some_and(Object::is_truthy);
        let sid = int(field(&info, "last_set_sid").unwrap_or(&Object::Nil));
        let alive = matches!(
            call("nvim_get_autocmds", &[dict(&[("id", Object::Int(id))])]),
            Object::Array(items) if !items.is_empty()
        );
        if was_set && sid != SID_LUA && alive {
            let _ = del_autocmd(id);
        }
        NativeResult::Keep
    });

    ui_send(OSC11_DSR_QUERY);
    let answered = matches!(
        crate::runtime_rs::wait::wait(100, 1, &mut || DID_DSR_RESPONSE.get()),
        Ok(true)
    );
    if !answered && std::env::var_os("NVIM_TEST").is_none() {
        warn(
            "E1568: Terminal did not respond to DSR request for 'background' color. Startup may be slower. :help 'ttyfast'",
            true,
        );
    }
}

/// `vim.tty.query({'Tc', 'RGB', 'setrgbf', 'setrgbb'}, ...)` enabling 'termguicolors' when the
/// terminal reports truecolor support (`defaults.lua` L1011-1018, `tty.lua`).
fn query_truecolor_caps() {
    const CAPS: [&str; 4] = ["Tc", "RGB", "setrgbf", "setrgbb"];
    let pending: Rc<RefCell<HashSet<String>>> =
        Rc::new(RefCell::new(CAPS.iter().map(|c| (*c).to_owned()).collect()));
    let found: Rc<RefCell<HashSet<String>>> = Rc::default();
    let opts = AutocmdOptions {
        group: None,
        pattern: &[],
        buffer: None,
        desc: None,
        once: false,
        nested: true,
    };
    let id = autocmd("TermResponse", opts, move |ev| {
        let Some(cap) = parse_xtgettcap_reply(sequence(ev)) else {
            return NativeResult::Keep;
        };
        if !pending.borrow().contains(&cap) {
            return NativeResult::Keep;
        }
        {
            let mut found = found.borrow_mut();
            found.insert(cap.clone());
            let has = |c: &str| found.contains(c);
            if has("Tc") || has("RGB") || (has("setrgbf") && has("setrgbb")) {
                enable_termguicolors();
            }
        }
        let mut pending = pending.borrow_mut();
        pending.remove(&cap);
        if pending.is_empty() {
            NativeResult::Detach
        } else {
            NativeResult::Keep
        }
    });
    ui_send(&xtgettcap_query(&CAPS));
    if let Some(id) = id {
        defer(1000, move || {
            let _ = del_autocmd(id);
        });
    }
}

/// 'termguicolors' detection (`defaults.lua` L993-1088).
fn install_truecolor(spec: &AutocmdSpec, tty: TtyInfo) {
    let colorterm = std::env::var("COLORTERM").unwrap_or_default();
    if tty.rgb || colorterm == "truecolor" || colorterm == "24bit" {
        enable_termguicolors();
        return;
    }
    if !colorterm.is_empty() || !global_opt("ttyfast").is_truthy() {
        return;
    }
    query_truecolor_caps();

    let (r, g, b) = DECRQSS_PROBE_RGB;
    let id = from_spec(spec, move |ev| {
        match decrqss_truecolor_verdict(sequence(ev), r, g, b) {
            DecrqssVerdict::Ignore => NativeResult::Keep,
            DecrqssVerdict::Mismatch => NativeResult::Detach,
            DecrqssVerdict::Truecolor => {
                enable_termguicolors();
                NativeResult::Detach
            }
        }
    });
    ui_send(&decrqss_probe_query());
    if let Some(id) = id {
        defer(1000, move || {
            let _ = del_autocmd(id);
        });
    }
}

// ---- nvim.progress ---------------------------------------------------------------------------

fn install_progress(spec: &AutocmdSpec, _: TtyInfo) {
    from_spec(spec, |ev| {
        if str_of(field(&ev.data, "status")) == "running" {
            if let Some(percent) = field(&ev.data, "percent") {
                ui_send(&format_osc_progress(Some(int(percent))));
            }
        } else {
            ui_send(&format_osc_progress(None));
        }
        NativeResult::Keep
    });
}

/// Every callback tag a default autocmd spec can carry.
#[cfg(test)]
pub(super) fn all_callback_tags() -> Vec<&'static str> {
    use crate::runtime_rs::defaults::autocmds::{
        AutocmdAction, VIMENTER_LOG_CHECK_AUTOCMD, all_grouped_autocmds,
    };
    std::iter::once(&VIMENTER_LOG_CHECK_AUTOCMD)
        .chain(all_grouped_autocmds())
        .filter_map(|spec| match spec.action {
            AutocmdAction::Callback(tag) => Some(tag),
            AutocmdAction::Command(_) => None,
        })
        .collect()
}

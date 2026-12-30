//! Modifier application and builtin/user-command dispatch compose Rust parser kernels.
use super::{
    ex_docmd_retired::dispatch_native as native,
    filename::reovim_expand_filename,
    operations::reovim_ex_print,
    parser::CommandError,
    ranges::{
        Exarg, lines, reovim_cmd_correct_range, reovim_cmd_invalid_range, reovim_cmd_parse_count,
    },
    services::{reovim_do_cmdline_end, reovim_do_cmdline_start},
};
use crate::value::window::frame::buflist_findpat;
use crate::{allocation::HeapText, ex_eval::conditionals::ConditionalStack, regex::Match};
use core::cell::Cell;
use core::ffi::CStr;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
pub(super) use reovim_base::cmdmod::Modifiers as Shown;
use reovim_base::text::skip_escaped_offset;
use reovim_features::ex_command::ExCommand;
use std::borrow::Cow;
/// The modifiers of one Ex command.
#[derive(Default)]
pub struct NativeModifiers {
    /// What others look at while the command runs.
    pub shown: Shown,
    /// Only a command with `:filter`, `:silent`, `:verbose`, `:sandbox` or `:noautocmd` has this.
    pub extra: Option<Box<ExtraModifiers>>,
}

/// What `:filter` asked for, and what the modifiers of a command changed until it ends.
#[derive(Default)]
pub struct ExtraModifiers {
    pub filter_pattern: Option<HeapText>,
    /// The match of `:filter`. While the command runs, the messages have it.
    pub filter_match: Option<Box<Match>>,
    saved_eventignore: Option<HeapText>,
    sandbox: bool,
    saved_verbose: i64,
    saved_silent: i32,
    saved_scroll: i32,
    error_silent: i32,
}

impl NativeModifiers {
    /// The part for `:filter` and for what is to be undone, made when it is needed.
    pub fn extra(&mut self) -> &mut ExtraModifiers {
        self.extra.get_or_insert_default()
    }
}

/// Whether the running command has an [`EXTRA`]. Most have none, and then nobody looks there.
static HAS_EXTRA: AtomicBool = AtomicBool::new(false);
thread_local! {
    static EXTRA: Cell<Option<Box<ExtraModifiers>>> = const { Cell::new(None) };
}
fn dispatch_error_text(kind: i32) -> &'static core::ffi::CStr {
    match kind {
        0 => c"E16: Invalid range",
        1 => c"E169: Command too recursive",
        2 => c"E21: Cannot make changes, 'modifiable' is off",
        _ => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits",
    }
}
fn id(i: usize) -> i32 {
    native::id(i)
}
/// Sets the modifiers of the running command and gives the ones that ran before.
pub(super) fn replace_modifiers(modifiers: NativeModifiers) -> NativeModifiers {
    let shown = reovim_base::cmdmod::replace(modifiers.shown);
    let extra = if modifiers.extra.is_some() || HAS_EXTRA.load(Relaxed) {
        replace_extra(modifiers.extra)
    } else {
        None
    };
    NativeModifiers { shown, extra }
}

#[inline(never)]
fn replace_extra(mut new: Option<Box<ExtraModifiers>>) -> Option<Box<ExtraModifiers>> {
    HAS_EXTRA.store(new.is_some(), Relaxed);
    let new_match = new.as_mut().and_then(|new| new.filter_match.take());
    let old_match = crate::message::retired::host_fns::replace_filter(new_match);
    let mut old = EXTRA.try_with(|extra| extra.replace(new)).ok().flatten();
    if let Some(old) = &mut old {
        old.filter_match = old_match;
    }
    old
}

/// The count of `:silent!` that the running command added, which it does not have to undo any more.
fn take_error_silent() -> i32 {
    if !HAS_EXTRA.load(Relaxed) {
        return 0;
    }
    EXTRA.with(|slot| {
        let mut extra = slot.take();
        let count = extra
            .as_mut()
            .map_or(0, |extra| core::mem::take(&mut extra.error_silent));
        slot.set(extra);
        count
    })
}
/// Runs `f` with a fresh `NativeModifiers` carrying `flags` applied, undoing and restoring the
/// previous command modifiers afterwards (even on unwind).
pub fn with_modifiers<R>(flags: i32, f: impl FnOnce() -> R) -> R {
    struct Guard(Option<NativeModifiers>);
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(saved) = self.0.take() {
                reovim_undo_cmdmod(&mut replace_modifiers(saved));
            }
        }
    }
    let mut mods = NativeModifiers::default();
    mods.shown.flags = flags;
    reovim_apply_cmdmod(&mut mods);
    let _guard = Guard(Some(replace_modifiers(mods)));
    f()
}
/// Makes what `mods` asks for true until [`reovim_undo_cmdmod`].
pub fn reovim_apply_cmdmod(mods: &mut NativeModifiers) {
    let Shown { flags, verbose, .. } = mods.shown;
    if flags & (id(0) | id(1) | id(2) | id(3) | id(4)) == 0 && verbose <= 0 {
        return;
    }
    let extra = mods.extra();
    if flags & id(0) != 0 && !extra.sandbox {
        reovim_base::editor_globals::adjust_sandbox(1);
        extra.sandbox = true;
    }
    if verbose > 0 {
        if extra.saved_verbose == 0 {
            extra.saved_verbose = reovim_base::option_values::VERBOSE.get() + 1;
        }
        reovim_base::editor_globals::set_verbose(i64::from(verbose) - 1);
    }
    if flags & (id(1) | id(2)) != 0 && extra.saved_silent == 0 {
        extra.saved_silent = reovim_base::editor_globals::msg_silent() + 1;
        extra.saved_scroll = reovim_base::editor_globals::msg_scroll();
    }
    if flags & id(1) != 0 {
        reovim_base::editor_globals::add_msg_silent(1);
    }
    if flags & id(2) != 0 {
        reovim_base::editor_globals::set_msg_silent(0);
    }
    if flags & id(3) != 0 {
        reovim_base::editor_globals::adjust_emsg_silent(1);
        extra.error_silent += 1;
    }
    if flags & id(4) != 0 && extra.saved_eventignore.is_none() {
        extra.saved_eventignore = Some(HeapText::copy_of(
            reovim_base::option_values::EVENTIGNORE.read().to_bytes(),
        ));
        super::ex_docmd_retired::reovim_dispatch_eventignore(Some(c"all"));
    }
}
/// Undoes what [`reovim_apply_cmdmod`] did and frees what the modifiers own.
#[inline]
pub fn reovim_undo_cmdmod(mods: &mut NativeModifiers) {
    if let Some(extra) = mods.extra.take() {
        undo_extra(*extra);
    }
}

#[inline(never)]
fn undo_extra(extra: ExtraModifiers) {
    if extra.saved_verbose > 0 {
        reovim_base::editor_globals::set_verbose(extra.saved_verbose - 1);
    }
    if extra.sandbox {
        reovim_base::editor_globals::adjust_sandbox(-1);
    }
    if let Some(saved) = &extra.saved_eventignore {
        super::ex_docmd_retired::reovim_dispatch_eventignore(Some(saved));
    }
    if extra.saved_silent > 0 {
        if reovim_base::editor_globals::did_emsg() == 0
            || reovim_base::editor_globals::msg_silent() > extra.saved_silent - 1
        {
            reovim_base::editor_globals::set_msg_silent(extra.saved_silent - 1);
        }
        reovim_base::editor_globals::set_emsg_silent(
            (reovim_base::editor_globals::emsg_silent() - extra.error_silent).max(0),
        );
        reovim_base::editor_globals::set_msg_scroll(extra.saved_scroll);
        if super::ex_docmd_retired::redirecting() != 0 {
            reovim_base::editor_globals::set_msg_col(0);
        }
    }
}
pub(crate) fn reovim_range_without_command(e: &mut ExCommand<'_>) -> Option<&'static CStr> {
    if e.cmd().first() == Some(&b'|')
        || (reovim_base::editor_globals::exmode_active() && !e.is_at_constant(1))
    {
        e.set_cmdidx(id(5));
        e.set_argt(id(6) as u32);
        if let Some(error) = reovim_cmd_invalid_range(e) {
            return Some(error);
        }
        reovim_cmd_correct_range(e);
        reovim_ex_print(e);
    } else if e.addr_count != 0 {
        let line2 = e.line2.min(lines());
        e.set_line2(line2);
        if line2 < 0 {
            return Some(dispatch_error_text(0));
        }
        {
            if let Some(mut win) = crate::value::window::host::curwin_live_mut() {
                let mut pos = win.read(reovim_state::typed_refs::win::CURSOR);
                pos.line = if line2 == 0 { 1 } else { line2 };
                win.write(reovim_state::typed_refs::win::CURSOR, pos);
            }
            crate::command::ex_docmd_retired::beginline(id(7));
        }
    }
    None
}
/// Takes the name of a buffer at the start of the argument; its number becomes the range of the
/// command, negative when no buffer has that name.
fn find_buffer_argument(e: &mut ExCommand<'_>) {
    e.restart_at_first_word();
    let arg = e.arg();
    let first = e
        .words()
        .and_then(|mut words| words.next())
        .map(<[u8]>::len);
    let end = first.map(|len| len.min(arg.len())).unwrap_or_else(|| {
        if (10..13).any(|i| e.cmdidx == id(i)) {
            skip_escaped_offset(arg)
        } else {
            arg.iter()
                .rposition(|byte| !matches!(byte, b' ' | b'\t'))
                .map_or(0, |at| at + 1)
        }
    });
    let unlisted = e.argt & id(13) as u32 != 0;
    let number = buflist_findpat(arg, end, unlisted, false, false);
    let white = arg[end..]
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    let count = end + white;
    e.set_line2(number);
    e.set_addr_count(1);
    e.advance_arg_words(count);
}
/// Runs the handler of `e` once its argument is expanded. Gives the result of the handler and the
/// error it left; `Err` when the command does not run.
pub(crate) fn reovim_execute_cmd_body(
    e: &mut ExCommand<'_>,
    preview: bool,
) -> Result<(i32, Option<CommandError>), Option<CommandError>> {
    if e.argt & id(8) as u32 != 0 {
        reovim_expand_filename(e).map_err(|text| text.map(Cow::Borrowed))?;
    }
    if e.argt & id(9) as u32 != 0 && !e.arg().is_empty() && e.addr_count == 0 && e.cmdidx >= 0 {
        find_buffer_argument(e);
        if e.line2 < 0 {
            return Err(None);
        }
    }
    if e.cmdidx == id(14) {
        let error_silent = take_error_silent();
        if error_silent > 0 {
            let silent = reovim_base::editor_globals::emsg_silent() - error_silent;
            reovim_base::editor_globals::set_emsg_silent(silent.max(0));
        }
    }
    if e.cmdidx < 0 {
        return Ok((super::ex_docmd_retired::do_ucmd(e, preview), None));
    }
    e.set_error_text(None);
    let mut result = 0;
    let definition = &super::lookup::commands()[e.cmdidx as usize];
    if !preview {
        super::handlers::run(definition.handler, e);
    } else if let Some(callback) = definition.preview {
        result = super::handlers::preview(
            callback,
            e,
            super::ex_docmd_retired::cmdpreview_get_ns(),
            native::preview_buffer(),
        );
    }
    Ok((result, e.take_error()))
}
/// Runs the command `e`, which was read before, with `modifiers`, which end with it (nvim's
/// `execute_cmd()`).
pub fn reovim_execute_cmd(e: &mut ExCommand<'_>, modifiers: NativeModifiers, preview: bool) -> i32 {
    let _script = reovim_base::own_work::Script::runs();
    if reovim_do_cmdline_start() == 0 {
        crate::message::emsg_cstr(dispatch_error_text(1));
        return 0;
    }
    let mut modifiers = modifiers;
    reovim_apply_cmdmod(&mut modifiers);
    let saved = replace_modifiers(modifiers);
    let (result, error) = e
        .in_own_loop(|e| check_and_run(e, preview))
        .unwrap_or_else(|error| (0, error));
    if let Some(error) = error.filter(|error| !error.is_empty()) {
        crate::message::emsg_cstr(&error);
    }
    reovim_undo_cmdmod(&mut replace_modifiers(saved));
    reovim_do_cmdline_end();
    result
}

fn check_and_run(
    e: &mut ExCommand<'_>,
    preview: bool,
) -> Result<(i32, Option<CommandError>), Option<CommandError>> {
    let refused = |text| Err(Some(Cow::Borrowed(text)));
    if e.argt & id(15) as u32 != 0 {
        let buffer = super::ranges::live_buffer();
        if buffer.modifiable() == 0
            && !(buffer
                .read(reovim_state::typed_refs::buf::TERMINAL)
                .is_some()
                && (e.cmdidx == id(16) || e.cmdidx == id(17)))
        {
            return refused(dispatch_error_text(2));
        }
    }
    if e.cmdidx >= 0 {
        if reovim_base::editor_globals::cmdwin_type() != 0 && e.argt & id(18) as u32 == 0 {
            return refused(dispatch_error_text(3));
        }
        if e.argt & id(19) as u32 == 0 && native::text_locked() {
            return refused(super::ex_docmd_retired::reovim_dispatch_locked_message());
        }
    }
    if e.argt & id(18) as u32 == 0
        && e.cmdidx != id(20)
        && e.cmdidx != id(21)
        && !(e.cmdidx == id(22) && e.arg().is_empty())
        && e.cmdidx >= 0
        && native::buffer_locked()
    {
        return Err(None);
    }
    reovim_cmd_correct_range(e);
    if e.cmdidx == id(23) && e.addr_count > 0 {
        return Err(reovim_range_without_command(e).map(Cow::Borrowed));
    }
    if (e.argt & id(24) as u32 != 0 || e.addr_count >= 2)
        && reovim_base::editor_globals::global_busy() == 0
        && e.addr_type == id(25)
    {
        super::execution::range_over_folds(e);
    }
    reovim_cmd_parse_count(e, true).map_err(|text| Some(Cow::Borrowed(text)))?;
    reovim_execute_cmd_body(e, preview)
}

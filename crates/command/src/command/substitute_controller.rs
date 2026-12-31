//! Substitute execution: what is asked for, the matches, and what is left to do after them.
use super::{
    buffer_commands::modifier_flags,
    ex_cmds_retired::{changed_window_setting, coladvance, printing_native},
    line_editing::{LineChange, after_change},
    line_pattern::{Deadline, LastPattern, LinePattern, Purpose},
    printing::{
        SubJoinFlag, current_cursor, reovim_print_line, reovim_sub_join_lines, reovim_sub_message,
        set_current_cursor,
    },
    ranges::{cur_window, lines, live_buffer, live_window},
    sub_preview::{self, Target},
    substitute_argument::{SubError, SubTail, SubText},
    substitute_literal::substitute_text,
    substitute_matches::{Matches, Preview, cluster_len},
    substitution::{Flags, SubIgnoreCase, last_replacement, parse_sub_flags, remember_replacement},
};
use crate::{ex_eval::reovim_aborting, regex::expand_tildes};
use core::cell::Cell;
use reovim_base::{
    deleted_text::DeletedText, editor_globals, literal_replace::LiteralReplace, option_values,
};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{buf, win};
use std::ffi::{CStr, CString};

const CMOD_KEEPPATTERNS: i32 = 0x1000;
const CMOD_LOCKMARKS: i32 = 0x0800;
const CMD_TILDE: i32 = 555;
/// `EVENT_FILECHANGEDRO`
const FILE_CHANGED_RO: i32 = 51;
/// `BL_SOL | BL_FIX`: the first non-blank, but not past the last character.
const LINE_START: i32 = 5;
const MAXCOL: i32 = i32::MAX;
/// The messages are drawn by a user interface.
pub(super) const UI_MESSAGES: i32 = 4;

std::thread_local! {
    /// The flags of the last `:substitute`, which `&` keeps.
    static LAST_FLAGS: Cell<Flags> = const { Cell::new(Flags::new(false)) };
}

/// What the command did to the buffer so far, for the messages, marks and updates at its end.
#[derive(Default)]
pub(super) struct Changes {
    found: bool,
    undo_saved: bool,
    /// The first changed line and the line below the last one.
    lines: Option<(i32, i32)>,
}

impl Changes {
    /// Notes a match. The first one sets the previous context mark.
    pub(super) fn found(&mut self) {
        if !core::mem::replace(&mut self.found, true) {
            super::ex_cmds_retired::setpcmark();
        }
    }

    /// Saves the cursor line for undo before the first change.
    pub(super) fn save_cursor_line(&mut self) {
        if !core::mem::replace(&mut self.undo_saved, true) {
            crate::storage::undo::reovim_undo_save_cursor();
        }
    }

    /// Notes a match in `line` that is about to be replaced and moves the cursor there.
    pub(super) fn matched_in(&mut self, line: i32) {
        self.found();
        if let Some(mut window) = crate::value::window::host::curwin_live_mut() {
            let mut position = window.read(win::CURSOR);
            position.line = line;
            position.col = 0;
            window.write(win::CURSOR, position);
        }
        self.save_cursor_line();
    }

    pub(super) fn changed(&mut self, line: i32) {
        let first = self.lines.map_or(line, |(first, _)| first);
        self.lines = Some((first, line + 1));
    }
}

#[inline]
pub(super) fn is_sub_expr(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\\=")
}

/// Makes a replacement, whose expression may run anything: it must not change the text, and with
/// `only_counts` nothing at all. A nested `:substitute` does not change the flags `&` keeps.
pub(super) fn evaluated_replacement<R>(only_counts: bool, make: impl FnOnce() -> R) -> R {
    let modifiable = |value: Option<i32>| {
        let mut buffer = crate::value::window::host::curbuf_live_mut()?;
        let before = buffer.read(buf::MODIFIABLE);
        if let Some(value) = value {
            buffer.write(buf::MODIFIABLE, value);
        }
        Some(before)
    };
    let flags = LAST_FLAGS.get();
    let sandbox = editor_globals::sandbox();
    let before = only_counts.then(|| modifiable(Some(0))).flatten();
    if only_counts {
        editor_globals::adjust_sandbox(1);
    }
    let lock = reovim_base::live_state::TextLock::enter();
    let made = make();
    drop(lock);
    LAST_FLAGS.set(flags);
    if only_counts {
        modifiable(before);
        editor_globals::set_sandbox(sandbox);
    }
    made
}

/// A `:substitute` that has been read and may run.
struct Substitution {
    /// `None` when the last pattern is used again.
    pattern: Option<CString>,
    /// Whether the pattern has its closing delimiter.
    closed: bool,
    regex: LinePattern,
    new_text: CString,
    flags: Flags,
    /// Whether the cursor stays at the end of the line, when the last command is repeated there.
    keeps_line_end: bool,
}

impl Substitution {
    /// Reads the argument of `e` and narrows its range to the count. `None` when there is nothing to
    /// do, or all of it was joining lines.
    fn read(e: &mut ExCommand<'_>, previews: bool) -> Result<Option<Self>, SubError> {
        let keep = modifier_flags() & CMOD_KEEPPATTERNS != 0;
        let magic = crate::options::magic_isset();
        let given = if e.cmd().first() == Some(&b's') {
            SubText::parse(e.arg(), magic, cluster_len)?
        } else {
            None
        };
        let mut repeated = None;
        let mut keeps_line_end = false;
        if let Some(given) = &given {
            if e.skip == 0 && !keep && !previews {
                remember_replacement(&given.replacement);
            }
            let joins = SubJoinFlag::for_joining(
                given.pattern.to_bytes(),
                given.replacement.to_bytes(),
                &e.arg()[given.flags_at..],
            );
            if let Some(flag) = joins {
                reovim_sub_join_lines(e, flag, &given.pattern, !previews, keep);
                return Ok(None);
            }
        } else if e.skip == 0 {
            repeated = Some(
                last_replacement()
                    .ok_or(SubError::NoPrevious)?
                    .text
                    .as_ref()
                    .to_owned(),
            );
            keeps_line_end = live_window().read(win::CURSWANT) == MAXCOL;
        }
        let flags_at = given.as_ref().map_or(0, |given| given.flags_at);
        let mut flags = LAST_FLAGS.get();
        let given_flags = &e.arg()[flags_at..];
        let (flags_len, last_used) =
            parse_sub_flags(given_flags, &mut flags, option_values::GDEFAULT.get());
        LAST_FLAGS.set(flags);
        let which = last_used.unwrap_or(match &given {
            Some(given) => given.last,
            None if e.cmdidx == CMD_TILDE => LastPattern::Either,
            None => LastPattern::Substitute,
        });
        let tail = SubTail::parse(e.arg(), flags_at + flags_len);
        if let Some((count, digits)) = tail.count {
            if count <= 0 && e.skip == 0 && flags.do_error {
                return Err(SubError::CountNotPositive);
            } else if count == i32::MAX {
                return Err(SubError::CountTooLarge(digits));
            }
            e.set_line1(e.line2);
            e.set_line2((e.line2 + count - 1).min(lines()));
        }
        if let Some(next) = tail.next? {
            e.set_next_in_arg(Some(next));
        }
        if e.skip != 0 {
            return Ok(None);
        }
        if !flags.do_count && live_buffer().modifiable() == 0 {
            return Err(SubError::NotModifiable);
        }
        let closed = given.as_ref().is_some_and(|given| given.closed);
        let (pattern, mut new_text) = match given {
            Some(given) => (Some(given.pattern), given.replacement),
            None => (None, repeated.unwrap_or_default()),
        };
        let purpose = if previews {
            Purpose::Preview
        } else {
            Purpose::Substitute
        };
        let text = pattern.as_deref().unwrap_or(c"");
        let Some(mut regex) = LinePattern::compile(text, which, purpose) else {
            return if flags.do_error {
                Err(SubError::InvalidPattern)
            } else {
                Ok(None)
            };
        };
        match flags.do_ic {
            SubIgnoreCase::HonorOptions => {}
            SubIgnoreCase::Ignore => regex.set_ignore_case(true),
            SubIgnoreCase::Match => regex.set_ignore_case(false),
        }
        if !is_sub_expr(new_text.to_bytes())
            && let Some(expanded) = expand_tildes(&new_text, magic, previews)
        {
            new_text = expanded;
        }
        Ok(Some(Self {
            pattern,
            closed,
            regex,
            new_text,
            flags,
            keeps_line_end,
        }))
    }
}

/// `pattern` and `new_text` as plain bytes, when nothing else is asked for.
fn literal<'a>(
    pattern: Option<&'a CStr>,
    new_text: &'a CStr,
    flags: &Flags,
    regex: &LinePattern,
) -> Option<LiteralReplace<'a>> {
    let shows = flags.do_print || flags.do_list || flags.do_number;
    // The first change tells FileChangedRO, which can change the text that was searched.
    let told = live_buffer().read(buf::READONLY) != 0
        && crate::autocmd::dispatch::direct::has_event(FILE_CHANGED_RO);
    let plain = !(flags.do_ask || flags.do_count || shows || told) && !regex.is_multiline();
    let pattern = pattern.filter(|_| plain)?;
    LiteralReplace::new(
        pattern.to_bytes(),
        new_text.to_bytes(),
        regex.engine()?,
        regex.ignores_case(),
    )
}

/// Puts the cursor at the end of its line.
fn to_line_end() {
    coladvance(super::ranges::live_window(), MAXCOL);
}

/// Has the current window drawn again if it has folds, which the prompts may have opened.
fn redraw_folds() {
    if crate::fold::any_folding(super::ranges::live_window()) {
        changed_window_setting(super::ranges::live_window());
    }
}

/// Sets the `'[` and `']` marks to the start of `first` and `last`.
fn set_change_marks(first: i32, last: i32) {
    let Some(mut buffer) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    for (mark, line) in [(buf::OP_START, first), (buf::OP_END, last)] {
        let mut position = buffer.read(mark);
        position.line = line;
        position.col = 0;
        buffer.write(mark, position);
    }
}

/// Puts the cursor where the command leaves it and tells about the replacements or prints a line.
fn finish_replaced(flags: Flags, keeps_line_end: bool, previews: bool) {
    if editor_globals::global_busy() == 0 {
        if !flags.do_ask {
            if keeps_line_end {
                to_line_end();
            } else {
                crate::command::ex_docmd_retired::beginline(LINE_START);
            }
        }
        // Without a message the prompts are cleared.
        if !previews
            && !reovim_sub_message(flags.do_count)
            && flags.do_ask
            && option_values::CMDHEIGHT.get() > 0
        {
            crate::message::msg_cstr(c"", 0);
        }
    } else {
        printing_native::set_need_begin(true);
    }
    if flags.do_print {
        let line = current_cursor().line;
        reovim_print_line(line, flags.do_number, flags.do_list, true);
    }
}

/// Tells why nothing was replaced. `:global` does that itself.
fn finish_unreplaced(found: bool, reports: bool) {
    if editor_globals::global_busy() != 0 {
        return;
    }
    if editor_globals::got_int() {
        crate::message::emsg_interrupted();
    } else if found {
        // Every match was refused: the prompts are cleared.
        let drawn = crate::upcalls_l6_ui::reovim_upcall_l6u_has(UI_MESSAGES);
        if option_values::CMDHEIGHT.get() > 0 && !drawn {
            crate::message::msg_cstr(c"", 0);
        }
    } else if reports {
        SubError::NotFound(crate::search::patterns::displayed_pattern()).report();
    }
}

/// Runs `:substitute`, or previews it in `target` until `time`. Returns the kind of preview shown.
/// Callbacks may run this again and change the static flags, which are put back afterwards.
pub(super) fn reovim_do_sub(e: &mut ExCommand<'_>, time: u64, target: Option<Target>) -> i32 {
    let previews = target.is_some();
    let old_count = lines();
    let old_cursor = current_cursor();
    if editor_globals::global_busy() == 0 {
        editor_globals::set_sub_nsubs(0);
        editor_globals::set_sub_nlines(0);
    }
    let old_substitutions = editor_globals::sub_nsubs();
    let mut command = match Substitution::read(e, previews) {
        Ok(Some(command)) => command,
        Ok(None) => return 0,
        Err(error) => {
            error.report();
            return 0;
        }
    };
    let mut changes = Changes::default();
    let literal = literal(
        command.pattern.as_deref(),
        &command.new_text,
        &command.flags,
        &command.regex,
    )
    .filter(|_| !previews);
    let mut matches = Matches {
        pattern: &mut command.regex,
        new_text: &command.new_text,
        flags: command.flags,
        last: e.line2,
        deadline: Deadline::new(time),
        preview: previews.then(|| Preview::new(command.closed)),
        changes: &mut changes,
        quit: false,
    };
    match literal {
        Some(literal) => substitute_text(&literal, e.line1, &mut matches),
        None => matches.substitute(e.line1),
    }
    let Matches {
        last,
        flags,
        quit: stopped,
        preview: found,
        ..
    } = matches;
    if let Some(mut buffer) = crate::value::window::host::curbuf_live_mut() {
        buffer.update(buf::DELETED, |deleted| {
            deleted.restart(DeletedText::Extmarks)
        });
    }
    if let Some((first, end)) = changes.lines {
        after_change(LineChange::Replaced(first, end, lines() - old_count), true);
    }
    if flags.do_count {
        set_current_cursor(old_cursor);
    }
    if editor_globals::sub_nsubs() > old_substitutions {
        if modifier_flags() & CMOD_LOCKMARKS == 0 {
            set_change_marks(e.line1, last);
        }
        finish_replaced(flags, command.keeps_line_end, previews);
    } else {
        finish_unreplaced(changes.found, flags.do_error);
    }
    if flags.do_ask {
        redraw_folds();
    }
    let Some(target) = target.filter(|_| !reovim_aborting()) else {
        return 0;
    };
    let clock = crate::os_time::reovim_os_hrtime;
    if stopped || crate::profile::reovim_profile_passed_limit(time, clock) {
        sub_preview::disable();
        return 0;
    }
    match found {
        Some(found) if command.pattern.is_some() && sub_preview::is_enabled() => {
            sub_preview::show(&found.results, (e.line1, e.line2), old_cursor, target)
        }
        _ => 0,
    }
}

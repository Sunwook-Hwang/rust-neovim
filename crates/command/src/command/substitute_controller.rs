//! Substitute execution, confirmation, multiline edits and preview collection.
use super::{
    ex_cmds_retired::substitution_native,
    line_pattern::{Deadline, LastPattern, LinePattern, Purpose},
    operations::cursor,
    printing::{SubJoinFlag, reovim_print_line, reovim_sub_join_lines, reovim_sub_message},
    ranges::{Exarg, lines, live_window},
    sub_preview::{OptVal, PreviewLines, Results, SubResult, reovim_show_sub},
    substitute_argument::{SubError, SubTail, SubText},
    substitute_literal::substitute_text,
    substitute_matches::{Matches, Preview},
    substitution::{Flags, Replacement, SubIgnoreCase, parse_sub_flags, reovim_sub_set},
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    command::ex_docmd_retired::{
        dispatch_native,
        filename_native::{set_textlock, textlock},
    },
    decoration::{ApiString, MarkPos},
    ex_eval::reovim_aborting,
    regex::reovim_regtilde,
};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::{editor_globals, literal_replace::LiteralReplace};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{buf, win};

const OPT_VAL_STRING: i32 = 2;
const OPT_INCCOMMAND: i32 = crate::options::ids::K_OPT_INCCOMMAND;
const SID_NONE: i32 = -6;

const CMOD_KEEPPATTERNS: i32 = 0x1000;
const CMOD_LOCKMARKS: i32 = 0x0800;
const CMD_TILDE: i32 = 555;
/// `BL_SOL | BL_FIX`: the first non-blank, but not past the last character.
const LINE_START: i32 = 5;
const MAXCOL: i32 = i32::MAX;

struct SubstituteRuntimeState {
    /// The flags of the last `:substitute`, which `&` keeps.
    flags: Cell<Flags>,
    preview_highlight: Cell<i32>,
}

impl SubstituteRuntimeState {
    const fn new() -> Self {
        Self {
            flags: Cell::new(Flags::new(false)),
            preview_highlight: Cell::new(0),
        }
    }
}

std::thread_local! {
    static SUB_STATE: SubstituteRuntimeState = const { SubstituteRuntimeState::new() };
}

#[inline]
fn preview_highlight_ptr() -> *mut i32 {
    SUB_STATE.with(|s| s.preview_highlight.as_ptr())
}

use super::ex_cmds_retired::{
    changed_window_setting, coladvance, get_search_pat, hasAnyFolding, set_option_direct,
};
fn disable_preview() {
    set_option_direct(
        OPT_INCCOMMAND,
        OptVal {
            kind: OPT_VAL_STRING,
            data: ApiString {
                data: c"".as_ptr().cast_mut().cast(),
                size: 0,
            },
        },
        0,
        SID_NONE,
    );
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
    let flags = SUB_STATE.with(|state| state.flags.get());
    let sandbox = editor_globals::sandbox();
    let before = only_counts.then(|| modifiable(Some(0))).flatten();
    if only_counts {
        editor_globals::adjust_sandbox(1);
    }
    set_textlock(textlock() + 1);
    let made = make();
    set_textlock(textlock() - 1);
    SUB_STATE.with(|state| state.flags.set(flags));
    if only_counts {
        modifiable(before);
        editor_globals::set_sandbox(sandbox);
    }
    made
}

/// Runs `:substitute`, or previews it in buffer `preview_number` when `namespace` is positive.
/// Callbacks may run this again and change the static flags, which are put back afterwards.
pub(crate) fn reovim_do_sub(
    e: &mut ExCommand<'_>,
    mut time: u64,
    namespace: i32,
    preview_number: i32,
) -> i32 {
    // SAFETY: The current buffer, window and cursor are live and looked up again after the matches
    // are replaced, which can run callbacks. The remembered replacement is NUL-terminated.
    unsafe {
        let mut quit = false;
        let mut changes = Changes::default();
        let old_count = lines();
        let mut endcolumn = false;
        let keep = (*dispatch_native::modifiers()).flags & CMOD_KEEPPATTERNS != 0;
        let old_cursor = *cursor();
        let mut preview = None;
        if reovim_base::editor_globals::global_busy() == 0 {
            reovim_base::editor_globals::set_sub_nsubs(0);
            reovim_base::editor_globals::set_sub_nlines(0);
        }
        let start_substitutions = reovim_base::editor_globals::sub_nsubs();
        let given = if e.cmd().first() == Some(&b's') {
            SubText::parse(e.arg(), crate::options::magic_isset(), |rest| {
                crate::os_shell::utfc_ptr2len(rest.as_ptr()) as usize
            })
        } else {
            Ok(None)
        };
        let given = match given {
            Ok(given) => given,
            Err(error) => {
                error.report();
                return 0;
            }
        };
        if let Some(given) = &given {
            if e.skip == 0 && !keep && namespace <= 0 {
                reovim_sub_set(Replacement {
                    sub: reovim_xstrdup(given.replacement.as_ptr().cast()),
                    timestamp: crate::os_time::reovim_os_time() as i64,
                    additional_data: ptr::null_mut(),
                });
            }
            let joins = SubJoinFlag::for_joining(
                given.pattern.to_bytes(),
                given.replacement.to_bytes(),
                &e.arg()[given.flags_at..],
            );
            if let Some(flag) = joins {
                reovim_sub_join_lines(e, flag, &given.pattern, namespace <= 0, keep);
                return 0;
            }
        } else if e.skip == 0 {
            if substitution_native::replacement().sub.is_null() {
                SubError::NoPrevious.report();
                return 0;
            }
            endcolumn = crate::command::ranges::live_window().read(win::CURSWANT) == MAXCOL;
        }
        let flags_at = given.as_ref().map_or(0, |given| given.flags_at);
        let mut flags = SUB_STATE.with(|state| state.flags.get());
        let (flags_len, last_used) = parse_sub_flags(
            &e.arg()[flags_at..],
            &mut flags,
            reovim_base::option_values::GDEFAULT.get(),
        );
        let given_flags = flags;
        SUB_STATE.with(|state| state.flags.set(given_flags));
        let which = last_used.unwrap_or(match &given {
            Some(given) => given.last,
            None if e.cmdidx == CMD_TILDE => LastPattern::Either,
            None => LastPattern::Substitute,
        });
        let tail = SubTail::parse(e.arg(), flags_at + flags_len);
        if let Some((count, digits)) = tail.count {
            if count <= 0 && e.skip == 0 && flags.do_error {
                SubError::CountNotPositive.report();
                return 0;
            } else if count == i32::MAX {
                SubError::CountTooLarge(digits).report();
                return 0;
            }
            e.set_line1(e.line2);
            e.set_line2((e.line2 + count - 1).min(lines()));
        }
        match tail.next {
            Ok(None) => {}
            Ok(next) => e.set_next_in_arg(next),
            Err(error) => {
                error.report();
                return 0;
            }
        }
        if e.skip != 0 {
            return 0;
        }
        if !flags.do_count && super::ranges::live_buffer().modifiable() == 0 {
            SubError::NotModifiable.report();
            return 0;
        }
        let has_delimiter = given.as_ref().is_some_and(|given| given.closed);
        let (pattern, mut new_text) = match given {
            Some(given) => (Some(given.pattern), given.replacement),
            None => (
                None,
                CStr::from_ptr(substitution_native::replacement().sub.cast()).to_owned(),
            ),
        };
        let purpose = if namespace > 0 {
            Purpose::Preview
        } else {
            Purpose::Substitute
        };
        let text = pattern.as_deref().unwrap_or(c"");
        let Some(mut regex) = LinePattern::compile(text, which, purpose) else {
            if flags.do_error {
                SubError::InvalidPattern.report();
            }
            return 0;
        };
        match flags.do_ic {
            SubIgnoreCase::HonorOptions => {}
            SubIgnoreCase::Ignore => regex.set_ignore_case(true),
            SubIgnoreCase::Match => regex.set_ignore_case(false),
        }
        if !is_sub_expr(new_text.to_bytes()) {
            let expanded = reovim_regtilde(
                reovim_xstrdup(new_text.as_ptr().cast()),
                crate::options::magic_isset() as i32,
                namespace > 0,
            );
            new_text = CStr::from_ptr(expanded.cast()).to_owned();
            reovim_xfree(expanded.cast());
        }
        let mut line2 = e.line2;
        let literal = pattern
            .as_ref()
            .filter(|_| {
                namespace <= 0
                    && !(flags.do_ask || flags.do_count)
                    && !(flags.do_print || flags.do_list || flags.do_number)
                    && !regex.ignores_case()
                    && !regex.is_multiline()
            })
            .and_then(|old| LiteralReplace::new(old.to_bytes(), new_text.to_bytes()));
        if let Some(literal) = literal {
            substitute_text(&literal, flags.do_all, (e.line1, line2), &mut changes);
        } else {
            let mut matches = Matches {
                pattern: &mut regex,
                new_text: &new_text,
                flags,
                last: line2,
                deadline: Deadline::new(time),
                preview: (namespace > 0).then(|| Preview::new(has_delimiter)),
                changes: &mut changes,
                quit: false,
            };
            matches.substitute(e.line1);
            quit = matches.quit;
            time = matches.deadline.time();
            line2 = matches.last;
            flags = matches.flags;
            preview = matches.preview;
        }
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(super::ranges::cur_buffer())
            .write(reovim_state::typed_refs::buf::DELETED_BYTES2, 0);
        if let Some((first_changed, last_changed)) = changes.lines {
            let delta = lines() - old_count;
            crate::storage::change::views::changed_lines(
                super::ranges::cur_buffer(),
                first_changed,
                0,
                last_changed - delta,
                delta,
                false,
            );
            let added = (last_changed - first_changed) as i64;
            crate::storage::updates::buf_updates_send_changes(
                super::ranges::cur_buffer(),
                first_changed,
                added,
                added - delta as i64,
            );
        }
        if flags.do_count {
            *cursor() = old_cursor;
        }
        if reovim_base::editor_globals::sub_nsubs() > start_substitutions {
            if (*dispatch_native::modifiers()).flags & CMOD_LOCKMARKS == 0 {
                let cur_buf = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    super::ranges::cur_buffer(),
                );
                let start = cur_buf.field(reovim_state::typed_refs::buf::OP_START);
                let end = cur_buf.field(reovim_state::typed_refs::buf::OP_END);
                (*start).line = e.line1;
                (*end).line = line2;
                (*start).col = 0;
                (*end).col = 0;
            }
            if reovim_base::editor_globals::global_busy() == 0 {
                if !flags.do_ask {
                    if endcolumn {
                        coladvance(super::ranges::cur_window(), MAXCOL);
                    } else {
                        crate::command::ex_docmd_retired::beginline(LINE_START);
                    }
                }
                if namespace <= 0
                    && !reovim_sub_message(flags.do_count)
                    && flags.do_ask
                    && reovim_base::option_values::CMDHEIGHT.get() > 0
                {
                    crate::message::reovim_msg(c"".as_ptr().cast(), 0);
                }
            } else {
                super::ex_cmds_retired::printing_native::set_need_begin(true);
            }
            if flags.do_print {
                reovim_print_line((*cursor()).line, flags.do_number, flags.do_list, true);
            }
        } else if reovim_base::editor_globals::global_busy() == 0 {
            if reovim_base::editor_globals::got_int() {
                SubError::Interrupted.report();
            } else if changes.found {
                if reovim_base::option_values::CMDHEIGHT.get() > 0
                    && !*crate::upcalls_l6_ui::reovim_upcall_l6u_ext().add(4)
                {
                    crate::message::reovim_msg(c"".as_ptr().cast(), 0);
                }
            } else if flags.do_error {
                SubError::NotFound(CStr::from_ptr(get_search_pat().cast()).to_bytes().to_vec())
                    .report();
            }
        }
        if flags.do_ask && hasAnyFolding(super::ranges::cur_window()) != 0 {
            changed_window_setting(super::ranges::cur_window());
        }
        let mut result = 0;
        if namespace > 0 && !reovim_aborting() {
            if quit
                || crate::profile::reovim_profile_passed_limit(
                    time,
                    crate::os_time::reovim_os_hrtime,
                )
            {
                disable_preview();
            } else if *(*crate::startup::globals_retired::p_icm
                .get()
                .cast_const()
                .cast::<*mut u8>())
                != 0
                && pattern.is_some()
            {
                if *preview_highlight_ptr() == 0 {
                    *preview_highlight_ptr() =
                        crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                            c"Substitute".as_ptr().cast(),
                            10,
                        );
                }
                let mut found = preview.unwrap_or_else(|| Preview::new(has_delimiter));
                let preview = PreviewLines {
                    results: Results {
                        size: found.results.len(),
                        capacity: found.results.capacity(),
                        items: found.results.as_mut_ptr(),
                    },
                    lines_needed: found.lines_needed,
                };
                result = reovim_show_sub(
                    e.as_mut_ptr(),
                    old_cursor,
                    &preview,
                    *preview_highlight_ptr(),
                    namespace,
                    preview_number,
                );
            }
        }
        result
    }
}

//! The `z=` command: find the bad word under the cursor, list the suggestions, let the user
//! pick one and replace the word.
use super::characters;
use super::language;
use super::navigation;
use super::suggest_drive::{self, FindHost};
use super::suggest_list::{self, SugInfo, Suggest};
use super::suggest_score;
use crate::{
    allocation,
    input::{buffer as input_buffer, prompt as input_prompt},
    message,
    storage::{
        change::{self, ChangeHost},
        memline,
        undo::{self, UndoHost},
    },
    text, ui,
    value::{mbyte, normal_mode::NormalHost},
};
use core::{ffi::CStr, mem, ptr};

const MAXWLEN: usize = 254;
const IOSIZE: usize = 1025;
const SPS_BEST: i32 = 1;
const SPS_DOUBLE: i32 = 4;
const M_NO_SPELL: i32 = 1;
const M_NO_SUGGESTIONS: i32 = 2;
const M_ONLY: i32 = 3;
const M_HEADER: i32 = 4;
const M_REPLACES: i32 = 5;
const FORWARD: i32 = 1;
const SMT_ALL: i32 = 0;
const OK: i32 = 1;
const ESC: i32 = 27;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pos {
    pub lnum: i32,
    pub col: i32,
    pub coladd: i32,
}
#[repr(C)]
pub struct CommandHost {
    pub find: *const FindHost,
    pub normal: *const NormalHost,
    pub undo: *const UndoHost,
    pub changes: *const ChangeHost,
    /// `(kind, number, text)`
    pub message: unsafe extern "C-unwind" fn(i32, i32, *const u8),
}
unsafe fn bytes<'a>(s: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(s.cast()).to_bytes() }
}
/// Show the numbered list of suggestions and return the number the user picked.
unsafe fn choose(h: &CommandHost, sug: &SugInfo, msg_scroll_save: i32) -> i32 {
    unsafe {
        let drive = &*(*h.find).drive;
        let list = &*(*drive.sound).list;
        let c = suggest_list::chars(list);
        let normal = &*h.normal;
        let msg = &*normal.messages;
        let prompt_host = &*msg.prompt_input;
        let sps_flags = *drive.sps_flags;
        // When 'rightleft' is set the list is drawn right-left.
        let rl = *(*c.window)
            .cast::<u8>()
            .add((*c.options).rightleft_window)
            .cast::<i32>()
            != 0;
        *msg.command_rightleft.cast_mut() = rl;
        message::reovim_msg_start(normal.messages);
        *msg.message_row = *msg.rows - 1;
        *msg.lines_left = *msg.rows;
        // List the suggestions.
        (h.message)(M_HEADER, sug.badlen, sug.badptr);
        message::reovim_msg_clr_eos(normal.messages);
        message::reovim_msg_putchar(i32::from(b'\n'), normal.messages);
        *msg.scroll = 1;
        let count = sug.ga.len;
        let mut text = Vec::with_capacity(IOSIZE);
        let put = |text: &mut Vec<u8>, mirror_from: Option<usize>| {
            text.truncate(IOSIZE - 1);
            text.push(0);
            if let Some(from) = mirror_from {
                text::reovim_text_reverse(text.as_mut_ptr().add(from), ptr::null_mut());
            }
            message::reovim_msg_puts(text.as_ptr(), normal.messages);
            text.clear();
        };
        for i in 0..count {
            let stp = &*sug.ga.data.cast::<Suggest>().add(i as usize);
            // The suggested word may replace only part of the bad word, add the not replaced
            // part. But only when it's not getting too long.
            let word = bytes(stp.word);
            let mut wcopy = word[..word.len().min(MAXWLEN)].to_vec();
            let el = sug.badlen - stp.orglen;
            if el > 0 && stp.wordlen + el <= MAXWLEN as i32 {
                wcopy.truncate(stp.wordlen as usize);
                let rest =
                    core::slice::from_raw_parts(sug.badptr.add(stp.orglen as usize), el as usize);
                wcopy.extend_from_slice(rest);
            }
            if let Some(nul) = wcopy.iter().position(|b| *b == 0) {
                wcopy.truncate(nul);
            }
            text.extend_from_slice(format!("{:2}", i + 1).as_bytes());
            put(&mut text, rl.then_some(0));
            text.extend_from_slice(b" \"");
            text.extend_from_slice(&wcopy);
            text.push(b'"');
            put(&mut text, None);

            // The word may replace more than "su_badlen".
            if sug.badlen < stp.orglen {
                (h.message)(M_REPLACES, stp.orglen, sug.badptr);
            }
            if *msg.verbose_level > 0 {
                // Add the score.
                let line = if sps_flags & (SPS_DOUBLE | SPS_BEST) != 0 {
                    format!(
                        " ({}{} - {})",
                        if stp.salscore { "s " } else { "" },
                        stp.score,
                        stp.altscore
                    )
                } else {
                    format!(" ({})", stp.score)
                };
                text.extend_from_slice(line.as_bytes());
                // skip the space when mirroring
                message::reovim_msg_advance(30, normal.messages);
                put(&mut text, rl.then_some(1));
            }
            if !ui::reovim_ui_has(normal.ui_messages as i32, msg.ui) || i < count - 1 {
                message::reovim_msg_putchar(i32::from(b'\n'), normal.messages);
            }
        }
        // Ask for choice.
        let mut mouse_used = false;
        *msg.command_rightleft.cast_mut() = false;
        *msg.column = 0;
        let mut selected = input_prompt::reovim_prompt_for_input(
            ptr::null_mut(),
            0,
            false,
            &mut mouse_used,
            msg.prompt_input,
        );
        if mouse_used {
            selected = count + 1 - (*prompt_host.command_row - *(*prompt_host.buffers).mouse_row);
        }
        *msg.lines_left = *msg.rows;
        *msg.scroll = msg_scroll_save;
        selected
    }
}
/// "z=": find the badly spelled word under or after the cursor, ask the user for a
/// replacement (or take suggestion `count`) and make it.
unsafe fn suggest(h: &CommandHost, count: i32) {
    unsafe {
        let find = &*h.find;
        let drive = &*find.drive;
        let sound = &*drive.sound;
        let list = &*sound.list;
        let sc = &*list.score;
        let nav = suggest_list::nav(list);
        let d = suggest_list::dict(list);
        let c = suggest_list::chars(list);
        let normal = &*h.normal;
        let msg = &*normal.messages;
        let cursor = || (*c.window).cast::<u8>().add(nav.offsets[1]).cast::<Pos>();
        let spell_slot = || (*c.window).cast::<u8>().add(c.offsets[1]).cast::<i32>();
        let prev_cursor = *cursor();
        let mut badlen = 0;
        let msg_scroll_save = *msg.scroll;
        let wo_spell_save = *spell_slot();

        'skip: {
            if wo_spell_save == 0 {
                language::reovim_spell_language_parse_direct(*c.window);
                *spell_slot() = 1;
            }
            let spl = *characters::syntax(c, *c.window)
                .cast::<u8>()
                .add(c.offsets[2])
                .cast::<*const u8>();
            if *spl == 0 {
                (h.message)(M_NO_SPELL, 0, ptr::null());
                break 'skip;
            }

            if *normal.visual_active {
                // Use the Visually selected text as the bad word. But reject a multi-line
                // selection.
                let visual = *normal.visual.cast::<Pos>();
                if (*cursor()).lnum != visual.lnum {
                    ui::reovim_vim_beep(msg.shell_bell << 1, msg.ui);
                    break 'skip;
                }
                badlen = (*cursor()).col - visual.col;
                if badlen < 0 {
                    badlen = -badlen;
                } else {
                    (*cursor()).col = visual.col;
                }
                badlen += 1;
                (normal.end_visual_mode)();
                // make sure we don't include the NUL at the end of the line
                badlen = badlen.min((normal.cursor_line_len)() - (*cursor()).col);
            } else if navigation::reovim_spell_navigation_move(
                *c.window,
                FORWARD,
                SMT_ALL,
                true,
                ptr::null_mut(),
                list.navigation,
            ) == 0
                || (*cursor()).col > prev_cursor.col
            {
                // Find the start of the badly spelled word. No bad word or it starts after
                // the cursor: use the word under the cursor.
                *cursor() = prev_cursor;
                let curline = (normal.cursor_line_ptr)().cast::<u8>();
                let mut p = curline.add((*cursor()).col as usize);
                // Backup to before start of word.
                while p > curline && characters::reovim_spell_isword_nmw(p, *c.window, d.characters)
                {
                    p = p.sub(mbyte::reovim_utf_head_off(curline, p.sub(1), c.mbyte) as usize + 1);
                }
                // Forward to start of word.
                while *p != 0 && !characters::reovim_spell_isword_nmw(p, *c.window, d.characters) {
                    p = p.add(suggest_score::char_len(sc, p) as usize);
                }
                if !characters::reovim_spell_isword_nmw(p, *c.window, d.characters) {
                    // No word found.
                    (normal.beep_flush)();
                    break 'skip;
                }
                (*cursor()).col = p.offset_from(curline) as i32;
            }

            // Get the word and its length. Figure out if the word should be capitalised.
            let need_cap = navigation::reovim_spell_navigation_cap(
                *c.window,
                (*cursor()).lnum,
                (*cursor()).col,
                list.navigation,
            );

            // Make a copy of current line since autocommands may free the line.
            let len = (normal.cursor_line_len)() as usize;
            let line = allocation::xmalloc(len + 1).cast::<u8>();
            ptr::copy_nonoverlapping((normal.cursor_line_ptr)().cast::<u8>(), line, len);
            *line.add(len) = 0;
            *find.timeout = 5000;

            // Get the list of suggestions. Limit to 'lines' - 2 or the number in
            // 'spellsuggest', whatever is smaller.
            let mut sug = mem::zeroed::<SugInfo>();
            let limit = (*drive.sps_limit).min(*msg.rows - 2);
            suggest_drive::find_suggest(
                find,
                line.add((*cursor()).col as usize),
                badlen,
                &mut sug,
                limit,
                true,
                need_cap,
                true,
            );

            let mut selected = count;
            message::reovim_msg_ext_set_kind(c"confirm".as_ptr().cast(), normal.messages);
            if sug.ga.len <= 0 {
                (h.message)(M_NO_SUGGESTIONS, 0, ptr::null());
            } else if count > 0 {
                if count > sug.ga.len {
                    (h.message)(M_ONLY, sug.ga.len, ptr::null());
                }
            } else {
                selected = choose(h, &sug, msg_scroll_save);
            }

            if selected > 0 && selected <= sug.ga.len && undo::reovim_undo_save_cursor(h.undo) == OK
            {
                // Save the from and to text for :spellrepall.
                let stp = *sug.ga.data.cast::<Suggest>().add(selected as usize - 1);
                let word = bytes(stp.word);
                let after = sug.badptr.add(stp.orglen as usize);
                allocation::xfree((*d.replacement[1]).cast());
                *d.replacement[1] = ptr::null_mut();
                allocation::xfree((*d.replacement[0]).cast());
                *d.replacement[0] = ptr::null_mut();
                if sug.badlen > stp.orglen {
                    // Replacing less than "su_badlen", append the remainder to repl_to.
                    let rest = bytes(after);
                    let rest = &rest[..rest.len().min((sug.badlen - stp.orglen) as usize)];
                    let mut to = [word, rest].concat();
                    to.truncate(IOSIZE - 1);
                    to.push(0);
                    *d.replacement[1] =
                        allocation::xmemdupz(sug.badptr.cast(), sug.badlen as usize);
                    *d.replacement[0] = allocation::xstrdup(to.as_ptr());
                } else {
                    // Replacing su_badlen or more, use the whole word.
                    *d.replacement[1] =
                        allocation::xmemdupz(sug.badptr.cast(), stp.orglen as usize);
                    *d.replacement[0] = allocation::xstrdup(stp.word);
                }

                // Replace the word.
                let line_len = bytes(line).len();
                let p =
                    allocation::xmalloc(line_len - stp.orglen as usize + stp.wordlen as usize + 1)
                        .cast::<u8>();
                let col = sug.badptr.offset_from(line) as usize;
                ptr::copy(line, p, col);
                ptr::copy_nonoverlapping(word.as_ptr(), p.add(col), word.len() + 1);
                let tail = bytes(after);
                ptr::copy_nonoverlapping(tail.as_ptr(), p.add(col + word.len()), tail.len() + 1);

                // For redo we use a change-word command.
                let buffers = (*nav.input).buffers;
                input_buffer::reovim_ResetRedobuff(buffers);
                input_buffer::reovim_AppendToRedobuff(c"ciw".as_ptr().cast(), buffers);
                input_buffer::reovim_AppendToRedobuffLit(
                    p.add(col),
                    stp.wordlen + sug.badlen - stp.orglen,
                    buffers,
                );
                input_buffer::reovim_AppendCharToRedobuff(ESC, buffers);

                memline::reovim_ml_replace_current(
                    (*cursor()).lnum,
                    p,
                    false,
                    (*h.changes).memline,
                );
                (*cursor()).col = col as i32;
                change::reovim_change_inserted(
                    (*cursor()).lnum,
                    col as i32,
                    stp.orglen,
                    stp.wordlen,
                    h.changes,
                );
            } else {
                *cursor() = prev_cursor;
            }

            suggest_list::find_cleanup(list, &mut sug);
            allocation::xfree(line.cast());
        }
        *spell_slot() = wo_spell_save;
    }
}
/// # Safety
/// Host is the Native `z=` command Host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugcommand(count: i32, host: *const CommandHost) {
    unsafe { suggest(&*host, count) }
}

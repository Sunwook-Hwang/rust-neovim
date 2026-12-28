//! Navigation owns temporary decoration state and preserves live line/regex boundaries.
use crate::{
    spell_characters as characters, spell_lookup as lookup, spell_suggest_drive,
    spell_window::SpellBlock,
    upcalls::{
        reovim_upcall_l2s_ml_with_line as ml_with_line,
        reovim_upcall_l3_decor_spell_col as decor_spell_col,
        reovim_upcall_l3_decor_state_pop as decor_state_pop,
        reovim_upcall_l3_decor_state_push as decor_state_push,
        reovim_upcall_l3_nav_wrap_warn as nav_wrap_warn,
        reovim_upcall_l3_syn_can_spell as syn_can_spell,
        reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
        reovim_upcall_l6u_syn_present as syntax_present,
    },
};
use core::sync::atomic::{AtomicBool, Ordering};
use reovim_base::Position;
use reovim_base::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, win};
use reovim_base::{found_names::FoundNames, text::stored_text};

const HLF_SPB: i32 = 37;
const HLF_SPR: i32 = 39;
const OPT_SPO_FLAG_NOPLAINBUFFER: u32 = 2;

#[allow(non_upper_case_globals)]
static spell_expand_need_cap: AtomicBool = AtomicBool::new(false);

fn buffer(window: LiveWindow<'_>) -> LiveBuffer<'_> {
    window.buffer().expect("a window shows a buffer")
}
/// Runs `read` on line `n` of the buffer in `w`. `read` reads no other line.
fn read_line<R: Default>(w: LiveWindow<'_>, n: i32, mut read: impl FnMut(&[u8]) -> R) -> R {
    let mut result = R::default();
    ml_with_line(buffer(w), n, &mut |line| result = read(stored_text(line)));
    result
}
/// How many blanks `line` starts with.
fn leading_blanks(line: &[u8]) -> usize {
    line.iter()
        .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
        .count()
}
/// Where the character in front of `at` starts, its composing characters included.
pub(crate) fn char_before(line: &core::ffi::CStr, at: usize) -> usize {
    let bytes = line.to_bytes();
    characters::char_before(bytes, at.min(bytes.len()))
}
/// `check_need_cap()`: whether a word at `col` of line `n` has to start with a capital, because
/// 'spellcapcheck' matches the text in front of it or it is the first one.
pub fn needs_cap(w: LiveWindow<'_>, n: i32, col: i32) -> bool {
    let Some(program) = SpellBlock::of_window(w).cap_program() else {
        return false;
    };
    // The text in front of the word is `text[..end]`; what follows is for the pattern.
    let (text, end);
    if col == 0 || read_line(w, n, |line| leading_blanks(line) as i32) >= col {
        if n == 1 {
            return true;
        }
        let mut previous = read_line(w, n - 1, <[u8]>::to_vec);
        if leading_blanks(&previous) == previous.len() {
            return true;
        }
        // The line break is a blank too.
        previous.extend_from_slice(b" \0");
        end = previous.len() - 1;
        text = previous;
    } else {
        text = read_line(w, n, |line| [line, &[0]].concat());
        end = (col as usize).min(text.len() - 1);
    }
    let mut matched = crate::regex_types::Match::new(Some(program), false);
    let mut pos = end;
    while pos > 0 {
        pos = characters::char_before(&text[..end], pos);
        let rest = &text[pos..];
        if pos == 0 || characters::starts_plain_word(w, rest) {
            break;
        }
        if matched.is_match_start(rest)
            && matched
                .range(0)
                .is_some_and(|(_, length)| pos + length == end)
        {
            return true;
        }
    }
    false
}
/// `spell_move_to()`: puts the cursor of `window` on the next badly spelled word in direction `dir`,
/// for `behavior` 1 and 2 on the next bad or rare one. Gives the length of the word, 0 when there is
/// none, and its highlight in `attribute`.
pub fn move_to(
    mut window: LiveWindowMut<'_>,
    dir: i32,
    behavior: i32,
    current_line: bool,
    attribute: Option<&mut i32>,
) -> usize {
    let w = window.as_ref();
    if characters::no_check(w) {
        return 0;
    }
    let saved = decor_state_push();
    let found = find_bad_word(w, dir, behavior, current_line);
    decor_state_pop(saved);
    let Some(found) = found else {
        return 0;
    };
    if let (1, Some(attribute)) = (dir, attribute) {
        *attribute = found.bad;
    }
    if found.length != 0 {
        window.write(win::CURSOR, found.start);
    }
    found.length
}
/// A badly spelled word in the buffer.
struct BadWord {
    start: Position,
    length: usize,
    /// Its highlight.
    bad: i32,
}
fn find_bad_word(
    w: LiveWindow<'_>,
    dir: i32,
    behavior: i32,
    current_line: bool,
) -> Option<BadWord> {
    let cursor = w.read(win::CURSOR);
    let has_syntax = syntax_present(w);
    let mut found: Option<BadWord> = None;
    // The line with the start of the next one, and a NUL behind them.
    let mut data: Vec<u8> = Vec::new();
    let mut skip = 0;
    let mut capcol: i32 = -1;
    let mut found_one = false;
    let mut wrapped = false;
    let mut n = cursor.line;
    let mut decor_line = -1;
    while !reovim_base::editor_globals::got_int() {
        data.clear();
        read_line(w, n, |line| data.extend_from_slice(line));
        let end = data.len();
        let blanks = leading_blanks(&data);
        if n == 1 {
            capcol = 0;
        }
        if capcol == 0
            || (current_line
                && w.as_ptr() == reovim_base::live_state::current_window_ptr()
                && needs_cap(w, n, blanks as i32))
        {
            capcol = blanks as i32;
        }
        data.resize(end + 254, 0);
        if n < buffer(w).line_count() {
            read_line(w, n + 1, |next| {
                characters::cat_line_bytes(&mut data[end..], next);
            });
        }
        let mut bad = None;
        let mut at = skip;
        let checker = lookup::LineChecker::new(w);
        while at < end {
            if dir == -1 && n == cursor.line && !wrapped && at as i32 >= cursor.col {
                break;
            }
            let checked = checker.check(&data[at..], Some(&mut capcol), false);
            let length = checked.len;
            bad = checked.bad;
            if let Some(kind) = bad
                && (behavior == 0
                    || (behavior == 1 && kind == HLF_SPB)
                    || (behavior == 2 && kind == HLF_SPR))
            {
                let col = at as i32;
                let last = if current_line {
                    col + length as i32
                } else {
                    col
                };
                if dir == -1 || n != cursor.line || wrapped || last > cursor.col {
                    let no_plain =
                        SpellBlock::of_window(w).options() & OPT_SPO_FLAG_NOPLAINBUFFER != 0;
                    let allowed = match decor_spell_col(w, n, &mut decor_line, col) {
                        1 => true,
                        0 => false,
                        _ if has_syntax => syn_can_spell(w, n, col),
                        _ => !no_plain,
                    };
                    if allowed {
                        found_one = true;
                        // Going back the cursor goes behind the word in this line.
                        let col = if dir == 1 { col } else { last };
                        let word = BadWord {
                            start: Position {
                                line: n,
                                col,
                                extra: 0,
                            },
                            length,
                            bad: kind,
                        };
                        if dir == 1 {
                            return Some(word);
                        }
                        // Look further, for the last one in front of the cursor.
                        found = Some(word);
                    } else {
                        bad = None;
                    }
                } else {
                    found_one = true;
                }
            }
            at += length;
            capcol -= length as i32;
        }
        if dir == -1 && found.is_some() {
            return found;
        }
        if current_line || n == cursor.line && wrapped {
            break;
        }
        if dir == -1 {
            if n > 1 {
                n -= 1;
            } else if !reovim_base::live_state::wrapscan() {
                break;
            } else {
                n = buffer(w).line_count();
                wrapped = true;
                nav_wrap_warn(true);
            }
            capcol = -1;
        } else {
            if n < buffer(w).line_count() {
                n += 1;
            } else if !reovim_base::live_state::wrapscan() {
                break;
            } else {
                n = 1;
                wrapped = true;
                nav_wrap_warn(false);
            }
            if n == cursor.line && !found_one {
                break;
            }
            // The words of the next line that were looked at with the end of this one.
            skip = if bad.is_none() {
                at.saturating_sub(end)
            } else {
                0
            };
            capcol -= 1;
            if blanks == end {
                capcol = 0;
            }
        }
        line_breakcheck();
    }
    None
}
/// The column of the word in the cursor line that ends before `start`.
pub fn word_start(start: i32) -> i32 {
    let window = reovim_base::live_state::current_window().expect("curwin is set");
    if characters::no_check(window) {
        return start;
    }
    read_line(window, window.read(win::CURSOR).line, |line| {
        let mut pos = (start.max(0) as usize).min(line.len());
        while pos > 0 {
            pos = characters::char_before(line, pos);
            if characters::starts_plain_word(window, &line[pos..]) {
                break;
            }
        }
        let mut col = 0;
        while pos > 0 {
            col = pos as i32;
            pos = characters::char_before(line, pos);
            if !characters::starts_word(window, &line[pos..]) {
                break;
            }
            col = 0;
        }
        col
    })
}
/// Notes whether the word at `col` needs a capital, for `expand`.
pub fn expand_cap(col: i32) {
    let window = reovim_base::live_state::current_window().expect("curwin is set");
    let need_cap = needs_cap(window, window.read(win::CURSOR).line, col);
    spell_expand_need_cap.store(need_cap, Ordering::Relaxed);
}
/// What the badly spelled word `pattern` could be, for Insert mode completion.
pub fn expand(pattern: &core::ffi::CStr) -> FoundNames {
    spell_suggest_drive::suggest_list_of(
        pattern,
        100,
        spell_expand_need_cap.load(Ordering::Relaxed),
        true,
    )
}
/// Moves the cursor of `window` back to a badly spelled word in its line. Gives the length of that.
pub fn to_previous_bad_word(window: LiveWindowMut<'_>) -> usize {
    move_to(window, -1, 0, true, None)
}

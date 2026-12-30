//! Match Vimscript/Ex entry controllers directly reuse Rust list/value and match logic.
use super::*;
use crate::{
    value::ex_command::ExCommand,
    value::{Value, ValueMut, ValueRef},
};
use reovim_base::live_state;
fn number(tv: &Value) -> i32 {
    ValueRef::from_value(tv).number_or_zero() as i32
}

/// The string form of `tv`; empty after a type error was reported.
fn string<'b>(tv: &'b Value, buf: &'b mut [u8; 65]) -> &'b [u8] {
    ValueRef::from_value(tv).str_bytes(buf).unwrap_or(b"")
}

/// `pos{index}`: the `getmatches()`/`setmatches()` key of a position entry.
fn position_key(index: usize) -> Vec<u8> {
    format!("pos{index}").into_bytes()
}

/// Pure Safe Rust check for `:match none` argument (case-insensitive `"none"` followed by whitespace or Ex command end).
fn is_ex_match_none(arg: &[u8]) -> bool {
    arg.len() >= 4
        && arg[..4].eq_ignore_ascii_case(b"none")
        && match arg.get(4).copied() {
            None => true,
            Some(b) => {
                matches!(b, b' ' | b'\t') || reovim_base::text::ends_excmd_byte(b as i8 as i32)
            }
        }
}

/// The arguments that `matchadd()` and `matchaddpos()` take after the pattern or the positions.
struct MatchOptions<'w> {
    priority: i32,
    id: i32,
    conceal: i32,
    window: LiveWindowMut<'w>,
}

impl MatchOptions<'_> {
    /// `[priority [, id [, dict]]]`; `None` after an error was reported.
    fn parse(args: &[Value]) -> Option<Self> {
        let mut options = Self {
            priority: 10,
            id: -1,
            conceal: 0,
            window: live_state::current_window_mut()?,
        };
        let mut given = args.iter().take_while(|arg| arg.kind() != 0);
        let mut error = false;
        if let Some(priority) = given.next() {
            options.priority = priority.get_number(Some(&mut error)) as i32;
        }
        if let Some(id) = given.next() {
            options.id = id.get_number(Some(&mut error)) as i32;
        }
        if let Some(dict) = given.next() {
            options.apply_dict(dict)?;
        }
        (!error).then_some(options)
    }

    /// The `conceal` and `window` keys; `None` after an error was reported.
    fn apply_dict(&mut self, tv: &Value) -> Option<()> {
        if tv.kind() != 5 {
            report_match_error(MatchError::DictRequired, MatchErrorArg::Plain);
            return None;
        }
        let dict = tv.as_dict();
        if let Some(conceal) = dict.and_then(|dict| dict.find_value(b"conceal")) {
            self.conceal = conceal_char(string(&conceal, &mut [0u8; 65]));
        }
        if let Some(window) = dict.and_then(|dict| dict.find_value(b"window")) {
            let Some(found) = find_window_mut(&window) else {
                report_match_error(MatchError::InvalidWindow, MatchErrorArg::Plain);
                return None;
            };
            self.window = found;
        }
        Some(())
    }
}

/// Resolves a Vimscript window number or window ID to a live mutable window handle.
fn find_window_mut(val: &Value) -> Option<LiveWindowMut<'static>> {
    let win = value::window::find_win_by_nr_or_id_live(Some(ValueRef::from_value(val)))?;
    WindowId::from_ptr(win.as_ptr())?.live_mut()
}

/// The optional window argument `args[index]` (the current window when absent); `None`
/// after an invalid window was reported.
fn optional_window(args: &[Value], index: usize) -> Option<LiveWindowMut<'static>> {
    let Some(arg) = args.get(index) else {
        return live_state::current_window_mut();
    };
    let Some(win) = find_window_mut(arg) else {
        report_match_error(MatchError::InvalidWindow, MatchErrorArg::Plain);
        return None;
    };
    Some(win)
}

pub fn f_clearmatches(args: &mut [Value], _ret: &mut Value) {
    if let Some(mut window) = optional_window(args, 0) {
        clear_matches(&mut window);
    }
}

pub fn f_getmatches(args: &mut [Value], ret: &mut Value) {
    let window = optional_window(args, 0);
    let Some(out) = ret.alloc_list(-3) else {
        return;
    };
    let Some(window) = window else {
        return;
    };
    for item in matches_of(window.as_ref()).into_iter().flatten() {
        out.append_dict(match_info_dict(&item));
    }
}

/// The `getmatches()` dictionary describing `item`.
fn match_info_dict(item: &Match) -> value::shared::OwnedDict {
    let dict = value::shared::OwnedDict::new();
    match &item.matched {
        Matched::Pattern { text, program } => {
            if program.is_ready() {
                dict.add_bytes(b"pattern", text.to_bytes());
            }
        }
        Matched::Positions { list, .. } => {
            let set = list.iter().map(Cell::get).take_while(|p| p.line != 0);
            for (i, p) in set.enumerate() {
                let len = if p.col > 0 { 3 } else { 1 };
                dict.add_new_list(&position_key(i + 1), len, |list| {
                    list.append_number(i64::from(p.line));
                    if p.col > 0 {
                        list.append_number(i64::from(p.col));
                        list.append_number(i64::from(p.len));
                    }
                });
            }
        }
    }
    dict.add_bytes(b"group", &group_name(item.group));
    dict.add_number(b"priority", i64::from(item.priority));
    dict.add_number(b"id", i64::from(item.id));
    if item.conceal != 0 {
        let mut buf = [0u8; 6];
        let len = reovim_base::unicode::char2bytes_slice(item.conceal, &mut buf);
        dict.add_bytes(b"conceal", &buf[..len]);
    }
    dict
}

/// A `setmatches()` entry that has the required keys.
fn has_match_keys(entry: &DictRef) -> bool {
    let has = |key| entry.value(key).is_some();
    has(b"group") && (has(b"pattern") || has(b"pos1")) && has(b"priority") && has(b"id")
}

/// The values of `pos1` to `pos8`, up to the first missing key; `None` when one is not a List.
fn saved_positions(entry: &DictRef) -> Option<Vec<TypvalRef<'_>>> {
    (1..9)
        .map_while(|i| entry.value(&position_key(i)))
        .map(|pos| (pos.kind() == 4).then(|| TypvalRef::from_ref(pos)))
        .collect()
}

/// The entries of the `setmatches()` list; `None` after an error was reported.
fn saved_matches(list: &Value) -> Option<Vec<DictRef>> {
    let mut saved = Vec::new();
    for (index, entry) in (0i64..).zip(list.list_values().iter()) {
        let Some(dict) = entry.as_dict() else {
            report_match_error(MatchError::ListItemNotDict, MatchErrorArg::Number(index));
            return None;
        };
        let entry = DictRef::from_ref(dict);
        if !has_match_keys(&entry) {
            report_match_error(MatchError::ListItemMissingKey, MatchErrorArg::Number(index));
            return None;
        }
        saved.push(entry);
    }
    Some(saved)
}

pub fn f_setmatches(args: &mut [Value], ret: &mut Value) {
    let window = optional_window(args, 1);
    let mut ret = ValueMut::from_value(ret);
    ret.set_number(-1);
    let Some(list) = args.first() else {
        return;
    };
    if list.kind() != 4 {
        report_match_error(MatchError::ListRequired, MatchErrorArg::Plain);
        return;
    }
    let Some(mut window) = window else {
        return;
    };
    let Some(saved) = saved_matches(list) else {
        return;
    };
    clear_matches(&mut window);
    let mut failed = false;
    for entry in &saved {
        let pattern = entry.value(b"pattern");
        let positions = match pattern {
            Some(_) => Vec::new(),
            None => match saved_positions(entry) {
                Some(positions) => positions,
                None => return,
            },
        };
        let (mut group_buf, mut pattern_buf) = ([0u8; 65], [0u8; 65]);
        let group = entry.value(b"group");
        let group = group.map_or(&b""[..], |group| string(group, &mut group_buf));
        let number = |key| entry.value(key).map_or(0, number);
        let (priority, id) = (number(b"priority"), number(b"id"));
        let conceal = entry
            .value(b"conceal")
            .map_or(0, |conceal| conceal_char(string(conceal, &mut [0u8; 65])));
        let target = match pattern {
            Some(pattern) => MatchTarget::Pattern(string(pattern, &mut pattern_buf)),
            None => MatchTarget::Positions(positions),
        };
        failed |= match_add(&mut window, group, target, priority, id, conceal) != id;
    }
    if !failed {
        ret.set_number(0);
    }
}

pub fn f_matchadd(args: &[Value], ret: &mut Value) {
    let mut ret = ValueMut::from_value(ret);
    ret.set_number(-1);
    let [group, pattern, rest @ ..] = args else {
        return;
    };
    let (mut group_buf, mut pattern_buf) = ([0u8; 65], [0u8; 65]);
    let group = ValueRef::from_value(group).str_bytes(&mut group_buf);
    let pattern = ValueRef::from_value(pattern).str_bytes(&mut pattern_buf);
    let (Some(group), Some(pattern)) = (group, pattern) else {
        return;
    };
    let Some(MatchOptions {
        priority,
        id,
        conceal,
        mut window,
    }) = MatchOptions::parse(rest)
    else {
        return;
    };
    if (1..=3).contains(&id) {
        report_match_error(
            MatchError::ReservedIdMatchAdd,
            MatchErrorArg::Number(i64::from(id)),
        );
        return;
    }
    let target = MatchTarget::Pattern(pattern);
    let added = match_add(&mut window, group, target, priority, id, conceal);
    ret.set_number(i64::from(added));
}

pub fn f_matchaddpos(args: &[Value], ret: &mut Value) {
    let mut ret = ValueMut::from_value(ret);
    ret.set_number(-1);
    let [group, positions, rest @ ..] = args else {
        return;
    };
    let mut group_buf = [0u8; 65];
    let Some(group) = ValueRef::from_value(group).str_bytes(&mut group_buf) else {
        return;
    };
    if positions.kind() != 4 {
        report_match_error(MatchError::MatchAddPosListArg, MatchErrorArg::Plain);
        return;
    }
    let Some(list) = positions.as_list().filter(|list| !list.is_empty()) else {
        return;
    };
    let Some(MatchOptions {
        priority,
        id,
        conceal,
        mut window,
    }) = MatchOptions::parse(rest)
    else {
        return;
    };
    if id == 1 || id == 2 {
        report_match_error(
            MatchError::ReservedIdMatchAddPos,
            MatchErrorArg::Number(i64::from(id)),
        );
        return;
    }
    let values = list.read();
    let target = MatchTarget::Positions(values.iter().map(TypvalRef::from_ref).collect());
    let added = match_add(&mut window, group, target, priority, id, conceal);
    ret.set_number(i64::from(added));
}

pub fn f_matcharg(args: &[Value], ret: &mut Value) {
    let Some(arg0) = args.first() else {
        return;
    };
    let id = number(arg0);
    let valid = (1..=3).contains(&id);
    let mut ret = ValueMut::from_value(ret);
    let Some(out) = ret.alloc_list(if valid { 2 } else { 0 }) else {
        return;
    };
    if !valid {
        return;
    }
    let item = live_state::current_window().and_then(|window| get_match(window, id));
    let (group, pattern) = match item.as_deref() {
        Some(item) => match &item.matched {
            Matched::Pattern { text, .. } => (group_name(item.group), text.to_bytes()),
            Matched::Positions { .. } => (group_name(item.group), &b""[..]),
        },
        None => (Vec::new(), &b""[..]),
    };
    out.append_bytes(&group);
    out.append_bytes(pattern);
}

pub fn f_matchdelete(args: &mut [Value], ret: &mut Value) {
    ret.set_number(match (optional_window(args, 1), args.first()) {
        (Some(mut window), Some(arg0)) => match_delete(&mut window, number(arg0), true) as i64,
        _ => -1,
    });
}

/// Length of the run of spaces and tabs that starts `bytes`.
fn white_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len())
}

/// `:match`, `:2match` and `:3match`.
pub fn ex_match(e: &mut ExCommand<'_>) {
    if e.line2 > 3 {
        report_match_error(MatchError::InvalidCmd, MatchErrorArg::Plain);
        return;
    }
    let id = e.line2;
    let mut curwin =
        crate::value::window::host::curwin_live_mut().expect("there is a current window");
    if e.skip == 0 {
        match_delete(&mut curwin, id, false);
    }
    let arg_text = e.arg_cstr();
    let text = arg_text.to_bytes();
    let at = |offset: usize| text.get(offset).copied().unwrap_or(0);
    let ends = |c: u8| reovim_base::text::ends_excmd_byte(c as i8 as i32);
    let end = if ends(at(0)) {
        0
    } else if is_ex_match_none(text) {
        4
    } else {
        let split = text
            .iter()
            .position(|&b| matches!(b, b' ' | b'\t'))
            .unwrap_or(text.len());
        let delimiter_at = split + white_len(&text[split..]);
        if delimiter_at == text.len() {
            report_match_error(MatchError::InvalidArg2, MatchErrorArg::Text(arg_text));
            return;
        }
        let delimiter = text[delimiter_at];
        let end =
            delimiter_at + 1 + regex::split_pattern(&text[delimiter_at + 1..], delimiter, true).end;
        if e.skip == 0 {
            let after = text.get(end + 1..).unwrap_or(&[]);
            if at(end) != 0 && !ends(at(end + 1 + white_len(after))) {
                let message = crate::upcalls_l4_eval::reovim_upcall_l4e_ex_errmsg(
                    c"E488: Trailing characters: %s",
                    CStr::from_bytes_until_nul(&arg_text.to_bytes_with_nul()[end..]).ok(),
                );
                e.set_error_text(Some(message));
                return;
            }
            if at(end) != delimiter {
                report_match_error(
                    MatchError::InvalidArg2,
                    MatchErrorArg::Text(&owned_text(&text[delimiter_at..])),
                );
                return;
            }
            match_add(
                &mut curwin,
                &text[..split],
                MatchTarget::Pattern(&text[delimiter_at + 1..end]),
                10,
                id,
                0,
            );
        }
        end
    };
    let next = text[end..].iter().position(|b| matches!(b, b'|' | b'\n'));
    e.set_next_in_arg(next.map(|next| end + next + 1));
}

#[cfg(test)]
mod matches_builtins_safe_tests {
    use super::{is_ex_match_none, owned_text, position_key, white_len};

    #[test]
    fn white_len_and_owned_text_cover_match_argument_slices() {
        assert_eq!(white_len(b""), 0);
        assert_eq!(white_len(b"x"), 0);
        assert_eq!(white_len(b" \t /x/"), 3);
        assert_eq!(white_len(b"  "), 2);
        assert_eq!(owned_text(b"Error").as_bytes(), b"Error");
        assert_eq!(owned_text(b"").as_bytes(), b"");
    }

    #[test]
    fn position_key_formats_indices() {
        assert_eq!(position_key(1), b"pos1");
        assert_eq!(position_key(8), b"pos8");
        assert_eq!(position_key(42), b"pos42");
    }

    #[test]
    fn is_ex_match_none_matches_case_insensitive_with_delimiters() {
        assert!(is_ex_match_none(b"none"));
        assert!(is_ex_match_none(b"NONE"));
        assert!(is_ex_match_none(b"NoNe "));
        assert!(is_ex_match_none(b"none\tfoo"));
        assert!(is_ex_match_none(b"none|echo 1"));
        assert!(!is_ex_match_none(b"none2"));
        assert!(!is_ex_match_none(b"non"));
        assert!(!is_ex_match_none(b""));
    }
}

//! IEMS preserves existing fold flags while rebuilding changed nested ranges.
use super::*;
use reovim_base::{columns::Columns, typed_refs::LiveBuffer};
/// How the level of a line is found. The methods that only read the text have their options here: no
/// user code runs during such an update, so the options of the window hold for all of it.
enum Getter<'a> {
    Indent(IndentRule<'a>),
    Expr,
    Marker(MarkerRule<'a>),
    Syntax,
    Diff,
}
impl Getter<'_> {
    fn extends(&self) -> bool {
        matches!(self, Self::Expr | Self::Marker(_) | Self::Syntax)
    }

    /// Whether nothing but the text of a line is looked at. The others can run code that asks for the
    /// folds or changes them.
    fn reads_text_only(&self) -> bool {
        matches!(self, Self::Indent(_) | Self::Marker(_))
    }
}
pub(super) struct IndentRule<'a> {
    buffer: LiveBuffer<'a>,
    /// 'foldignore'
    ignored: OptionBytes,
    /// 'foldnestmax'
    nestmax: i32,
    shiftwidth: i32,
    tabstop: i64,
    tabstops: Columns,
}
impl<'a> IndentRule<'a> {
    fn of(window: LiveWindow<'_>, buffer: LiveBuffer<'a>) -> Self {
        Self {
            buffer,
            ignored: window.read_cstr_bytes(reovim_state::typed_refs::win::FOLDIGNORE),
            nestmax: window
                .read(reovim_state::typed_refs::win::FOLDNESTMAX)
                .max(0) as i32,
            shiftwidth: retired::get_sw_value(buffer),
            tabstop: buffer.read(reovim_state::typed_refs::buf::TABSTOP_VALUE),
            tabstops: buffer.tabstops(),
        }
    }

    /// Whether a line that begins with `byte` has no level of its own. As in C, a byte of the line is
    /// looked for as the character of that number.
    fn ignores(&self, byte: u8) -> bool {
        if byte.is_ascii() {
            return self.ignored.contains(&byte);
        }
        let mut room = [0; 4];
        let character = char::from(byte).encode_utf8(&mut room).as_bytes();
        self.ignored
            .windows(character.len())
            .any(|part| part == character)
    }
}
pub(super) fn indent_level(rule: &IndentRule<'_>, info: &mut FoldLine) {
    let line = info.line + info.offset;
    let indent = crate::storage::memline::with_buf_line(rule.buffer, line, |text| {
        let spaces = text.iter().position(|&byte| byte != b' ')?;
        let (first, indent) = if text[spaces] == b'\t' {
            (
                *text.iter().find(|byte| !matches!(byte, b' ' | b'\t'))?,
                reovim_base::render::indent_size_ts_bytes(text, rule.tabstop, &rule.tabstops),
            )
        } else {
            (text[spaces], spaces as i32)
        };
        // The text of a line ends at a NUL.
        (first != 0 && !rule.ignores(first)).then_some(indent)
    });
    let level = match indent {
        Some(indent) => indent / rule.shiftwidth,
        None if line == 1 || line == rule.buffer.line_count() => 0,
        None => -1,
    };
    info.level = level.min(rule.nestmax);
}
pub(super) fn expr_level(info: &mut FoldLine) {
    let line = info.line + info.offset;
    let Some(window) = info.window.live() else {
        return;
    };
    let previous = reovim_base::live_state::current_window().and_then(LiveWindow::id);
    reovim_base::live_state::set_current_window(Some(window));
    reovim_base::live_state::set_current_buffer(window.buffer());
    retired::reovim_fold_native_set_number(retired::VV_LNUM, i64::from(line));
    info.start = 0;
    info.previous_end = info.end;
    info.end = 21;
    if line <= 1 {
        info.level = 0;
    }
    let key = reovim_base::editor_globals::key_typed();
    let (number, character) = retired::eval_foldexpr(window);
    reovim_base::editor_globals::set_key_typed(key);
    match character as u8 {
        b'a' => {
            if info.level >= 0 {
                info.level += number;
                info.next_level = info.level;
            }
            info.start = number;
        }
        b's' => {
            if info.level >= 0 {
                info.next_level = if number > info.level {
                    0
                } else {
                    info.level - number
                };
                info.end = info.next_level + 1;
            }
        }
        b'>' => {
            info.level = number;
            info.next_level = number;
            info.start = 1;
        }
        b'<' => {
            info.next_level = info.level.min(number - 1);
            info.end = number;
        }
        b'=' => {
            info.next_level = info.level;
        }
        _ => {
            info.next_level = if number < 0 { info.level } else { number };
            info.level = number;
        }
    }
    if info.level < 0 {
        if line <= 1 {
            info.level = 0;
            info.next_level = 0;
        }
        if crate::value::window::host::curbuf_live().is_some_and(|b| line == b.line_count()) {
            info.next_level = 0;
        }
    }
    let previous = previous.and_then(WindowId::live);
    reovim_base::live_state::set_current_window(previous);
    reovim_base::live_state::set_current_buffer(previous.and_then(LiveWindow::buffer));
}
pub(super) fn syntax_level(info: &mut FoldLine) {
    let line = info.line + info.offset;
    let Some(window) = info.window.live() else {
        return;
    };
    let line_count = window.buffer().map_or(0, |b| b.line_count());
    info.start = 0;
    info.level = retired::syn_get_foldlevel(window, line);
    if line < line_count {
        let next = retired::syn_get_foldlevel(window, line + 1);
        if next > info.level {
            info.start = next - info.level;
            info.level = next;
        }
    }
}
pub(super) fn diff_level(info: &mut FoldLine) {
    let Some(window) = info.window.live() else {
        return;
    };
    info.level = i32::from(retired::diff_infold(window, info.line + info.offset));
}
fn get_level(getter: &Getter<'_>, info: &mut FoldLine) {
    match getter {
        Getter::Indent(rule) => indent_level(rule, info),
        Getter::Expr => expr_level(info),
        Getter::Marker(rule) => marker_level(rule, info),
        Getter::Syntax => syntax_level(info),
        Getter::Diff => diff_level(info),
    }
}
/// Pure Safe Rust lookup for an existing fold slot reusable at `start_line`/`first_line`.
/// Preserves the exact C short-circuit order: returns `Ok(idx)` when an existing fold slot
/// can be reused, or `Err(insert_idx)` for where a new fold should be inserted.
#[allow(clippy::too_many_arguments)]
fn find_reusable_fold(
    folds: &FoldList,
    start_line: i32,
    first_line: i32,
    concatenate: i32,
    level: i32,
    depth: i32,
    line: i32,
    saved_line: i32,
) -> Result<usize, usize> {
    if folds.is_empty() {
        return Err(0);
    }
    match folds.find(start_line) {
        Ok(idx) => return Ok(idx),
        Err(idx) if idx < folds.len() && folds[idx].top <= first_line => return Ok(idx),
        Err(_) => {}
    }
    match folds.find(first_line - concatenate) {
        Err(idx)
            if idx < folds.len()
                && ((level < depth && folds[idx].top < line)
                    || (level >= depth && folds[idx].top <= saved_line)) =>
        {
            Ok(idx)
        }
        found => found,
    }
}

/// The folds of a window while they are computed again, and the level of them that is worked on.
///
/// They are taken out of the window, so that a step costs the way down to its level and no search for
/// the window. Before a level is asked from code that can look at the folds or change them the window
/// gets them back ([`Self::compute`]): a 'foldexpr' sees what is done so far, as in nvim. So the level
/// is looked up at every step.
struct Level {
    window: WindowId,
    /// All folds of the window, `None` while the window has them.
    taken: Option<FoldList>,
    /// The folds around the level, from the outermost one: the index of each in its list.
    path: Vec<usize>,
}

impl Level {
    /// Runs `body` with the folds of the level, `None` when a fold around it or the window is gone.
    fn with<R>(&mut self, body: impl FnOnce(&mut FoldList) -> R) -> Option<R> {
        let mut folds = match &mut self.taken {
            Some(folds) => folds,
            taken => taken.insert(self.window.live()?.with_folds(mem::take)),
        };
        for &index in &self.path {
            folds = &mut folds.get_mut(index)?.nested;
        }
        Some(body(folds))
    }

    /// [`Self::with`] for the fold at `index`.
    fn with_fold<R>(&mut self, index: usize, body: impl FnOnce(&mut Fold) -> R) -> Option<R> {
        self.with(|folds| folds.get_mut(index).map(body)).flatten()
    }

    fn give_back(&mut self) {
        if let Some(folds) = self.taken.take()
            && let Some(window) = self.window.live()
        {
            window.with_folds(|place| *place = folds);
        }
    }

    /// [`get_level`] while the folds are computed.
    fn compute(&mut self, getter: &Getter<'_>, info: &mut FoldLine) {
        if !getter.reads_text_only() {
            self.give_back();
        }
        get_level(getter, info);
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        self.give_back();
    }
}

/// Computes the folds of one level from `start_line` to `bottom` again and returns the last line that
/// it did. `None` when user code that ran took the folds of the level away.
// The interrupt flag changes while the levels of the lines are computed.
#[allow(clippy::too_many_arguments, clippy::while_immutable_condition)]
fn recurse(
    folds: &mut Level,
    depth: i32,
    start_line: i32,
    info: &mut FoldLine,
    getter: &Getter<'_>,
    mut bottom: i32,
    outer_state: FoldState,
) -> Option<i32> {
    let window = folds.window;
    let mut fold_idx: Option<usize> = None;
    if matches!(getter, Getter::Marker(_)) && info.start <= info.level - depth && info.level > 0 {
        fold_idx = folds.with(|folds| {
            let (Ok(candidate) | Err(candidate)) = folds.find(start_line - 1);
            (candidate < folds.len() && folds[candidate].top < start_line).then_some(candidate)
        })?;
    }
    let mut level = depth;
    let mut nested_start = start_line;
    let first_line = info.line;
    let mut finish = false;
    let line_count = window.live()?.buffer().map_or(0, |b| b.line_count()) - info.offset;
    info.saved_line = info.line;
    while !reovim_base::editor_globals::got_int() {
        retired::line_breakcheck();
        level = info.level.min(20);
        if info.line > first_line && (depth > level - info.start || depth >= info.previous_end) {
            level = 0;
        }
        if info.line > bottom
            && !finish
            && let Some(idx) = fold_idx
        {
            if !getter.extends() {
                break;
            }
            let goes_on = folds.with_fold(idx, |fold| {
                let mut count = 0;
                if level >= depth {
                    let mut relative = info.line - fold.top;
                    let mut nested = &fold.nested;
                    while let Ok(child) = nested.find(relative) {
                        count += 1;
                        relative -= nested[child].top;
                        nested = &nested[child].nested;
                    }
                }
                if level < depth + count {
                    let (Ok(found) | Err(found)) = fold.nested.find(info.line - fold.top);
                    // Below the last nested fold this is the free slot after it: nvim reads that
                    // too, and it decides how far the levels are computed again.
                    if let Some(next) = fold.nested.slot_behind(found) {
                        bottom = next.top + next.len - 1 + fold.top;
                    }
                    true
                } else if fold.top + fold.len <= info.line && level >= depth {
                    finish = true;
                    true
                } else {
                    false
                }
            })?;
            if !goes_on {
                break;
            }
        }
        if fold_idx.is_none()
            && (level != depth
                || info.saved_line >= bottom
                || info.start != 0
                || info.previous_end <= 20
                || info.line == line_count)
        {
            while !reovim_base::editor_globals::got_int() {
                let concatenate = i32::from(info.start == 0 && info.previous_end > 20);
                let insert_mode = super::host::in_insert_mode();
                let line = &*info;
                fold_idx = folds.with(|folds| {
                    let mut idx = match find_reusable_fold(
                        folds,
                        start_line,
                        first_line,
                        concatenate,
                        level,
                        depth,
                        line.line,
                        line.saved_line,
                    ) {
                        Ok(idx) => idx,
                        Err(index) => {
                            let state = if outer_state == FoldState::Open || index == 0 {
                                outer_state
                            } else {
                                folds[index - 1].state
                            };
                            let by_hand = outer_state == FoldState::Open
                                || (index == 0 && outer_state != FoldState::ByLevel);
                            if by_hand && let Some(mut window) = window.live_mut() {
                                window.write(reovim_state::typed_refs::win::FOLD_MANUAL, true);
                            }
                            folds.insert(
                                index,
                                Fold {
                                    top: first_line,
                                    len: bottom - first_line + 1,
                                    state,
                                    ..Fold::default()
                                },
                            );
                            if getter.extends() {
                                finish = true;
                            }
                            retired::set_fold_changed(true);
                            return Some(index);
                        }
                    };
                    let fold = &mut folds[idx];
                    if fold.top + fold.len + concatenate <= first_line {
                        if fold.top >= start_line {
                            folds.remove(idx);
                        } else {
                            fold.len = start_line - fold.top;
                            adjust_safe(
                                &mut fold.nested,
                                fold.len,
                                i32::MAX,
                                i32::MAX,
                                0,
                                insert_mode,
                            );
                            retired::set_fold_changed(true);
                        }
                        return None;
                    }
                    if fold.top == first_line {
                    } else if fold.top >= start_line {
                        let moved = fold.top - first_line;
                        if moved > 0 {
                            adjust_safe(&mut fold.nested, 0, i32::MAX, moved, 0, insert_mode);
                        } else {
                            adjust_safe(
                                &mut fold.nested,
                                0,
                                -moved - 1,
                                i32::MAX,
                                moved,
                                insert_mode,
                            );
                        }
                        fold.len += moved;
                        fold.top = first_line;
                        fold.small.set(None);
                        retired::set_fold_changed(true);
                    } else if (line.start != 0 && level == depth) || first_line != start_line {
                        let (first, last) = if first_line != start_line {
                            (start_line, first_line)
                        } else {
                            (line.line, line.line)
                        };
                        let top = fold.top;
                        remove_safe(&mut fold.nested, first - top, last - top, insert_mode);
                        split_safe(folds, idx, first, last - 1);
                        retired::set_fold_changed(true);
                        idx += 1;
                        if getter.extends() {
                            finish = true;
                        }
                    }
                    if concatenate != 0
                        && idx > 0
                        && folds[idx].top == start_line
                        && folds[idx - 1].top + folds[idx - 1].len == start_line
                    {
                        merge_next(folds, idx - 1);
                        retired::set_fold_changed(true);
                        idx -= 1;
                    }
                    Some(idx)
                })?;
                if fold_idx.is_some() {
                    break;
                }
            }
        }
        if level < depth || info.line > line_count {
            break;
        }
        if level > depth
            && let Some(idx) = fold_idx
        {
            bottom = bottom.max(info.line);
            let (fold_top, fold_state) = folds.with_fold(idx, |fold| (fold.top, fold.state))?;
            info.line = info.saved_line - fold_top;
            info.offset += fold_top;
            folds.path.push(idx);
            let nested_bottom = recurse(
                folds,
                depth + 1,
                nested_start - fold_top,
                info,
                getter,
                bottom - fold_top,
                fold_state,
            );
            folds.path.pop();
            bottom = nested_bottom?;
            let fold_top = folds.with_fold(idx, |fold| fold.top)?;
            info.line += fold_top;
            info.saved_line += fold_top;
            info.offset -= fold_top;
            bottom += fold_top;
            nested_start = info.line;
        } else {
            info.line = info.saved_line;
            let next_line = info.line + 1;
            while !reovim_base::editor_globals::got_int() {
                retired::set_prev_level(info.line, info.level);
                info.line += 1;
                if info.line > line_count {
                    break;
                }
                info.level = info.next_level;
                folds.compute(getter, info);
                if info.level >= 0 || info.previous_end <= 20 {
                    break;
                }
            }
            retired::clear_prev_level();
            if info.line > line_count {
                break;
            }
            info.saved_line = info.line;
            info.line = next_line;
        }
    }
    let Some(idx) = fold_idx else {
        return Some(bottom);
    };
    let insert_mode = super::host::in_insert_mode();
    folds.with(|folds| {
        let f = folds.get_mut(idx)?;
        if f.len < info.line - f.top {
            f.len = info.line - f.top;
            f.small.set(None);
            retired::set_fold_changed(true);
        } else if f.top + f.len > line_count {
            f.len = line_count - f.top + 1;
        }
        let top = f.top;
        if remove_safe(
            &mut f.nested,
            nested_start - top,
            info.line - 1 - top,
            insert_mode,
        ) {
            retired::set_fold_changed(true);
        }
        if level < depth && f.len != info.line - top {
            if top + f.len - 1 > bottom {
                if getter.extends() {
                    bottom = top + f.len - 1;
                    f.len = info.line - top;
                } else {
                    split_safe(folds, idx, info.line, bottom);
                }
            } else {
                f.len = info.line - top;
            }
            retired::set_fold_changed(true);
        }
        while let Some(next) = folds.get_mut(idx + 1)
            && next.top <= info.line
        {
            if next.top + next.len > info.line {
                if next.top < info.line {
                    retired::set_fold_changed(true);
                    let gone = info.line - next.top;
                    adjust_safe(&mut next.nested, 0, gone - 1, i32::MAX, -gone, insert_mode);
                    next.len -= gone;
                    next.top = info.line;
                }
                if level >= depth {
                    retired::set_fold_changed(true);
                    merge_next(folds, idx);
                }
                break;
            }
            retired::set_fold_changed(true);
            folds.remove(idx + 1);
        }
        Some(bottom.max(info.line - 1))
    })?
}
// Breakcheck/evaluation callbacks can change the shared Native interrupt flag.
#[allow(clippy::while_immutable_condition)]
pub(super) fn update(w: LiveWindow<'_>, mut top: i32, mut bottom: i32) {
    if retired::invalid_top() != 0 {
        return;
    }
    let Some(window) = w.id() else {
        return;
    };
    let buf_lines = |win: LiveWindow<'_>| win.buffer().map_or(0, |b| b.line_count());
    if w.read(reovim_state::typed_refs::win::FOLDINVALID) {
        top = 1;
        bottom = buf_lines(w);
        w.to_mut()
            .write(reovim_state::typed_refs::win::FOLDINVALID, false);
        w.read_folds(|folds| small_maybe_safe(folds));
    }
    if window_method(w, 0, b'd') {
        let diff_context = reovim_base::editor_globals::diff_context();
        top = if top > diff_context {
            top - diff_context
        } else {
            1
        };
        bottom += diff_context;
    }
    top = top.min(buf_lines(w));
    retired::set_fold_changed(false);
    let mut info = FoldLine {
        window,
        line: 0,
        offset: 0,
        saved_line: 0,
        level: 0,
        next_level: -1,
        start: 0,
        end: 21,
        previous_end: 21,
    };
    retired::set_invalid_range(top, bottom);
    let getter;
    let Some(buffer) = w.buffer() else {
        return;
    };
    if window_method(w, 2, b'r') {
        getter = Getter::Marker(MarkerRule::of(w, buffer));
        if top > 1 {
            let previous = w.read_folds(|folds| level_safe(folds, top - 1));
            info.line = top - 1;
            info.level = previous;
            get_level(&getter, &mut info);
            info.level = if info.level > previous {
                previous - (info.level - info.next_level)
            } else {
                info.next_level
            };
        }
        info.line = top;
        get_level(&getter, &mut info);
    } else {
        info.line = top;
        if window_method(w, 1, b'x') {
            getter = Getter::Expr;
            if top > 1 {
                info.line -= 1;
            }
        } else if window_method(w, 0, b's') {
            getter = Getter::Syntax;
        } else if window_method(w, 0, b'd') {
            getter = Getter::Diff;
        } else {
            getter = Getter::Indent(IndentRule::of(w, buffer));
            if top > 1 {
                info.line -= 1;
            }
        }
        info.level = -1;
        while !reovim_base::editor_globals::got_int() {
            info.next_level = -1;
            get_level(&getter, &mut info);
            if info.level >= 0 {
                break;
            }
            info.line -= 1;
        }
    }
    if matches!(getter, Getter::Syntax) {
        let end = w.with_folds(|folds| {
            let mut list = &*folds;
            let mut end = None;
            let mut depth = 0;
            let mut start = 0;
            let mut relative = info.line;
            while depth < info.level {
                let Ok(idx) = list.find(relative) else {
                    break;
                };
                let fold = &list[idx];
                depth += 1;
                start += fold.top;
                end = Some(start + fold.len);
                relative -= fold.top;
                list = &fold.nested;
            }
            end.filter(|_| depth == info.level)
        });
        if let Some(end) = end {
            bottom = bottom.max(end);
        }
    }
    let mut folds = Level {
        window,
        taken: None,
        path: Vec::new(),
    };
    let mut start = info.line;
    let mut end = bottom;
    if start > end && end < buf_lines(w) {
        end = start;
    }
    while !reovim_base::editor_globals::got_int() {
        if info.line > buf_lines(w) {
            break;
        }
        if info.line > end {
            if !getter.extends() {
                break;
            }
            let new_end = folds.with(|folds| {
                let last_line = |fold: &Fold| fold.top + fold.len - 1;
                if start <= end
                    && let Ok(idx) = folds.find(end)
                    && last_line(&folds[idx]) > end
                {
                    return Some(last_line(&folds[idx]));
                }
                if info.level == 0
                    && let Ok(idx) = folds.find(info.line)
                    && folds[idx].top < info.line
                {
                    return Some(last_line(&folds[idx]));
                }
                (matches!(getter, Getter::Syntax) && level_safe(folds, info.line) != info.level)
                    .then_some(info.line)
            });
            let Some(new_end) = new_end.flatten() else {
                break;
            };
            end = new_end;
        }
        if info.level > 0 {
            retired::set_invalid_range(info.line, end);
            let done = recurse(
                &mut folds,
                1,
                start,
                &mut info,
                &getter,
                end,
                FoldState::ByLevel,
            );
            let Some(done) = done else {
                retired::clear_prev_level();
                retired::clear_invalid_range();
                return;
            };
            end = done;
            start = info.line;
        } else {
            if info.line == buf_lines(w) {
                break;
            }
            info.line += 1;
            info.level = info.next_level;
            folds.compute(&getter, &mut info);
        }
    }
    let insert_mode = super::host::in_insert_mode();
    if folds.with(|folds| remove_safe(folds, start, end, insert_mode)) == Some(true) {
        retired::set_fold_changed(true);
    }
    drop(folds);
    let changed_setting =
        retired::fold_changed() && w.read(reovim_state::typed_refs::win::FOLDENABLE) != 0;
    if changed_setting || end != bottom {
        if changed_setting {
            super::retired::changed_window_setting(w);
        }
        if end != bottom {
            retired::redraw_win_range_later(w, top, end);
        }
    }
    retired::clear_invalid_range();
}

#[cfg(test)]
mod fold_engine_tests {
    use super::*;

    fn mk_fold(top: i32, len: i32) -> Fold {
        Fold {
            top,
            len,
            state: FoldState::ByLevel,
            ..Fold::default()
        }
    }

    #[test]
    fn find_reusable_fold_matches_empty_exact_concatenate_and_insert_slots() {
        assert_eq!(
            find_reusable_fold(&FoldList::new(), 1, 1, 0, 1, 1, 2, 2),
            Err(0)
        );

        let folds: FoldList = [mk_fold(2, 4), mk_fold(10, 3)].into_iter().collect();
        // Exact hit at start_line=3 inside [2..6)
        assert_eq!(find_reusable_fold(&folds, 3, 3, 0, 1, 1, 4, 4), Ok(0));
        // Miss at start_line=1, next fold top=2 <= first_line=2 -> reuse slot 0
        assert_eq!(find_reusable_fold(&folds, 1, 2, 0, 1, 1, 3, 3), Ok(0));
        // Concatenate hits adjacent fold ending at 6 (first_line=6, concat=1 -> 5 in [2..6))
        assert_eq!(find_reusable_fold(&folds, 6, 6, 1, 1, 1, 7, 7), Ok(0));
        // Disjoint fold between existing folds -> insert at index 1
        assert_eq!(find_reusable_fold(&folds, 7, 7, 0, 1, 1, 8, 8), Err(1));
        // After all folds -> insert at index 2
        assert_eq!(find_reusable_fold(&folds, 20, 20, 0, 1, 1, 21, 21), Err(2));
    }
}

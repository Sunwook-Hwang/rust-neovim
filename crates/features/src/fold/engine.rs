//! IEMS preserves existing fold flags while rebuilding changed nested ranges.
use super::*;
#[derive(Clone, Copy)]
enum Getter {
    Indent,
    Expr,
    Marker,
    Syntax,
    Diff,
}
impl Getter {
    fn extends(self) -> bool {
        matches!(self, Self::Expr | Self::Marker | Self::Syntax)
    }
}
unsafe fn indent_level(info: *mut FoldLine) {
    unsafe {
        let line = (*info).line + (*info).offset;
        let window = (*info).window;
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::BUFFER);
        let mut text = retired::ml_get_buf(buffer, line);
        while *text == b' ' || *text == b'\t' {
            text = text.add(1);
        }
        if *text == 0
            || !retired::vim_strchr(*field(window, retired::W_P_FDI), i32::from(*text)).is_null()
        {
            (*info).level = if line == 1
                || line
                    == *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                        .field(reovim_state::typed_refs::buf::LINES)
            {
                0
            } else {
                -1
            };
        } else {
            (*info).level = retired::get_indent_buf(buffer, line) / retired::get_sw_value(buffer);
        }
        (*info).level = (*info).level.min(
            (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDNESTMAX))
            .max(0) as i32,
        );
    }
}
unsafe fn expr_level(info: *mut FoldLine) {
    unsafe {
        let line = (*info).line + (*info).offset;
        let previous = *super::host::current();
        let current = super::host::current().cast_mut();
        *current = (*info).window;
        *crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut c_void>() =
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked((*info).window)
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast();
        retired::reovim_fold_native_set_number(retired::VV_LNUM, i64::from(line));
        (*info).start = 0;
        (*info).previous_end = (*info).end;
        (*info).end = 21;
        if line <= 1 {
            (*info).level = 0;
        }
        let key = *crate::startup::globals_retired::KeyTyped
            .get()
            .cast_const()
            .cast::<bool>();
        let mut character = 0;
        let number = retired::eval_foldexpr((*info).window, (&raw mut character).cast());
        *crate::startup::globals_retired::KeyTyped
            .get()
            .cast::<bool>() = key;
        match character as u8 {
            b'a' => {
                if (*info).level >= 0 {
                    (*info).level += number;
                    (*info).next_level = (*info).level;
                }
                (*info).start = number;
            }
            b's' => {
                if (*info).level >= 0 {
                    (*info).next_level = if number > (*info).level {
                        0
                    } else {
                        (*info).level - number
                    };
                    (*info).end = (*info).next_level + 1;
                }
            }
            b'>' => {
                (*info).level = number;
                (*info).next_level = number;
                (*info).start = 1;
            }
            b'<' => {
                (*info).next_level = (*info).level.min(number - 1);
                (*info).end = number;
            }
            b'=' => {
                (*info).next_level = (*info).level;
            }
            _ => {
                (*info).next_level = if number < 0 { (*info).level } else { number };
                (*info).level = number;
            }
        }
        if (*info).level < 0 {
            if line <= 1 {
                (*info).level = 0;
                (*info).next_level = 0;
            }
            if line
                == *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::buf::LINES)
            {
                (*info).next_level = 0;
            }
        }
        *current = previous;
        *crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut c_void>() =
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*current)
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast();
    }
}
unsafe fn syntax_level(info: *mut FoldLine) {
    unsafe {
        let line = (*info).line + (*info).offset;
        (*info).level = retired::syn_get_foldlevel((*info).window, line);
        (*info).start = 0;
        if line
            < *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
                (*info).window,
                W_BUFFER,
            ))
            .field(reovim_state::typed_refs::buf::LINES)
        {
            let next = retired::syn_get_foldlevel((*info).window, line + 1);
            if next > (*info).level {
                (*info).start = next - (*info).level;
                (*info).level = next;
            }
        }
    }
}
unsafe fn get_level(getter: Getter, info: *mut FoldLine) {
    unsafe {
        match getter {
            Getter::Indent => indent_level(info),
            Getter::Expr => expr_level(info),
            Getter::Marker => marker_level(info),
            Getter::Syntax => syntax_level(info),
            Getter::Diff => {
                (*info).level = i32::from(retired::diff_infold(
                    (*info).window,
                    (*info).line + (*info).offset,
                ));
            }
        }
    }
}
/// Pure Safe Rust lookup for an existing fold slot reusable at `start_line`/`first_line`.
/// Preserves the exact C short-circuit order: returns `Ok(idx)` when an existing fold slot
/// can be reused, or `Err(insert_idx)` for where a new fold should be inserted.
#[allow(clippy::too_many_arguments)]
fn find_reusable_fold(
    slice: &[Fold],
    start_line: i32,
    first_line: i32,
    concatenate: i32,
    level: i32,
    depth: i32,
    line: i32,
    saved_line: i32,
) -> Result<usize, usize> {
    if slice.is_empty() {
        return Err(0);
    }
    match find_fold_index(slice, start_line) {
        Ok(idx) => return Ok(idx),
        Err(idx) if idx < slice.len() && slice[idx].top <= first_line => return Ok(idx),
        Err(_) => {}
    }
    match find_fold_index(slice, first_line - concatenate) {
        Ok(idx) => Ok(idx),
        Err(idx)
            if idx < slice.len()
                && ((level < depth && slice[idx].top < line)
                    || (level >= depth && slice[idx].top <= saved_line)) =>
        {
            Ok(idx)
        }
        Err(idx) => Err(idx),
    }
}

// Native ABI has seven inputs plus its service host; callbacks mutate the interrupt flag.
#[allow(clippy::too_many_arguments, clippy::while_immutable_condition)]
unsafe fn recurse(
    array: *mut GArray,
    depth: i32,
    start_line: i32,
    info: *mut FoldLine,
    getter: Getter,
    mut bottom: i32,
    outer_flags: i8,
) -> i32 {
    // SAFETY: `array` and `info` are valid main-thread fold pointers; all slot accesses are bounds-checked via `FoldList`/`FoldListMut`.
    unsafe {
        let interrupted = super::host::interrupted();
        let window = (*info).window;
        let mut fold_idx: Option<usize> = None;
        if matches!(getter, Getter::Marker)
            && (*info).start <= (*info).level - depth
            && (*info).level > 0
        {
            let slice = FoldList::from_ref(&*array).as_slice();
            let candidate = match find_fold_index(slice, start_line - 1) {
                Ok(i) | Err(i) => i,
            };
            if candidate < slice.len() && slice[candidate].top < start_line {
                fold_idx = Some(candidate);
            }
        }
        let mut level = depth;
        let mut nested_start = start_line;
        let first_line = (*info).line;
        let mut finish = false;
        let line_count =
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
                window, W_BUFFER,
            ))
            .field(reovim_state::typed_refs::buf::LINES)
                - (*info).offset;
        (*info).saved_line = (*info).line;
        while !*interrupted {
            retired::line_breakcheck();
            level = (*info).level.min(20);
            if (*info).line > first_line
                && (depth > level - (*info).start || depth >= (*info).previous_end)
            {
                level = 0;
            }
            if (*info).line > bottom
                && !finish
                && let Some(idx) = fold_idx
            {
                if !getter.extends() {
                    break;
                }
                let fold_ref = &FoldList::from_ref(&*array).as_slice()[idx];
                let mut count = 0;
                if level >= depth {
                    let mut relative = (*info).line - fold_ref.top;
                    let mut cur = fold_ref;
                    while let Ok(child_idx) = FoldList::from_ref(&cur.nested).find(relative) {
                        count += 1;
                        cur = &FoldList::from_ref(&cur.nested).as_slice()[child_idx];
                        relative -= cur.top;
                    }
                }
                if level < depth + count {
                    let nested_slice = FoldList::from_ref(&fold_ref.nested).as_slice();
                    let found_idx = match find_fold_index(nested_slice, (*info).line - fold_ref.top)
                    {
                        Ok(i) | Err(i) => i,
                    };
                    if let Some(next) = nested_slice.get(found_idx) {
                        bottom = next.top + next.len - 1 + fold_ref.top;
                    }
                } else if fold_ref.top + fold_ref.len <= (*info).line && level >= depth {
                    finish = true;
                } else {
                    break;
                }
            }
            if fold_idx.is_none()
                && (level != depth
                    || (*info).saved_line >= bottom
                    || (*info).start != 0
                    || (*info).previous_end <= 20
                    || (*info).line == line_count)
            {
                while !*interrupted {
                    let concatenate = i32::from((*info).start == 0 && (*info).previous_end > 20);
                    let lookup = find_reusable_fold(
                        FoldList::from_ref(&*array).as_slice(),
                        start_line,
                        first_line,
                        concatenate,
                        level,
                        depth,
                        (*info).line,
                        (*info).saved_line,
                    );
                    match lookup {
                        Ok(mut idx) => {
                            let insert_mode = *super::host::state() & MODE_INSERT != 0;
                            let (fold_top, fold_len) = {
                                let f = &FoldList::from_ref(&*array).as_slice()[idx];
                                (f.top, f.len)
                            };
                            if fold_top + fold_len + concatenate > first_line {
                                if fold_top == first_line {
                                } else if fold_top >= start_line {
                                    let f = &mut FoldListMut::from_mut(&mut *array)
                                        .into_mut_slice()[idx];
                                    if fold_top > first_line {
                                        adjust_safe(
                                            &mut FoldListMut::from_mut(&mut f.nested),
                                            0,
                                            i32::MAX,
                                            fold_top - first_line,
                                            0,
                                            insert_mode,
                                        );
                                    } else {
                                        adjust_safe(
                                            &mut FoldListMut::from_mut(&mut f.nested),
                                            0,
                                            first_line - fold_top - 1,
                                            i32::MAX,
                                            fold_top - first_line,
                                            insert_mode,
                                        );
                                    }
                                    f.len += fold_top - first_line;
                                    f.top = first_line;
                                    f.small = NONE;
                                    *super::host::changed() = true;
                                } else if ((*info).start != 0 && level == depth)
                                    || first_line != start_line
                                {
                                    let (first, last) = if first_line != start_line {
                                        (start_line, first_line)
                                    } else {
                                        ((*info).line, (*info).line)
                                    };
                                    let removed = {
                                        let f = &mut FoldListMut::from_mut(&mut *array)
                                            .into_mut_slice()[idx];
                                        remove_safe(
                                            &mut FoldListMut::from_mut(&mut f.nested),
                                            first - f.top,
                                            last - f.top,
                                            insert_mode,
                                        )
                                    };
                                    if removed {
                                        *super::host::changed() = true;
                                    }
                                    split_safe(
                                        &mut FoldListMut::from_mut(&mut *array),
                                        idx,
                                        first,
                                        last - 1,
                                    );
                                    *super::host::changed() = true;
                                    idx += 1;
                                    if getter.extends() {
                                        finish = true;
                                    }
                                }
                                if concatenate != 0 && idx > 0 {
                                    let should_merge = {
                                        let slice = FoldList::from_ref(&*array).as_slice();
                                        slice[idx].top == start_line
                                            && slice[idx - 1].top + slice[idx - 1].len
                                                == slice[idx].top
                                    };
                                    if should_merge {
                                        merge_siblings_safe(
                                            &mut FoldListMut::from_mut(&mut *array),
                                            idx - 1,
                                            idx,
                                        );
                                        *super::host::changed() = true;
                                        idx -= 1;
                                    }
                                }
                                fold_idx = Some(idx);
                                break;
                            }
                            if fold_top >= start_line {
                                delete_entry_safe(
                                    &mut FoldListMut::from_mut(&mut *array),
                                    idx,
                                    true,
                                );
                            } else {
                                let f =
                                    &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[idx];
                                f.len = start_line - f.top;
                                adjust_safe(
                                    &mut FoldListMut::from_mut(&mut f.nested),
                                    f.len,
                                    i32::MAX,
                                    i32::MAX,
                                    0,
                                    insert_mode,
                                );
                                *super::host::changed() = true;
                            }
                        }
                        Err(index) => {
                            FoldListMut::from_mut(&mut *array).insert_slot(index);
                            let prev_flags = if index > 0 {
                                FoldList::from_ref(&*array).as_slice()[index - 1].flags
                            } else {
                                outer_flags
                            };
                            let f = &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[index];
                            f.top = first_line;
                            f.len = bottom - first_line + 1;
                            if outer_flags == OPEN {
                                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                    .field(reovim_state::typed_refs::win::FOLD_MANUAL) = true;
                                f.flags = OPEN;
                            } else if index == 0 {
                                f.flags = outer_flags;
                                if outer_flags != LEVEL {
                                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                        window,
                                    )
                                    .field(reovim_state::typed_refs::win::FOLD_MANUAL) = true;
                                }
                            } else {
                                f.flags = prev_flags;
                            }
                            f.small = NONE;
                            if getter.extends() {
                                finish = true;
                            }
                            *super::host::changed() = true;
                            fold_idx = Some(index);
                            break;
                        }
                    }
                }
            }
            if level < depth || (*info).line > line_count {
                break;
            }
            if level > depth
                && let Some(idx) = fold_idx
            {
                bottom = bottom.max((*info).line);
                let (fold_top, fold_flags, nested_ptr) = {
                    let f = &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[idx];
                    (f.top, f.flags, &raw mut f.nested)
                };
                (*info).line = (*info).saved_line - fold_top;
                (*info).offset += fold_top;
                bottom = recurse(
                    nested_ptr,
                    depth + 1,
                    nested_start - fold_top,
                    info,
                    getter,
                    bottom - fold_top,
                    fold_flags,
                );
                let fold_top = FoldList::from_ref(&*array).as_slice()[idx].top;
                (*info).line += fold_top;
                (*info).saved_line += fold_top;
                (*info).offset -= fold_top;
                bottom += fold_top;
                nested_start = (*info).line;
            } else {
                (*info).line = (*info).saved_line;
                let next_line = (*info).line + 1;
                while !*interrupted {
                    *retired::prev_lnum.get() = (*info).line;
                    *retired::prev_lnum_lvl.get() = (*info).level;
                    (*info).line += 1;
                    if (*info).line > line_count {
                        break;
                    }
                    (*info).level = (*info).next_level;
                    get_level(getter, info);
                    if (*info).level >= 0 || (*info).previous_end <= 20 {
                        break;
                    }
                }
                *retired::prev_lnum.get() = 0;
                if (*info).line > line_count {
                    break;
                }
                (*info).saved_line = (*info).line;
                (*info).line = next_line;
            }
        }
        let Some(idx) = fold_idx else {
            return bottom;
        };
        let insert_mode = *super::host::state() & MODE_INSERT != 0;
        {
            let f = &mut FoldListMut::from_mut(&mut *array).into_mut_slice()[idx];
            if f.len < (*info).line - f.top {
                f.len = (*info).line - f.top;
                f.small = NONE;
                *super::host::changed() = true;
            } else if f.top + f.len > line_count {
                f.len = line_count - f.top + 1;
            }
            if remove_safe(
                &mut FoldListMut::from_mut(&mut f.nested),
                nested_start - f.top,
                (*info).line - 1 - f.top,
                insert_mode,
            ) {
                *super::host::changed() = true;
            }
            if level < depth && f.len != (*info).line - f.top {
                if f.top + f.len - 1 > bottom {
                    if getter.extends() {
                        bottom = f.top + f.len - 1;
                        f.len = (*info).line - f.top;
                    } else {
                        split_safe(
                            &mut FoldListMut::from_mut(&mut *array),
                            idx,
                            (*info).line,
                            bottom,
                        );
                    }
                } else {
                    f.len = (*info).line - f.top;
                }
                *super::host::changed() = true;
            }
        }
        loop {
            let next_idx = idx + 1;
            let slice = FoldListMut::from_mut(&mut *array).into_mut_slice();
            if next_idx >= slice.len() || slice[next_idx].top > (*info).line {
                break;
            }
            if slice[next_idx].top + slice[next_idx].len > (*info).line {
                if slice[next_idx].top < (*info).line {
                    let next_top = slice[next_idx].top;
                    adjust_safe(
                        &mut FoldListMut::from_mut(&mut slice[next_idx].nested),
                        0,
                        (*info).line - next_top - 1,
                        i32::MAX,
                        next_top - (*info).line,
                        insert_mode,
                    );
                    slice[next_idx].len -= (*info).line - next_top;
                    slice[next_idx].top = (*info).line;
                    *super::host::changed() = true;
                }
                if level >= depth {
                    merge_siblings_safe(&mut FoldListMut::from_mut(&mut *array), idx, next_idx);
                    *super::host::changed() = true;
                }
                break;
            }
            *super::host::changed() = true;
            delete_entry_safe(&mut FoldListMut::from_mut(&mut *array), next_idx, true);
        }
        bottom.max((*info).line - 1)
    }
}
// Breakcheck/evaluation callbacks can change the shared Native interrupt flag.
#[allow(clippy::while_immutable_condition)]
unsafe fn update(window: *mut c_void, mut top: i32, mut bottom: i32) {
    unsafe {
        if *retired::invalid_top.get() != 0 {
            return;
        }
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::BUFFER);
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::FOLDINVALID)
        {
            top = 1;
            bottom = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::LINES);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDINVALID) = false;
            reovim_fold_small_maybe(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::FOLDS)
                    .cast(),
            );
        }
        if method(window, 0, b'd') {
            let diff_context = reovim_base::editor_globals::diff_context();
            top = if top > diff_context {
                top - diff_context
            } else {
                1
            };
            bottom += diff_context;
        }
        top = top.min(
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
                window, W_BUFFER,
            ))
            .field(reovim_state::typed_refs::buf::LINES),
        );
        *super::host::changed() = false;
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
        *retired::invalid_top.get() = top;
        *retired::invalid_bot.get() = bottom;
        let getter;
        if method(window, 2, b'r') {
            getter = Getter::Marker;
            parse_markers(window);
            if top > 1 {
                let previous = reovim_fold_level_window(window, top - 1);
                info.line = top - 1;
                info.level = previous;
                get_level(getter, &mut info);
                info.level = if info.level > previous {
                    previous - (info.level - info.next_level)
                } else {
                    info.next_level
                };
            }
            info.line = top;
            get_level(getter, &mut info);
        } else {
            info.line = top;
            if method(window, 1, b'x') {
                getter = Getter::Expr;
                if top > 1 {
                    info.line -= 1;
                }
            } else if method(window, 0, b's') {
                getter = Getter::Syntax;
            } else if method(window, 0, b'd') {
                getter = Getter::Diff;
            } else {
                getter = Getter::Indent;
                if top > 1 {
                    info.line -= 1;
                }
            }
            info.level = -1;
            while !*super::host::interrupted() {
                info.next_level = -1;
                get_level(getter, &mut info);
                if info.level >= 0 {
                    break;
                }
                info.line -= 1;
            }
        }
        if matches!(getter, Getter::Syntax) {
            let mut array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDS)
                .cast::<GArray>();
            let mut fold = ptr::null_mut::<Fold>();
            let mut depth = 0;
            let mut start = 0;
            let mut relative = info.line;
            while depth < info.level {
                if !reovim_fold_find(array, relative, &mut fold) {
                    break;
                }
                depth += 1;
                start += (*fold).top;
                array = ptr::addr_of_mut!((*fold).nested);
                relative -= (*fold).top;
            }
            if !fold.is_null() && depth == info.level {
                bottom = bottom.max(start + (*fold).len);
            }
        }
        let mut start = info.line;
        let mut end = bottom;
        if start > end
            && end
                < *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
                    window, W_BUFFER,
                ))
                .field(reovim_state::typed_refs::buf::LINES)
        {
            end = start;
        }
        while !*super::host::interrupted() {
            if info.line
                > *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
                    window, W_BUFFER,
                ))
                .field(reovim_state::typed_refs::buf::LINES)
            {
                break;
            }
            if info.line > end {
                if !getter.extends() {
                    break;
                }
                let array = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::FOLDS)
                    .cast::<GArray>();
                let mut fold = ptr::null_mut();
                if (start <= end
                    && reovim_fold_find(array, end, &mut fold)
                    && (*fold).top + (*fold).len - 1 > end)
                    || (info.level == 0
                        && reovim_fold_find(array, info.line, &mut fold)
                        && (*fold).top < info.line)
                {
                    end = (*fold).top + (*fold).len - 1;
                } else if matches!(getter, Getter::Syntax)
                    && reovim_fold_level_window(window, info.line) != info.level
                {
                    end = info.line;
                } else {
                    break;
                }
            }
            if info.level > 0 {
                *retired::invalid_top.get() = info.line;
                *retired::invalid_bot.get() = end;
                end = recurse(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .field(reovim_state::typed_refs::win::FOLDS)
                        .cast(),
                    1,
                    start,
                    &mut info,
                    getter,
                    end,
                    LEVEL,
                );
                start = info.line;
            } else {
                if info.line
                    == *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *field::<*mut c_void>(window, W_BUFFER),
                    )
                    .field(reovim_state::typed_refs::buf::LINES)
                {
                    break;
                }
                info.line += 1;
                info.level = info.next_level;
                get_level(getter, &mut info);
            }
        }
        reovim_fold_remove(
            window,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDS)
                .cast(),
            start,
            end,
        );
        if *super::host::changed()
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::FOLDENABLE)
                != 0
        {
            super::retired::changed_window_setting(window);
        }
        if end != bottom {
            retired::redraw_win_range_later(window, top, end);
        }
        *retired::invalid_top.get() = 0;
    }
}
macro_rules! engine_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
 pub(super) unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
engine_export!(reovim_fold_engine_update,(window:*mut c_void,top:i32,bottom:i32)->(),h,{update(window,top,bottom)});
engine_export!(reovim_fold_indent_level,(info:*mut FoldLine)->(),h,{indent_level(info)});
engine_export!(reovim_fold_expr_level,(info:*mut FoldLine)->(),h,{expr_level(info)});
engine_export!(reovim_fold_syntax_level,(info:*mut FoldLine)->(),h,{syntax_level(info)});
engine_export!(reovim_fold_diff_level,(info:*mut FoldLine)->(),h,{get_level(Getter::Diff,info)});

#[cfg(test)]
mod fold_engine_tests {
    use super::*;

    fn mk_fold(top: i32, len: i32) -> Fold {
        Fold {
            top,
            len,
            nested: GArray {
                len: 0,
                maxlen: 0,
                itemsize: core::mem::size_of::<Fold>() as i32,
                growsize: 10,
                data: ptr::null_mut(),
            },
            flags: LEVEL,
            small: NONE,
        }
    }

    #[test]
    fn find_reusable_fold_matches_empty_exact_concatenate_and_insert_slots() {
        assert_eq!(find_reusable_fold(&[], 1, 1, 0, 1, 1, 2, 2), Err(0));

        let folds = [mk_fold(2, 4), mk_fold(10, 3)];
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

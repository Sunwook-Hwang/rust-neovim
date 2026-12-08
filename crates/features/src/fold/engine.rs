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
    unsafe {
        let interrupted = super::host::interrupted();
        let window = (*info).window;
        let mut fold = ptr::null_mut::<Fold>();
        if matches!(getter, Getter::Marker)
            && (*info).start <= (*info).level - depth
            && (*info).level > 0
        {
            reovim_fold_find(array, start_line - 1, &mut fold);
            if !fold.is_null()
                && (fold >= (*array).data.cast::<Fold>().add((*array).len as usize)
                    || (*fold).top >= start_line)
            {
                fold = ptr::null_mut();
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
            if (*info).line > bottom && !finish && !fold.is_null() {
                if !getter.extends() {
                    break;
                }
                let mut count = 0;
                let mut next = fold;
                if level >= depth {
                    let mut relative = (*info).line - (*fold).top;
                    while reovim_fold_find(ptr::addr_of!((*next).nested), relative, &mut next) {
                        count += 1;
                        relative -= (*next).top;
                    }
                }
                if level < depth + count {
                    reovim_fold_find(
                        ptr::addr_of!((*fold).nested),
                        (*info).line - (*fold).top,
                        &mut next,
                    );
                    if !next.is_null() {
                        bottom = (*next).top + (*next).len - 1 + (*fold).top;
                    }
                } else if (*fold).top + (*fold).len <= (*info).line && level >= depth {
                    finish = true;
                } else {
                    break;
                }
            }
            if fold.is_null()
                && (level != depth
                    || (*info).saved_line >= bottom
                    || (*info).start != 0
                    || (*info).previous_end <= 20
                    || (*info).line == line_count)
            {
                while !*interrupted {
                    let concatenate = i32::from((*info).start == 0 && (*info).previous_end > 20);
                    // Keep the C short-circuit search order: each failed find updates fold.
                    let reusable = (*array).len > 0
                        && (reovim_fold_find(array, start_line, &mut fold)
                            || (fold < (*array).data.cast::<Fold>().add((*array).len as usize)
                                && (*fold).top <= first_line)
                            || reovim_fold_find(array, first_line - concatenate, &mut fold)
                            || (fold < (*array).data.cast::<Fold>().add((*array).len as usize)
                                && ((level < depth && (*fold).top < (*info).line)
                                    || (level >= depth && (*fold).top <= (*info).saved_line))));
                    if reusable {
                        if (*fold).top + (*fold).len + concatenate > first_line {
                            if (*fold).top == first_line {
                            } else if (*fold).top >= start_line {
                                if (*fold).top > first_line {
                                    reovim_fold_adjust_tree(
                                        window,
                                        ptr::addr_of_mut!((*fold).nested),
                                        0,
                                        i32::MAX,
                                        (*fold).top - first_line,
                                        0,
                                    );
                                } else {
                                    reovim_fold_adjust_tree(
                                        window,
                                        ptr::addr_of_mut!((*fold).nested),
                                        0,
                                        first_line - (*fold).top - 1,
                                        i32::MAX,
                                        (*fold).top - first_line,
                                    );
                                }
                                (*fold).len += (*fold).top - first_line;
                                (*fold).top = first_line;
                                (*fold).small = NONE;
                                *super::host::changed() = true;
                            } else if ((*info).start != 0 && level == depth)
                                || first_line != start_line
                            {
                                let (first, last) = if first_line != start_line {
                                    (start_line, first_line)
                                } else {
                                    ((*info).line, (*info).line)
                                };
                                reovim_fold_remove(
                                    window,
                                    ptr::addr_of_mut!((*fold).nested),
                                    first - (*fold).top,
                                    last - (*fold).top,
                                );
                                let index = fold.offset_from((*array).data.cast()) as i32;
                                reovim_fold_split(ptr::null_mut(), array, index, first, last - 1);
                                fold = (*array).data.cast::<Fold>().add((index + 1) as usize);
                                if getter.extends() {
                                    finish = true;
                                }
                            }
                            if (*fold).top == start_line && concatenate != 0 {
                                let index = fold.offset_from((*array).data.cast());
                                if index != 0 {
                                    let previous = fold.sub(1);
                                    if (*previous).top + (*previous).len == (*fold).top {
                                        reovim_fold_merge(window, previous, array, fold);
                                        fold = previous;
                                    }
                                }
                            }
                            break;
                        }
                        if (*fold).top >= start_line {
                            reovim_fold_delete_entry(
                                window,
                                array,
                                fold.offset_from((*array).data.cast()) as i32,
                                true,
                            );
                        } else {
                            (*fold).len = start_line - (*fold).top;
                            reovim_fold_adjust_tree(
                                window,
                                ptr::addr_of_mut!((*fold).nested),
                                (*fold).len,
                                i32::MAX,
                                i32::MAX,
                                0,
                            );
                            *super::host::changed() = true;
                        }
                    } else {
                        let index = if (*array).len == 0 {
                            0
                        } else {
                            fold.offset_from((*array).data.cast()) as i32
                        };
                        reovim_fold_insert(array, index);
                        fold = (*array).data.cast::<Fold>().add(index as usize);
                        (*fold).top = first_line;
                        (*fold).len = bottom - first_line + 1;
                        if outer_flags == OPEN {
                            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .field(reovim_state::typed_refs::win::FOLD_MANUAL) = true;
                            (*fold).flags = OPEN;
                        } else if index <= 0 {
                            (*fold).flags = outer_flags;
                            if outer_flags != LEVEL {
                                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                    .field(reovim_state::typed_refs::win::FOLD_MANUAL) = true;
                            }
                        } else {
                            (*fold).flags = (*fold.sub(1)).flags;
                        }
                        (*fold).small = NONE;
                        if getter.extends() {
                            finish = true;
                        }
                        *super::host::changed() = true;
                        break;
                    }
                }
            }
            if level < depth || (*info).line > line_count {
                break;
            }
            if level > depth && !fold.is_null() {
                bottom = bottom.max((*info).line);
                (*info).line = (*info).saved_line - (*fold).top;
                (*info).offset += (*fold).top;
                let index = fold.offset_from((*array).data.cast());
                bottom = recurse(
                    ptr::addr_of_mut!((*fold).nested),
                    depth + 1,
                    nested_start - (*fold).top,
                    info,
                    getter,
                    bottom - (*fold).top,
                    (*fold).flags,
                );
                fold = (*array).data.cast::<Fold>().add(index as usize);
                (*info).line += (*fold).top;
                (*info).saved_line += (*fold).top;
                (*info).offset -= (*fold).top;
                bottom += (*fold).top;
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
        if fold.is_null() {
            return bottom;
        }
        if (*fold).len < (*info).line - (*fold).top {
            (*fold).len = (*info).line - (*fold).top;
            (*fold).small = NONE;
            *super::host::changed() = true;
        } else if (*fold).top + (*fold).len > line_count {
            (*fold).len = line_count - (*fold).top + 1;
        }
        reovim_fold_remove(
            window,
            ptr::addr_of_mut!((*fold).nested),
            nested_start - (*fold).top,
            (*info).line - 1 - (*fold).top,
        );
        if level < depth && (*fold).len != (*info).line - (*fold).top {
            if (*fold).top + (*fold).len - 1 > bottom {
                if getter.extends() {
                    bottom = (*fold).top + (*fold).len - 1;
                    (*fold).len = (*info).line - (*fold).top;
                } else {
                    let index = fold.offset_from((*array).data.cast()) as i32;
                    reovim_fold_split(ptr::null_mut(), array, index, (*info).line, bottom);
                    fold = (*array).data.cast::<Fold>().add(index as usize);
                }
            } else {
                (*fold).len = (*info).line - (*fold).top;
            }
            *super::host::changed() = true;
        }
        loop {
            let next = fold.add(1);
            if next >= (*array).data.cast::<Fold>().add((*array).len as usize)
                || (*next).top > (*info).line
            {
                break;
            }
            if (*next).top + (*next).len > (*info).line {
                if (*next).top < (*info).line {
                    reovim_fold_adjust_tree(
                        window,
                        ptr::addr_of_mut!((*next).nested),
                        0,
                        (*info).line - (*next).top - 1,
                        i32::MAX,
                        (*next).top - (*info).line,
                    );
                    (*next).len -= (*info).line - (*next).top;
                    (*next).top = (*info).line;
                    *super::host::changed() = true;
                }
                if level >= depth {
                    reovim_fold_merge(window, fold, array, next);
                }
                break;
            }
            *super::host::changed() = true;
            reovim_fold_delete_entry(
                window,
                array,
                next.offset_from((*array).data.cast()) as i32,
                true,
            );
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

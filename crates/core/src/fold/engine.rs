//! IEMS preserves existing fold flags while rebuilding changed nested ranges.
use super::*;
type LevelGetter = unsafe extern "C-unwind" fn(*mut FoldLine);
#[repr(C)]
pub struct EngineHost {
    pub marker: *const MarkerHost,
    pub current_buffer: *mut *mut c_void,
    pub key_typed: *mut bool,
    pub context: *const i32,
    pub invalid_top: *mut i32,
    pub invalid_bottom: *mut i32,
    pub previous_line: *mut i32,
    pub previous_level: *mut i32,
    pub ignore: usize,
    pub nestmax: usize,
    pub indent: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    pub shiftwidth: unsafe extern "C-unwind" fn(*mut c_void) -> i32,
    pub find_character: unsafe extern "C-unwind" fn(*const u8, i32) -> *mut u8,
    pub in_diff: unsafe extern "C-unwind" fn(*mut c_void, i32) -> bool,
    pub syntax: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    pub evaluate: unsafe extern "C-unwind" fn(*mut c_void, *mut i32) -> i32,
    pub set_number: unsafe extern "C-unwind" fn(i32, i64),
    pub breakcheck: unsafe extern "C-unwind" fn(),
    pub redraw_range: unsafe extern "C-unwind" fn(*mut c_void, i32, i32),
    pub indent_getter: LevelGetter,
    pub expr_getter: LevelGetter,
    pub marker_getter: LevelGetter,
    pub syntax_getter: LevelGetter,
    pub diff_getter: LevelGetter,
    pub line_variable: i32,
}
#[derive(Clone, Copy)]
enum Getter {
    Indent,
    Expr,
    Marker,
    Syntax,
    Diff,
    Custom(LevelGetter),
}
impl Getter {
    fn extends(self) -> bool {
        matches!(self, Self::Expr | Self::Marker | Self::Syntax)
    }
}
unsafe fn indent_level(h: &EngineHost, info: *mut FoldLine) {
    unsafe {
        let marker = &*h.marker;
        let query = &*(*marker.mutation).query;
        let tree = &*(*query.control).tree;
        let line = (*info).line + (*info).offset;
        let window = (*info).window;
        let buffer = *field::<*mut c_void>(window, tree.buffer);
        let mut text = (marker.line)(buffer, line);
        while *text == b' ' || *text == b'\t' {
            text = text.add(1);
        }
        if *text == 0 || !(h.find_character)(*field(window, h.ignore), i32::from(*text)).is_null() {
            (*info).level = if line == 1 || line == *field::<i32>(buffer, query.line_count) {
                0
            } else {
                -1
            };
        } else {
            (*info).level = (h.indent)(buffer, line) / (h.shiftwidth)(buffer);
        }
        (*info).level = (*info)
            .level
            .min((*field::<i64>(window, h.nestmax)).max(0) as i32);
    }
}
unsafe fn expr_level(h: &EngineHost, info: *mut FoldLine) {
    unsafe {
        let query = &*(*(*h.marker).mutation).query;
        let control = &*query.control;
        let tree = &*control.tree;
        let line = (*info).line + (*info).offset;
        let previous = *control.current;
        let current = control.current.cast_mut();
        *current = (*info).window;
        *h.current_buffer = *field((*info).window, tree.buffer);
        (h.set_number)(h.line_variable, i64::from(line));
        (*info).start = 0;
        (*info).previous_end = (*info).end;
        (*info).end = 21;
        if line <= 1 {
            (*info).level = 0;
        }
        let key = *h.key_typed;
        let mut character = 0;
        let number = (h.evaluate)((*info).window, &mut character);
        *h.key_typed = key;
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
            if line == *field::<i32>(*h.current_buffer, query.line_count) {
                (*info).next_level = 0;
            }
        }
        *current = previous;
        *h.current_buffer = *field(*current, tree.buffer);
    }
}
unsafe fn syntax_level(h: &EngineHost, info: *mut FoldLine) {
    unsafe {
        let query = &*(*(*h.marker).mutation).query;
        let tree = &*(*query.control).tree;
        let line = (*info).line + (*info).offset;
        (*info).level = (h.syntax)((*info).window, line);
        (*info).start = 0;
        if line
            < *field::<i32>(
                *field::<*mut c_void>((*info).window, tree.buffer),
                query.line_count,
            )
        {
            let next = (h.syntax)((*info).window, line + 1);
            if next > (*info).level {
                (*info).start = next - (*info).level;
                (*info).level = next;
            }
        }
    }
}
unsafe fn get_level(h: &EngineHost, getter: Getter, info: *mut FoldLine) {
    unsafe {
        match getter {
            Getter::Indent => indent_level(h, info),
            Getter::Expr => expr_level(h, info),
            Getter::Marker => marker_level(&*h.marker, info),
            Getter::Syntax => syntax_level(h, info),
            Getter::Diff => {
                (*info).level =
                    i32::from((h.in_diff)((*info).window, (*info).line + (*info).offset));
            }
            Getter::Custom(callback) => callback(info),
        }
    }
}
// Native ABI has seven inputs plus its service host; callbacks mutate the interrupt flag.
#[allow(clippy::too_many_arguments, clippy::while_immutable_condition)]
unsafe fn recurse(
    h: &EngineHost,
    array: *mut GArray,
    depth: i32,
    start_line: i32,
    info: *mut FoldLine,
    getter: Getter,
    mut bottom: i32,
    outer_flags: i8,
) -> i32 {
    unsafe {
        let mutation = &*(*h.marker).mutation;
        let query = &*mutation.query;
        let control = &*query.control;
        let tree = &*control.tree;
        let interrupted = mutation.interrupted;
        let window = (*info).window;
        let mut fold = ptr::null_mut::<Fold>();
        if matches!(getter, Getter::Marker)
            && (*info).start <= (*info).level - depth
            && (*info).level > 0
        {
            find(array, start_line - 1, &mut fold);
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
            *field::<i32>(*field::<*mut c_void>(window, tree.buffer), query.line_count)
                - (*info).offset;
        (*info).saved_line = (*info).line;
        while !*interrupted {
            (h.breakcheck)();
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
                    while find(ptr::addr_of!((*next).nested), relative, &mut next) {
                        count += 1;
                        relative -= (*next).top;
                    }
                }
                if level < depth + count {
                    find(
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
                        && (find(array, start_line, &mut fold)
                            || (fold < (*array).data.cast::<Fold>().add((*array).len as usize)
                                && (*fold).top <= first_line)
                            || find(array, first_line - concatenate, &mut fold)
                            || (fold < (*array).data.cast::<Fold>().add((*array).len as usize)
                                && ((level < depth && (*fold).top < (*info).line)
                                    || (level >= depth && (*fold).top <= (*info).saved_line))));
                    if reusable {
                        if (*fold).top + (*fold).len + concatenate > first_line {
                            if (*fold).top == first_line {
                            } else if (*fold).top >= start_line {
                                if (*fold).top > first_line {
                                    adjust(
                                        tree,
                                        ptr::addr_of_mut!((*fold).nested),
                                        0,
                                        i32::MAX,
                                        (*fold).top - first_line,
                                        0,
                                    );
                                } else {
                                    adjust(
                                        tree,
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
                                *tree.changed = true;
                            } else if ((*info).start != 0 && level == depth)
                                || first_line != start_line
                            {
                                let (first, last) = if first_line != start_line {
                                    (start_line, first_line)
                                } else {
                                    ((*info).line, (*info).line)
                                };
                                remove(
                                    tree,
                                    ptr::addr_of_mut!((*fold).nested),
                                    first - (*fold).top,
                                    last - (*fold).top,
                                );
                                let index = fold.offset_from((*array).data.cast()) as i32;
                                split(tree, array, index, first, last - 1);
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
                                        merge(tree, previous, array, fold);
                                        fold = previous;
                                    }
                                }
                            }
                            break;
                        }
                        if (*fold).top >= start_line {
                            delete_entry(
                                tree,
                                array,
                                fold.offset_from((*array).data.cast()) as i32,
                                true,
                            );
                        } else {
                            (*fold).len = start_line - (*fold).top;
                            adjust(
                                tree,
                                ptr::addr_of_mut!((*fold).nested),
                                (*fold).len,
                                i32::MAX,
                                i32::MAX,
                                0,
                            );
                            *tree.changed = true;
                        }
                    } else {
                        let index = if (*array).len == 0 {
                            0
                        } else {
                            fold.offset_from((*array).data.cast()) as i32
                        };
                        insert(tree, array, index);
                        fold = (*array).data.cast::<Fold>().add(index as usize);
                        (*fold).top = first_line;
                        (*fold).len = bottom - first_line + 1;
                        if outer_flags == OPEN {
                            *field::<bool>(window, tree.manual) = true;
                            (*fold).flags = OPEN;
                        } else if index <= 0 {
                            (*fold).flags = outer_flags;
                            if outer_flags != LEVEL {
                                *field::<bool>(window, tree.manual) = true;
                            }
                        } else {
                            (*fold).flags = (*fold.sub(1)).flags;
                        }
                        (*fold).small = NONE;
                        if getter.extends() {
                            finish = true;
                        }
                        *tree.changed = true;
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
                    h,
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
                    *h.previous_line = (*info).line;
                    *h.previous_level = (*info).level;
                    (*info).line += 1;
                    if (*info).line > line_count {
                        break;
                    }
                    (*info).level = (*info).next_level;
                    get_level(h, getter, info);
                    if (*info).level >= 0 || (*info).previous_end <= 20 {
                        break;
                    }
                }
                *h.previous_line = 0;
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
            *tree.changed = true;
        } else if (*fold).top + (*fold).len > line_count {
            (*fold).len = line_count - (*fold).top + 1;
        }
        remove(
            tree,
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
                    split(tree, array, index, (*info).line, bottom);
                    fold = (*array).data.cast::<Fold>().add(index as usize);
                }
            } else {
                (*fold).len = (*info).line - (*fold).top;
            }
            *tree.changed = true;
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
                    adjust(
                        tree,
                        ptr::addr_of_mut!((*next).nested),
                        0,
                        (*info).line - (*next).top - 1,
                        i32::MAX,
                        (*next).top - (*info).line,
                    );
                    (*next).len -= (*info).line - (*next).top;
                    (*next).top = (*info).line;
                    *tree.changed = true;
                }
                if level >= depth {
                    merge(tree, fold, array, next);
                }
                break;
            }
            *tree.changed = true;
            delete_entry(
                tree,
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
unsafe fn update(h: &EngineHost, window: *mut c_void, mut top: i32, mut bottom: i32) {
    unsafe {
        let mutation = &*(*h.marker).mutation;
        let query = &*mutation.query;
        let control = &*query.control;
        let tree = &*control.tree;
        if *h.invalid_top != 0 {
            return;
        }
        let buffer = *field::<*mut c_void>(window, tree.buffer);
        if *field::<bool>(window, tree.invalid) {
            top = 1;
            bottom = *field::<i32>(buffer, query.line_count);
            *field::<bool>(window, tree.invalid) = false;
            small_maybe(field(window, tree.folds));
        }
        if method(tree, window, 0, b'd') {
            top = if top > *h.context {
                top - *h.context
            } else {
                1
            };
            bottom += *h.context;
        }
        top = top.min(*field::<i32>(
            *field::<*mut c_void>(window, tree.buffer),
            query.line_count,
        ));
        *tree.changed = false;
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
        *h.invalid_top = top;
        *h.invalid_bottom = bottom;
        let getter;
        if method(tree, window, 2, b'r') {
            getter = Getter::Marker;
            parse_markers(&*h.marker, window);
            if top > 1 {
                let previous = level(tree, window, top - 1);
                info.line = top - 1;
                info.level = previous;
                get_level(h, getter, &mut info);
                info.level = if info.level > previous {
                    previous - (info.level - info.next_level)
                } else {
                    info.next_level
                };
            }
            info.line = top;
            get_level(h, getter, &mut info);
        } else {
            info.line = top;
            if method(tree, window, 1, b'x') {
                getter = Getter::Expr;
                if top > 1 {
                    info.line -= 1;
                }
            } else if method(tree, window, 0, b's') {
                getter = Getter::Syntax;
            } else if method(tree, window, 0, b'd') {
                getter = Getter::Diff;
            } else {
                getter = Getter::Indent;
                if top > 1 {
                    info.line -= 1;
                }
            }
            info.level = -1;
            while !*mutation.interrupted {
                info.next_level = -1;
                get_level(h, getter, &mut info);
                if info.level >= 0 {
                    break;
                }
                info.line -= 1;
            }
        }
        if matches!(getter, Getter::Syntax) {
            let mut array = field::<GArray>(window, tree.folds);
            let mut fold = ptr::null_mut::<Fold>();
            let mut depth = 0;
            let mut start = 0;
            let mut relative = info.line;
            while depth < info.level {
                if !find(array, relative, &mut fold) {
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
            && end < *field::<i32>(*field::<*mut c_void>(window, tree.buffer), query.line_count)
        {
            end = start;
        }
        while !*mutation.interrupted {
            if info.line
                > *field::<i32>(*field::<*mut c_void>(window, tree.buffer), query.line_count)
            {
                break;
            }
            if info.line > end {
                if !getter.extends() {
                    break;
                }
                let array = field::<GArray>(window, tree.folds);
                let mut fold = ptr::null_mut();
                if (start <= end
                    && find(array, end, &mut fold)
                    && (*fold).top + (*fold).len - 1 > end)
                    || (info.level == 0
                        && find(array, info.line, &mut fold)
                        && (*fold).top < info.line)
                {
                    end = (*fold).top + (*fold).len - 1;
                } else if matches!(getter, Getter::Syntax)
                    && level(tree, window, info.line) != info.level
                {
                    end = info.line;
                } else {
                    break;
                }
            }
            if info.level > 0 {
                *h.invalid_top = info.line;
                *h.invalid_bottom = end;
                end = recurse(
                    h,
                    field(window, tree.folds),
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
                    == *field::<i32>(*field::<*mut c_void>(window, tree.buffer), query.line_count)
                {
                    break;
                }
                info.line += 1;
                info.level = info.next_level;
                get_level(h, getter, &mut info);
            }
        }
        remove(tree, field(window, tree.folds), start, end);
        if *tree.changed && *field::<i32>(window, tree.enabled) != 0 {
            (control.changed_window)(window);
        }
        if end != bottom {
            (h.redraw_range)(window, top, end);
        }
        *h.invalid_top = 0;
    }
}
unsafe fn classify(h: &EngineHost, getter: LevelGetter) -> Getter {
    if ptr::fn_addr_eq(getter, h.indent_getter) {
        Getter::Indent
    } else if ptr::fn_addr_eq(getter, h.expr_getter) {
        Getter::Expr
    } else if ptr::fn_addr_eq(getter, h.marker_getter) {
        Getter::Marker
    } else if ptr::fn_addr_eq(getter, h.syntax_getter) {
        Getter::Syntax
    } else if ptr::fn_addr_eq(getter, h.diff_getter) {
        Getter::Diff
    } else {
        Getter::Custom(getter)
    }
}
macro_rules! engine_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$host:ident,$body:block)=>{
 /// # Safety
 /// Native fold state, live windows and level services follow the original contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const EngineHost)->$ret{unsafe{let $host=&*host;$body}}
};}
engine_export!(reovim_fold_engine_update,(window:*mut c_void,top:i32,bottom:i32)->(),h,{update(h,window,top,bottom)});
engine_export!(reovim_fold_engine_recurse,(array:*mut GArray,depth:i32,start:i32,info:*mut FoldLine,getter:LevelGetter,bottom:i32,flags:i8)->i32,h,{recurse(h,array,depth,start,info,classify(h,getter),bottom,flags)});
engine_export!(reovim_fold_indent_level,(info:*mut FoldLine)->(),h,{indent_level(h,info)});
engine_export!(reovim_fold_expr_level,(info:*mut FoldLine)->(),h,{expr_level(h,info)});
engine_export!(reovim_fold_syntax_level,(info:*mut FoldLine)->(),h,{syntax_level(h,info)});
engine_export!(reovim_fold_diff_level,(info:*mut FoldLine)->(),h,{get_level(h,Getter::Diff,info)});
crate::foundations::layout!(
    reovim_fold_engine_layout,
    EngineHost {
        marker,
        current_buffer,
        key_typed,
        context,
        invalid_top,
        invalid_bottom,
        previous_line,
        previous_level,
        ignore,
        nestmax,
        indent,
        shiftwidth,
        find_character,
        in_diff,
        syntax,
        evaluate,
        set_number,
        breakcheck,
        redraw_range,
        indent_getter,
        expr_getter,
        marker_getter,
        syntax_getter,
        diff_getter,
        line_variable
    }
);

//! Visual endpoints, Vimscript fold numbers and session output use Rust tree owners.
use super::*;
use crate::upcalls_l4_eval::reovim_upcall_l4e_put_line as reovim_put_line;
use std::fmt::Write as _;
fn visual() {
    // SAFETY: Main-thread visual/window globals are initialized.
    unsafe {
        let w = *super::host::current();
        if !*crate::startup::globals_retired::VIsual_active
            .get()
            .cast_const()
            .cast::<bool>()
            || reovim_fold_any(w) == 0
        {
            return;
        }
        let cursor = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CURSOR);
        let visual = crate::startup::globals_retired::VIsual
            .get()
            .cast::<Position>();
        let a = *visual;
        let b = *cursor;
        let (start, end) = if (a.line, a.col, a.extra) <= (b.line, b.col, b.extra) {
            (visual, cursor)
        } else {
            (cursor, visual)
        };
        if has_fold(
            w,
            (*start).line,
            ptr::addr_of_mut!((*start).line),
            ptr::null_mut(),
            true,
            ptr::null_mut(),
        ) {
            (*start).col = 0;
        }
        if !has_fold(
            w,
            (*end).line,
            ptr::null_mut(),
            ptr::addr_of_mut!((*end).line),
            true,
            ptr::null_mut(),
        ) {
            return;
        }
        (*end).col = retired::ml_get_len((*end).line);
        if (*end).col > 0
            && **crate::startup::globals_retired::p_sel
                .get()
                .cast_const()
                .cast::<*const u8>()
                == b'o'
        {
            (*end).col -= 1;
        }
        retired::mb_adjust_cursor();
    }
}
unsafe fn closed(args: *mut c_void, result: *mut c_void, end: bool) {
    unsafe {
        let line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args.cast());
        let value = closed_fold(line).map_or(-1, |(first, last)| if end { last } else { first });
        field::<i64>(result, retired::TV_NUMBER).write(value.into());
    }
}
/// `foldclosed(line)` and `foldclosedend(line)` in the current window.
/// # Safety
/// The fold hosts and the current window are live (editor main thread).
pub fn closed_fold(line: i32) -> Option<(i32, i32)> {
    // SAFETY: Main-thread current window and fold tree are initialized.
    unsafe {
        let w = *super::host::current();
        if line < 1
            || line
                > *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
                    w, W_BUFFER,
                ))
                .field(reovim_state::typed_refs::buf::LINES)
        {
            return None;
        }
        let (mut first, mut last) = (0, 0);
        has_fold(w, line, &mut first, &mut last, false, ptr::null_mut()).then_some((first, last))
    }
}
unsafe fn script_level(args: *mut c_void, result: *mut c_void) {
    unsafe {
        let line = crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_get_lnum(args.cast());
        let w = *super::host::current();
        if line >= 1
            && line
                <= *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field::<*mut c_void>(
                    w, W_BUFFER,
                ))
                .field(reovim_state::typed_refs::buf::LINES)
        {
            field::<i64>(result, retired::TV_NUMBER).write(reovim_fold_level(line) as i64);
        }
    }
}
/// Pure Safe Rust session serializer for manual fold creation commands (`sil! <top>,<bot>fold`).
fn collect_fold_tree_lines(folds: FoldList<'_>, offset: i32, out: &mut Vec<String>) {
    for f in folds.as_slice() {
        collect_fold_tree_lines(FoldList::from_ref(&f.nested), offset + f.top, out);
        let top = i64::from(f.top) + i64::from(offset);
        let bottom = i64::from(f.top + offset + f.len - 1);
        let mut line = String::with_capacity(32);
        let _ = write!(line, "sil! {top},{bottom}fold\0");
        out.push(line);
    }
}

/// Pure Safe Rust helper appending `<line>` + `sil! normal! z{c|o}` session lines for one fold.
fn push_open_close_lines(top: i32, offset: i32, flags: i8, out: &mut Vec<String>) {
    let mut line_cmd = String::with_capacity(16);
    let _ = write!(line_cmd, "{}\0", top + offset);
    out.push(line_cmd);
    out.push(if flags == 1 {
        "sil! normal! zc\0".to_owned()
    } else {
        "sil! normal! zo\0".to_owned()
    });
}

/// Pure Safe Rust session serializer for fold open/close state commands.
fn collect_open_tree_lines(
    folds: FoldList<'_>,
    offset: i32,
    foldlevel_limit: i64,
    level_at: &mut impl FnMut(i32) -> i32,
    out: &mut Vec<String>,
) {
    for f in folds.as_slice() {
        if f.flags == LEVEL {
            continue;
        }
        if f.nested.len != 0 {
            let mut line_cmd = String::with_capacity(16);
            let _ = write!(line_cmd, "{}\0", i64::from(f.top) + i64::from(offset));
            out.push(line_cmd);
            out.push("sil! normal! zo\0".to_owned());
            collect_open_tree_lines(
                FoldList::from_ref(&f.nested),
                offset + f.top,
                foldlevel_limit,
                level_at,
                out,
            );
            if f.flags == 1 {
                push_open_close_lines(f.top, offset, f.flags, out);
            }
        } else {
            let depth = level_at(offset + f.top);
            if (f.flags == 1 && foldlevel_limit >= i64::from(depth))
                || (f.flags != 1 && foldlevel_limit < i64::from(depth))
            {
                push_open_close_lines(f.top, offset, f.flags, out);
            }
        }
    }
}

unsafe fn write_session_lines(file: *mut c_void, lines: &[String]) -> i32 {
    // SAFETY: Each `line` in `lines` is NUL-terminated and `file` is a valid session `FILE*`.
    unsafe {
        for line in lines {
            if reovim_put_line(file, line.as_ptr().cast_mut()) == 0 {
                return 0;
            }
        }
        1
    }
}

unsafe fn put(file: *mut c_void, w: *mut c_void) -> i32 {
    // SAFETY: `file` is a valid session `FILE*` and `w` is a live `win_T*` on the main thread.
    unsafe {
        let folds_ga = &*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::FOLDS)
            .cast::<GArray>();
        if method(w, 3, b'u') {
            if reovim_put_line(file, c"silent! normal! zE".as_ptr().cast()) == 0 {
                return 0;
            }
            let mut tree_lines = Vec::new();
            collect_fold_tree_lines(FoldList::from_ref(folds_ga), 0, &mut tree_lines);
            if write_session_lines(file, &tree_lines) == 0
                || reovim_put_line(file, c"let &fdl = &fdl".as_ptr().cast()) == 0
            {
                return 0;
            }
        }
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::FOLD_MANUAL)
        {
            let limit = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::FOLDLEVEL);
            let mut open_lines = Vec::new();
            let mut level_at = |lnum: i32| reovim_fold_level_window(w, lnum);
            collect_open_tree_lines(
                FoldList::from_ref(folds_ga),
                0,
                limit,
                &mut level_at,
                &mut open_lines,
            );
            write_session_lines(file, &open_lines)
        } else {
            1
        }
    }
}
macro_rules! finish_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
 pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
pub fn reovim_fold_visual() {
    visual();
}
finish_export!(reovim_fold_script_closed,(args:*mut c_void,result:*mut c_void,end:bool)->(),h,{closed(args,result,end)});
finish_export!(reovim_fold_script_level,(args:*mut c_void,result:*mut c_void)->(),h,{script_level(args,result)});
finish_export!(reovim_fold_put,(file:*mut c_void,window:*mut c_void)->i32,h,{put(file,window)});

#[cfg(test)]
mod fold_session_tests {
    use super::*;

    fn garray_from_folds(folds: &mut [Fold]) -> GArray {
        GArray {
            len: folds.len() as i32,
            maxlen: folds.len() as i32,
            itemsize: core::mem::size_of::<Fold>() as i32,
            growsize: 10,
            data: if folds.is_empty() {
                ptr::null_mut()
            } else {
                folds.as_mut_ptr().cast()
            },
        }
    }

    #[test]
    fn collect_fold_tree_and_open_tree_emit_expected_session_commands() {
        let mut inner = vec![Fold {
            top: 2,
            len: 3,
            nested: garray_from_folds(&mut []),
            flags: 1,
            small: 0,
        }];
        let mut outer = vec![Fold {
            top: 5,
            len: 10,
            nested: garray_from_folds(&mut inner),
            flags: 1,
            small: 0,
        }];
        let root = garray_from_folds(&mut outer);

        let mut tree_lines = Vec::new();
        collect_fold_tree_lines(FoldList::from_ref(&root), 0, &mut tree_lines);
        assert_eq!(tree_lines, vec!["sil! 7,9fold\0", "sil! 5,14fold\0"]);

        let mut open_lines = Vec::new();
        let mut level_at = |lnum: i32| if lnum >= 7 { 2 } else { 1 };
        collect_open_tree_lines(
            FoldList::from_ref(&root),
            0,
            2,
            &mut level_at,
            &mut open_lines,
        );
        assert_eq!(
            open_lines,
            vec![
                "5\0",
                "sil! normal! zo\0",
                "7\0",
                "sil! normal! zc\0",
                "5\0",
                "sil! normal! zc\0",
            ]
        );
    }
}

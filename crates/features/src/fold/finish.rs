//! Visual endpoints, Vimscript fold numbers and session output use Rust tree owners.
use super::*;
use crate::ffi::libc_ext::fprintf;
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_put_eol as reovim_put_eol, reovim_upcall_l4e_put_line as reovim_put_line,
};
unsafe fn visual() {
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
pub unsafe fn closed_fold(line: i32) -> Option<(i32, i32)> {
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
unsafe fn put_tree(file: *mut c_void, array: *mut GArray, offset: i32) -> i32 {
    unsafe {
        for i in 0..(*array).len as usize {
            let f = (*array).data.cast::<Fold>().add(i);
            if put_tree(file, ptr::addr_of_mut!((*f).nested), offset + (*f).top) == 0 {
                return 0;
            }
            if fprintf(
                file,
                c"sil! %lld,%lldfold".as_ptr().cast(),
                (*f).top as i64 + offset as i64,
                ((*f).top + offset + (*f).len - 1) as i64,
            ) < 0
                || reovim_put_eol(file) == 0
            {
                return 0;
            }
        }
        1
    }
}
unsafe fn put_open_close(file: *mut c_void, f: *mut Fold, offset: i32) -> i32 {
    unsafe {
        if fprintf(file, c"%d".as_ptr().cast(), (*f).top + offset) < 0
            || reovim_put_eol(file) == 0
            || fprintf(
                file,
                c"sil! normal! z%c".as_ptr().cast(),
                if (*f).flags == 1 { b'c' } else { b'o' } as i32,
            ) < 0
            || reovim_put_eol(file) == 0
        {
            0
        } else {
            1
        }
    }
}
unsafe fn put_open_tree(file: *mut c_void, w: *mut c_void, array: *mut GArray, offset: i32) -> i32 {
    unsafe {
        for i in 0..(*array).len as usize {
            let f = (*array).data.cast::<Fold>().add(i);
            if (*f).flags == LEVEL {
                continue;
            }
            if (*f).nested.len != 0 {
                if fprintf(
                    file,
                    c"%lld".as_ptr().cast(),
                    (*f).top as i64 + offset as i64,
                ) < 0
                    || reovim_put_eol(file) == 0
                    || reovim_put_line(file, c"sil! normal! zo".as_ptr().cast()) == 0
                    || put_open_tree(file, w, ptr::addr_of_mut!((*f).nested), offset + (*f).top)
                        == 0
                {
                    return 0;
                }
                if (*f).flags == 1 && put_open_close(file, f, offset) == 0 {
                    return 0;
                }
            } else {
                let depth = reovim_fold_level_window(w, offset + (*f).top);
                let limit = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::FOLDLEVEL);
                if (((*f).flags == 1 && limit >= depth as i64)
                    || ((*f).flags != 1 && limit < (depth as i64)))
                    && put_open_close(file, f, offset) == 0
                {
                    return 0;
                }
            }
        }
        1
    }
}
unsafe fn put(file: *mut c_void, w: *mut c_void) -> i32 {
    unsafe {
        if method(w, 3, b'u')
            && (reovim_put_line(file, c"silent! normal! zE".as_ptr().cast()) == 0
                || put_tree(
                    file,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::FOLDS)
                        .cast(),
                    0,
                ) == 0
                || reovim_put_line(file, c"let &fdl = &fdl".as_ptr().cast()) == 0)
        {
            return 0;
        }
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::FOLD_MANUAL)
        {
            put_open_tree(
                file,
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::FOLDS)
                    .cast(),
                0,
            )
        } else {
            1
        }
    }
}
macro_rules! finish_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
 pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
finish_export!(reovim_fold_visual,()->(),h,{visual()});
finish_export!(reovim_fold_script_closed,(args:*mut c_void,result:*mut c_void,end:bool)->(),h,{closed(args,result,end)});
finish_export!(reovim_fold_script_level,(args:*mut c_void,result:*mut c_void)->(),h,{script_level(args,result)});
finish_export!(reovim_fold_put,(file:*mut c_void,window:*mut c_void)->i32,h,{put(file,window)});

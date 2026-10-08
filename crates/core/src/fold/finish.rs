//! Visual endpoints, Vimscript fold numbers and session output use Rust tree owners.
use super::*;
use crate::ex_session::{reovim_put_eol, reovim_put_line};
use crate::value::expression::{ExpressionHost, reovim_tv_get_lnum};
#[repr(C)]
pub struct FinishHost {
    pub query: *const QueryHost,
    pub visual_active: *const bool,
    pub visual: *mut Position,
    pub selection: *const *const u8,
    pub cursor: usize,
    pub number: usize,
    pub line_length: unsafe extern "C-unwind" fn(i32) -> i32,
    pub adjust_cursor: unsafe extern "C-unwind" fn(),
    pub expression: *const ExpressionHost,
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
}
unsafe fn visual(h: &FinishHost) {
    unsafe {
        let q = &*h.query;
        let c = &*q.control;
        let w = *c.current;
        if !*h.visual_active || reovim_fold_any(w, c.tree) == 0 {
            return;
        }
        let cursor = field::<Position>(w, h.cursor);
        let a = *h.visual;
        let b = *cursor;
        let (start, end) = if (a.line, a.col, a.extra) <= (b.line, b.col, b.extra) {
            (h.visual, cursor)
        } else {
            (cursor, h.visual)
        };
        if has_fold(
            q,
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
            q,
            w,
            (*end).line,
            ptr::null_mut(),
            ptr::addr_of_mut!((*end).line),
            true,
            ptr::null_mut(),
        ) {
            return;
        }
        (*end).col = (h.line_length)((*end).line);
        if (*end).col > 0 && **h.selection == b'o' {
            (*end).col -= 1;
        }
        (h.adjust_cursor)();
    }
}
unsafe fn closed(h: &FinishHost, args: *mut c_void, result: *mut c_void, end: bool) {
    unsafe {
        let line = reovim_tv_get_lnum(h.expression, args.cast());
        let q = &*h.query;
        let c = &*q.control;
        let tree = &*c.tree;
        let w = *c.current;
        let mut value = -1i64;
        if line >= 1 && line <= *field::<i32>(*field::<*mut c_void>(w, tree.buffer), q.line_count) {
            let (mut first, mut last) = (0, 0);
            if has_fold(q, w, line, &mut first, &mut last, false, ptr::null_mut()) {
                value = if end { last } else { first } as i64;
            }
        }
        field::<i64>(result, h.number).write(value);
    }
}
unsafe fn script_level(h: &FinishHost, args: *mut c_void, result: *mut c_void) {
    unsafe {
        let line = reovim_tv_get_lnum(h.expression, args.cast());
        let q = &*h.query;
        let c = &*q.control;
        let tree = &*c.tree;
        let w = *c.current;
        if line >= 1 && line <= *field::<i32>(*field::<*mut c_void>(w, tree.buffer), q.line_count) {
            field::<i64>(result, h.number).write(reovim_fold_level(line, q.control) as i64);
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
unsafe fn put_open_tree(
    h: &FinishHost,
    file: *mut c_void,
    w: *mut c_void,
    array: *mut GArray,
    offset: i32,
) -> i32 {
    unsafe {
        let c = &*(*h.query).control;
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
                    || put_open_tree(
                        h,
                        file,
                        w,
                        ptr::addr_of_mut!((*f).nested),
                        offset + (*f).top,
                    ) == 0
                {
                    return 0;
                }
                if (*f).flags == 1 && put_open_close(file, f, offset) == 0 {
                    return 0;
                }
            } else {
                let depth = level(&*c.tree, w, offset + (*f).top);
                let limit = *field::<i64>(w, c.foldlevel);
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
unsafe fn put(h: &FinishHost, file: *mut c_void, w: *mut c_void) -> i32 {
    unsafe {
        let tree = &*(*(*h.query).control).tree;
        if method(tree, w, 3, b'u')
            && (reovim_put_line(file, c"silent! normal! zE".as_ptr().cast()) == 0
                || put_tree(file, field(w, tree.folds), 0) == 0
                || reovim_put_line(file, c"let &fdl = &fdl".as_ptr().cast()) == 0)
        {
            return 0;
        }
        if *field::<bool>(w, tree.manual) {
            put_open_tree(h, file, w, field(w, tree.folds), 0)
        } else {
            1
        }
    }
}
macro_rules! finish_export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
/// # Safety
/// Native host offsets, window/tree/value storage and FILE streams must be live.
#[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const FinishHost)->$ret {unsafe{let $h=&*host;$body}}
};}
finish_export!(reovim_fold_visual,()->(),h,{visual(h)});
finish_export!(reovim_fold_script_closed,(args:*mut c_void,result:*mut c_void,end:bool)->(),h,{closed(h,args,result,end)});
finish_export!(reovim_fold_script_level,(args:*mut c_void,result:*mut c_void)->(),h,{script_level(h,args,result)});
finish_export!(reovim_fold_put,(file:*mut c_void,window:*mut c_void)->i32,h,{put(h,file,window)});
finish_export!(reovim_fold_put_tree,(file:*mut c_void,array:*mut GArray,offset:i32)->i32,_h,{put_tree(file,array,offset)});
finish_export!(reovim_fold_put_open_tree,(file:*mut c_void,window:*mut c_void,array:*mut GArray,offset:i32)->i32,h,{put_open_tree(h,file,window,array,offset)});
finish_export!(reovim_fold_put_open_close,(file:*mut c_void,fold:*mut Fold,offset:i32)->i32,_h,{put_open_close(file,fold,offset)});
crate::foundations::layout!(
    reovim_fold_finish_layout,
    FinishHost {
        query,
        visual_active,
        visual,
        selection,
        cursor,
        number,
        line_length,
        adjust_cursor,
        expression
    }
);

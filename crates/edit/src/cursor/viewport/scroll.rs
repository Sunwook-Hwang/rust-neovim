//! Line/filler stepping and screen coordinates share viewport/text owners.
use super::*;
pub(crate) use crate::value::abi_types::W_BOTFILL;
#[inline]
fn side_scroll_ptr() -> *const i64 {
    crate::startup::globals_retired::p_ss
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn invalid_line_error_ptr() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_invalid_line_number_nr).cast()
}
#[inline]
fn mouse_dragging_ptr() -> *const i32 {
    crate::startup::globals_retired::mouse_dragging
        .get()
        .cast_const()
        .cast()
}
/// Safe Rust snapshot of the last `(window, position)` seen by `do_check_cursorbind`,
/// replacing `reovim_cursorbind_previous_window` and `reovim_cursorbind_previous_position`.
#[derive(Clone, Copy)]
struct CursorbindState {
    window: *mut c_void,
    position: Position,
}

impl CursorbindState {
    const fn empty() -> Self {
        Self {
            window: ptr::null_mut(),
            position: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
        }
    }

    fn update_if_changed(&mut self, window: *mut c_void, pos: Position) -> bool {
        if self.window == window
            && self.position.line == pos.line
            && self.position.col == pos.col
            && self.position.extra == pos.extra
        {
            return false;
        }
        self.window = window;
        self.position = pos;
        true
    }
}

std::thread_local! {
    static CURSORBIND_STATE: core::cell::RefCell<CursorbindState> =
        const { core::cell::RefCell::new(CursorbindState::empty()) };
}
#[inline]
fn visual_select_ptr() -> *mut bool {
    crate::startup::globals_retired::VIsual_select.get().cast()
}
#[repr(C)]
pub struct LineOffset {
    pub line: i32,
    pub filler: i32,
    pub height: i32,
}
macro_rules! scroll {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
 /// # Safety
 /// Borrowed editor state and callback reentry obey the corresponding Native contract.
 #[allow(unused_variables)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
 };
}
unsafe fn backwards(w: *mut c_void, lp: *mut LineOffset, limit: bool) {
    unsafe {
        if (*lp).filler < plines::reovim_win_get_fill(w, (*lp).line) {
            (*lp).filler += 1;
            (*lp).height = 1;
            return;
        }
        (*lp).line -= 1;
        (*lp).filler = 0;
        (*lp).height = if (*lp).line < 1 {
            i32::MAX
        } else if crate::value::window::eval_retired::reovim_window_folding(
            w,
            (*lp).line,
            ptr::addr_of_mut!((*lp).line),
            ptr::null_mut(),
        ) {
            i32::from(
                !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    (*lp).line - 1,
                    false,
                ),
            )
        } else {
            plines::reovim_plines_win_nofill(w, (*lp).line, limit)
        };
    }
}
unsafe fn forwards(w: *mut c_void, lp: *mut LineOffset) {
    unsafe {
        if (*lp).filler < plines::reovim_win_get_fill(w, (*lp).line + 1) {
            (*lp).filler += 1;
            (*lp).height = 1;
            return;
        }
        (*lp).line += 1;
        (*lp).filler = 0;
        (*lp).height = if (*lp).line
            > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                .read(reovim_state::typed_refs::buf::LINES)
        {
            i32::MAX
        } else if crate::value::window::eval_retired::reovim_window_folding(
            w,
            (*lp).line,
            ptr::null_mut(),
            ptr::addr_of_mut!((*lp).line),
        ) {
            i32::from(
                !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    (*lp).line - 1,
                    false,
                ),
            )
        } else {
            plines::reovim_plines_win_nofill(w, (*lp).line, true)
        };
    }
}
unsafe fn top_offset(w: *mut c_void) -> bool {
    unsafe {
        let so = crate::options::reovim_get_scrolloff_value(w);
        let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        if i64::from((*position(w)).line) < i64::from(top) + so
            || reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w)
        {
            let mut lo = LineOffset {
                line: (*position(w)).line,
                filler: 0,
                height: 0,
            };
            let mut n = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPFILL);
            while i64::from(n) < so {
                backwards(w, &mut lo, true);
                if lo.line
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                    || (lo.line
                        == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE)
                        && lo.filler > 0)
                {
                    break;
                }
                n += lo.height;
            }
            if i64::from(n) < so {
                return true;
            }
        }
        false
    }
}
unsafe fn correct_sms(w: *mut c_void) {
    unsafe {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
            == 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::WRAP)
                == 0
            || (*position(w)).line
                != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
        {
            return;
        }
        let so = crate::options::reovim_get_scrolloff_value(w);
        let width1 = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            - col_off(w);
        let width2 = width1 + col_off2(w);
        let mut so_cols = if so == 0 {
            0
        } else {
            i64::from(width1) + (so - 1) * i64::from(width2)
        };
        let space = (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            - 1)
            * width2;
        let size = if so == 0 {
            0
        } else {
            plines::reovim_linetabsize_eol(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE),
            )
        };
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
            == 1
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL)
                == 0
        {
            so_cols = 0;
        } else if so_cols > i64::from(space / 2) {
            so_cols = i64::from(space / 2);
        }
        while so_cols > i64::from(size)
            && so_cols - i64::from(width2) >= i64::from(width1)
            && width1 > 0
        {
            so_cols -= i64::from(width2);
        }
        if so_cols >= i64::from(width1) && so_cols > i64::from(size) {
            so_cols -= i64::from(width1);
        }
        let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SKIPCOL);
        let overlap = if skip == 0 {
            0
        } else {
            marker(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - width2,
            )
        };
        let top = i64::from(skip)
            + if so_cols != 0 {
                so_cols
            } else {
                i64::from(overlap)
            };
        let bot = i64::from(
            skip + width1
                + (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 1)
                    * width2,
        ) - so_cols;
        validate_vcol(w);
        let mut col = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
        if i64::from(col) < top {
            if col < width1 {
                col += width1;
            }
            while width2 > 0 && i64::from(col) < top {
                col += width2;
            }
        } else {
            while width2 > 0 && i64::from(col) >= bot {
                col -= width2;
            }
        }
        if col
            != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::CURSWANT) = col;
            let mut scratch =
                core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
            let rc = crate::cursor::reovim_coladvance(w, col, scratch.as_mut_ptr().cast());
            *flags(w) &= !(1 | 2 | 8 | 16 | 4);
            if rc == 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    > 0
                && (*position(w)).line
                    < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                        .read(reovim_state::typed_refs::buf::LINES)
            {
                validate_vcol(w);
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        + overlap
                {
                    (*position(w)).line += 1;
                    (*position(w)).col = 0;
                    (*position(w)).extra = 0;
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::CURSWANT) = 0;
                    *flags(w) &= !4;
                }
            }
        }
    }
}
// Mirrors the Native position plus four independent output pointers.
#[allow(clippy::too_many_arguments)]
unsafe fn screen_position(
    w: *mut c_void,
    pos: *mut Position,
    rowp: *mut i32,
    scolp: *mut i32,
    ccolp: *mut i32,
    ecolp: *mut i32,
    local: bool,
) {
    unsafe {
        let (mut scol, mut ccol, mut ecol, mut row, mut off) = (0, 0, 0, 0, 0);
        let mut visible = false;
        let mut folded = false;
        let mut n = (*pos).line;
        if n >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
            && n <= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BOTLINE)
        {
            folded = crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                &mut n,
                ptr::null_mut(),
            );
            row = plines::reovim_plines_m_win(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE),
                n - 1,
                i32::MAX,
            );
            row -= adjust_plines(w);
            row += if n
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
            {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPFILL)
            } else {
                plines::reovim_win_get_fill(w, n)
            };
            visible = true;
        } else if local
            && n >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
        {
            row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                - 1;
        }
        if (local || visible)
            && n > 0
            && n <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                .read(reovim_state::typed_refs::buf::LINES)
        {
            let coloff = col_off(w);
            let rowbase = if local {
                0
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::ROW)
                    + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::ROW_OFFSET)
            };
            let colbase = if local {
                0
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::COL)
                    + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::COL_OFFSET)
            };
            if folded {
                row += rowbase + 1;
                off = colbase + 1 + coloff;
            } else {
                plines::reovim_getvcol(w, pos, &mut scol, &mut ccol, &mut ecol);
                let mut col = scol + coloff;
                let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - coloff
                    + col_off2(w);
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::WRAP)
                    != 0
                    && col
                        >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    && width > 0
                {
                    let ro = if visible {
                        (col - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH))
                            / width
                            + 1
                    } else {
                        0
                    };
                    col -= ro * width;
                    row += ro;
                }
                col -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LEFTCOL);
                if col >= 0
                    && col
                        < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    && row >= 0
                    && row
                        < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                {
                    off = col - scol + colbase + 1;
                    row += rowbase + 1;
                } else {
                    scol = 0;
                    ccol = 0;
                    ecol = 0;
                    if local {
                        off = if col < 0 {
                            -1
                        } else {
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                                + 1
                        };
                    } else {
                        row = 0;
                    }
                }
            }
        }
        *rowp = row;
        *scolp = scol + off;
        *ccolp = ccol + off;
        *ecolp = ecol + off;
    }
}
unsafe fn virtual_column(w: *mut c_void, n: i32, col: i32) -> i32 {
    unsafe {
        let offset = crate::cursor::mouse::reovim_vcol2col(w, n, col - 1, ptr::null_mut());
        let line = crate::storage::memline::reovim_ml_get_buf(buffer(w), n);
        let mut p = line.add(offset as usize);
        if *p == 0 {
            if p == line {
                return 0;
            }
            p = p.sub(crate::value::mbyte::reovim_utf_head_off(line, p.sub(1)) as usize + 1);
        }
        p.offset_from(line) as i32 + 1
    }
}
scroll!(reovim_topline_back,(w:*mut c_void,lp:*mut LineOffset)->(),s,{backwards(w,lp,true)});
scroll!(reovim_topline_back_winheight,(w:*mut c_void,lp:*mut LineOffset,limit:i32)->(),s,{backwards(w,lp,limit!=0)});
scroll!(reovim_botline_forw,(w:*mut c_void,lp:*mut LineOffset)->(),s,{forwards(w,lp)});
scroll!(reovim_check_top_offset,(w:*mut c_void)->bool,s,{top_offset(w)});
scroll!(reovim_cursor_correct_sms,(w:*mut c_void)->(),s,{correct_sms(w)});
scroll!(reovim_textpos2screenpos,(w:*mut c_void,p:*mut Position,row:*mut i32,start:*mut i32,col:*mut i32,end:*mut i32,local:bool)->(),s,{screen_position(w,p,row,start,col,end,local)});
scroll!(reovim_virtcol2col,(w:*mut c_void,n:i32,col:i32)->i32,s,{virtual_column(w,n,col)});
scroll!(reovim_f_virtcol2col,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
 (*ret).data.number = -1;
 for i in 0..3{if crate::value::expression::reovim_tv_check_for_number_arg(args,i)==0{return;}}
 let w=crate::value::window::reovim_find_win_by_nr_or_id(args);if w.is_null(){return;}
 let mut error=false;let n=crate::value::reovim_tv_get_number_chk(args.add(1),&mut error)as i32;if error||n<0||n>reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w)).read(reovim_state::typed_refs::buf::LINES){return;}
 let col=crate::value::reovim_tv_get_number_chk(args.add(2),&mut error)as i32;if error||col<0{return;}(*ret).data.number=i64::from(virtual_column(w,n,col));
});
scroll!(reovim_f_screenpos,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
 crate::value::reovim_tv_dict_alloc_ret(ret);let dict=(*ret).data.dict;let w=crate::value::window::reovim_find_win_by_nr_or_id(args);if w.is_null(){return;}
 let mut p=Position{line:crate::value::reovim_tv_get_number_chk(args.add(1),ptr::null_mut())as i32,col:crate::value::reovim_tv_get_number_chk(args.add(2),ptr::null_mut())as i32-1,extra:0};
 if p.line>reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w)).read(reovim_state::typed_refs::buf::LINES){(crate::value::typval_retired::reovim_value_number_error)(invalid_line_error_ptr(),i64::from(p.line));return;}p.col=p.col.max(0);
 let(mut row,mut start,mut col,mut end)=(0,0,0,0);screen_position(w,&mut p,&mut row,&mut start,&mut col,&mut end,false);
 for (key,n)in[(c"row",row),(c"col",start),(c"curscol",col),(c"endcol",end)]{crate::value::reovim_tv_dict_add_nr(dict,key.as_ptr().cast(),key.to_bytes().len(),i64::from(n));}
});
#[inline(never)]
pub(crate) unsafe fn advance(w: *mut c_void, col: i32) -> i32 {
    // SAFETY: Caller supplies a valid window pointer `w`.
    unsafe {
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        crate::cursor::reovim_coladvance(w, col, scratch.as_mut_ptr().cast())
    }
}
unsafe fn correct(w: *mut c_void) {
    unsafe {
        let (mut above_wanted, mut below_wanted) = (
            crate::options::reovim_get_scrolloff_value(w),
            crate::options::reovim_get_scrolloff_value(w),
        );
        if *mouse_dragging_ptr() > 0 {
            above_wanted = i64::from(*mouse_dragging_ptr() - 1);
            below_wanted = above_wanted;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
            == 1
        {
            above_wanted = 0;
            below_wanted = below_wanted.min(i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    / 2,
            ));
        }
        reovim_validate_botline_win(w);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::BOTLINE)
            == reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                .read(reovim_state::typed_refs::buf::LINES)
                + 1
            && *mouse_dragging_ptr() == 0
        {
            below_wanted = 0;
            above_wanted = above_wanted.min(i64::from(
                (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 1)
                    / 2,
            ));
        }
        let cln = (*position(w)).line;
        if i64::from(cln)
            >= i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE),
            ) + above_wanted
            && i64::from(cln)
                < i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE),
                ) - below_wanted
            && !reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w)
        {
            return;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::WRAP)
                == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::CLINE_HEIGHT)
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
        {
            reset_skip(w);
            return;
        }
        let (mut top, mut bot) = (
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BOTLINE)
                - 1,
        );
        let (mut above, mut below) = (
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPFILL),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::FILLER_ROWS),
        );
        while (i64::from(above) < above_wanted || i64::from(below) < below_wanted) && top < bot {
            if i64::from(below) < below_wanted
                && (below <= above || i64::from(above) >= above_wanted)
            {
                below += plines::reovim_plines_win_full(
                    w,
                    bot,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    true,
                    true,
                );
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    bot,
                    &mut bot,
                    ptr::null_mut(),
                );
                bot -= 1;
            }
            if i64::from(above) < above_wanted
                && (above < below || i64::from(below) >= below_wanted)
            {
                above += plines::reovim_plines_win_nofill(w, top, true);
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    top,
                    ptr::null_mut(),
                    &mut top,
                );
                if top < bot {
                    above += plines::reovim_win_get_fill(w, top + 1);
                }
                top += 1;
            }
        }
        if top == bot || bot == 0 {
            (*position(w)).line = top;
        } else if top > bot {
            (*position(w)).line = bot;
        } else {
            if cln < top
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
                    > 1
            {
                (*position(w)).line = top;
                *flags(w) &= !(1 | 2 | 8 | 16);
            }
            if cln > bot
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BOTLINE)
                    <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                        .read(reovim_state::typed_refs::buf::LINES)
            {
                (*position(w)).line = bot;
                *flags(w) &= !(1 | 2 | 8 | 16);
            }
        }
        check_moved(w);
        *flags(w) |= 128;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
    }
}
unsafe fn down(w: *mut c_void, count: i32, byfold: bool) -> bool {
    unsafe {
        let mut done = 0;
        let (mut width1, mut width2) = (0, 0);
        let sms = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
                != 0;
        if sms {
            width1 = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - col_off(w);
            width2 = width1 + col_off2(w);
        }
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE),
            ptr::null_mut(),
        );
        reovim_validate_cursor(w);
        let mut todo = count;
        while todo > 0 {
            let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE);
            let fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPFILL);
            let can_fill = fill
                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 1
                && fill < plines::reovim_win_get_fill(w, top);
            if top == 1
                && !can_fill
                && (!sms
                    || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        < width1)
            {
                break;
            }
            if sms
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    >= width1
            {
                let amount = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    >= width1 + width2
                {
                    width2
                } else {
                    width1
                };
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SKIPCOL) -= amount;
                redraw(w, 40);
                done += 1;
            } else if can_fill {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPFILL) += 1;
                done += 1;
            } else {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPLINE) -= 1;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SKIPCOL) = 0;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPFILL) = 0;
                let mut first = 0;
                if crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE),
                    &mut first,
                    ptr::null_mut(),
                ) {
                    done += i32::from(
                        !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                            w,
                            first - 1,
                            false,
                        ),
                    );
                    if !byfold {
                        todo -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE)
                            - first
                            - 1;
                    }
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::BOTLINE) -=
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE)
                            - first;
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::TOPLINE) = first;
                } else if crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                        - 1,
                    false,
                ) {
                    todo += 1;
                } else if sms {
                    let mut size = plines::reovim_linetabsize_eol(
                        w,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE),
                    );
                    if size > width1 {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::SKIPCOL) = width1;
                        size -= width1;
                        redraw(w, 40);
                    }
                    while size > width2 {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::SKIPCOL) += width2;
                        size -= width2;
                    }
                    done += 1;
                } else {
                    done += plines::reovim_plines_win_nofill(
                        w,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE),
                        true,
                    );
                }
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTLINE) -= 1;
            *flags(w) &= !(32 | 64);
            todo -= 1;
        }
        while reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
            > 1
            && crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
                    - 2,
                false,
            )
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE) -= 1;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPLINE),
                ptr::null_mut(),
            );
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::WROW) += done;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CLINE_ROW) += done;
        if (*position(w)).line
            == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::CLINE_ROW) = 0;
        }
        reovim_check_topfill(w, true);
        let mut row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WROW);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                != 0
        {
            validate_vcol(w);
            validate_height(w);
            row += reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::CLINE_HEIGHT)
                - 1
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                    / reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH);
        }
        let mut moved = false;
        while row
            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            && (*position(w)).line > 1
        {
            let mut first = 0;
            let n = (*position(w)).line;
            if crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                &mut first,
                ptr::null_mut(),
            ) {
                row -= i32::from(
                    !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        w,
                        n - 1,
                        false,
                    ),
                );
                (*position(w)).line = (first - 1).max(1);
            } else {
                row -= plines::reovim_plines_win(w, n, true);
                (*position(w)).line -= 1;
            }
            *flags(w) &= !(1 | 2 | 8 | 16 | 4);
            moved = true;
        }
        if moved {
            super::retired::foldAdjustCursor(w);
            advance(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::CURSWANT),
            );
        }
        (*position(w)).line = (*position(w)).line.max(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE),
        );
        moved
    }
}
unsafe fn up(w: *mut c_void, count: i32, byfold: bool) -> bool {
    unsafe {
        let old_top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        let old_bot = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::BOTLINE);
        let sms = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
                != 0;
        if sms
            || (byfold && reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w))
            || plines::reovim_win_may_fill(w)
        {
            let width1 = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - col_off(w);
            let width2 = width1 + col_off2(w);
            let mut size = 0;
            let previous = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL);
            if sms {
                size = plines::reovim_linetabsize_eol(
                    w,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE),
                );
            }
            let mut todo = count;
            while todo > 0 {
                todo += i32::from(
                    crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        w,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE)
                            - 1,
                        false,
                    ),
                );
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPFILL)
                    > 0
                {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::TOPFILL) -= 1;
                } else {
                    let mut n = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE);
                    if byfold {
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            n,
                            ptr::null_mut(),
                            &mut n,
                        );
                    }
                    if n == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                        && sms
                    {
                        let add = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::SKIPCOL)
                            > 0
                        {
                            width2
                        } else {
                            width1
                        };
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::SKIPCOL) += add;
                        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::SKIPCOL)
                            >= size
                        {
                            if n == reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(
                                w,
                            ))
                            .read(reovim_state::typed_refs::buf::LINES)
                            {
                                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .field(reovim_state::typed_refs::win::SKIPCOL) -= add;
                                break;
                            }
                            n += 1;
                        }
                    } else {
                        if n >= reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                            .read(reovim_state::typed_refs::buf::LINES)
                        {
                            break;
                        }
                        n += 1;
                    }
                    if n > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                    {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::BOTLINE) += n
                            - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::TOPLINE);
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPLINE) = n;
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPFILL) =
                            plines::reovim_win_get_fill(w, n);
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::SKIPCOL) = 0;
                        if todo > 1 && sms {
                            size = plines::reovim_linetabsize_eol(
                                w,
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::TOPLINE),
                            );
                        }
                    }
                }
                todo -= 1;
            }
            if previous > 0
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    > 0
            {
                redraw(w, 40);
            }
        } else {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE) += count;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTLINE) += count;
        }
        let length = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
            .read(reovim_state::typed_refs::buf::LINES);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::TOPLINE) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                .min(length);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::BOTLINE) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BOTLINE)
                .min(length + 1);
        reovim_check_topfill(w, false);
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE),
            ptr::null_mut(),
        );
        *flags(w) &= !(1 | 16 | 32);
        if (*position(w)).line
            < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
        {
            (*position(w)).line = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE);
            *flags(w) &= !(1 | 2 | 8 | 16 | 4);
            advance(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::CURSWANT),
            );
        }
        old_top
            != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
            || old_bot
                != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BOTLINE)
    }
}
scroll!(reovim_cursor_correct,(w:*mut c_void)->(),s,{correct(w)});
scroll!(reovim_scrolldown,(w:*mut c_void,count:i32,byfold:i32)->bool,s,{down(w,count,byfold!=0)});
scroll!(reovim_scrollup,(w:*mut c_void,count:i32,byfold:bool)->bool,s,{up(w,count,byfold)});
unsafe fn down_clamp() {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPFILL)
            < plines::reovim_win_get_fill(
                current(),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE),
            );
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPLINE)
            <= 1
            && !fill
        {
            return;
        }
        reovim_validate_cursor(current());
        let mut row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::WROW);
        row += if fill {
            1
        } else {
            plines::reovim_plines_win_nofill(
                current(),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE)
                    - 1,
                true,
            )
        };
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                != 0
        {
            validate_height(current());
            validate_vcol(current());
            row += reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::CLINE_HEIGHT)
                - 1
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                    / reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH);
        }
        if i64::from(row)
            < i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
            ) - crate::options::reovim_get_scrolloff_value(current())
        {
            if fill {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::TOPFILL) += 1;
                reovim_check_topfill(current(), true);
            } else {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::TOPLINE) -= 1;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::TOPFILL) = 0;
            }
            crate::value::window::eval_retired::reovim_window_folding(
                current(),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::TOPLINE),
                ptr::null_mut(),
            );
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .field(reovim_state::typed_refs::win::BOTLINE) -= 1;
            *flags(current()) &= !(1 | 16 | 32);
        }
    }
}
unsafe fn up_clamp() {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPLINE)
            == reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::LINES)
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::TOPFILL)
                == 0
        {
            return;
        }
        reovim_validate_cursor(current());
        let mut row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::WROW)
            - plines::reovim_plines_win_nofill(
                current(),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE),
                true,
            )
            - reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::TOPFILL);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                != 0
        {
            validate_vcol(current());
            row -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                / reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH);
        }
        if i64::from(row) >= crate::options::reovim_get_scrolloff_value(current()) {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::TOPFILL)
                > 0
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::TOPFILL) -= 1;
            } else {
                crate::value::window::eval_retired::reovim_window_folding(
                    current(),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::TOPLINE),
                    ptr::null_mut(),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .field(reovim_state::typed_refs::win::TOPLINE),
                );
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::TOPLINE) += 1;
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .field(reovim_state::typed_refs::win::BOTLINE) += 1;
            *flags(current()) &= !(1 | 16 | 32);
        }
    }
}
unsafe fn cursor_bind() {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let p = *position(current());
        if !CURSORBIND_STATE.with_borrow_mut(|st| st.update_if_changed(current(), p)) {
            return;
        }
        let want = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::CURSWANT);
        let set_want = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::SET_CURSWANT);
        let old_window = current();
        let old_buffer = *crate::value::window::host::current_buf();
        let old_select = *visual_select_ptr();
        let old_active = *crate::value::window::host::visual_active();
        *visual_select_ptr() = false;
        *crate::value::window::host::visual_active() = false;
        let mut w = *crate::value::window::host::first_win();
        while !w.is_null() {
            *crate::value::window::host::current_win() = w;
            *crate::value::window::host::current_buf() = buffer(current());
            if current() != old_window
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::CURSORBIND)
                    != 0
            {
                (*position(current())).line =
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::DIFF)
                        != 0
                    {
                        super::retired::diff_get_corresponding_line(old_buffer, p.line)
                    } else {
                        p.line
                    };
                (*position(current())).col = p.col;
                (*position(current())).extra = p.extra;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::CURSWANT) = want;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::SET_CURSWANT) = set_want;
                let restart = reovim_base::editor_globals::restart_edit();
                reovim_base::editor_globals::set_restart_edit(1);
                crate::cursor::reovim_check_cursor(current());
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::SCROLLBIND)
                    == 0
                {
                    reovim_validate_cursor(current());
                }
                reovim_base::editor_globals::set_restart_edit(restart);
                crate::value::marks::reovim_mark_mb_adjustpos(
                    *crate::value::window::host::current_buf(),
                    position(current()),
                );
                redraw(current(), 10);
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::SCROLLBIND)
                    == 0
                {
                    update_top(current());
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
            }
            w = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        *visual_select_ptr() = old_select;
        *crate::value::window::host::visual_active() = old_active;
        *crate::value::window::host::current_win() = old_window;
        *crate::value::window::host::current_buf() = old_buffer;
    }
}
scroll!(reovim_scrolldown_clamp,()->(),s,{down_clamp()});
scroll!(reovim_scrollup_clamp,()->(),s,{up_clamp()});
scroll!(reovim_do_check_cursorbind,()->(),s,{cursor_bind()});
unsafe fn scroll_redraw(forward: bool, count: i32) {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPLINE);
        let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::SKIPCOL);
        let fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPFILL);
        let line = (*position(current())).line;
        let moved = if forward {
            up(current(), count, true)
        } else {
            down(current(), count, true)
        };
        if crate::options::reovim_get_scrolloff_value(current()) > 0 {
            correct(current());
            check_moved(current());
            *flags(current()) |= 128;
            while reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::TOPLINE)
                == top
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    == skip
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPFILL)
                    == fill
            {
                if forward {
                    if (*position(current())).line > line
                        || crate::input::edit::motion::reovim_cursor_down(1, false) == 0
                    {
                        break;
                    }
                } else if (*position(current())).line < line
                    || top == 1
                    || crate::input::edit::motion::reovim_cursor_up(1, false) == 0
                {
                    break;
                }
                check_moved(current());
                *flags(current()) |= 128;
            }
        }
        if moved {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
        }
        correct_sms(current());
        if (*position(current())).line != line {
            advance(
                current(),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::CURSWANT),
            );
        }
        redraw(current(), 10);
    }
}
unsafe fn overlap(dir: i32) -> i32 {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let minimum = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            - 2;
        reovim_validate_botline_win(current());
        if (dir == -1
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::TOPLINE)
                == 1)
            || (dir == 1
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::BOTLINE)
                    > reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::value::window::host::current_buf(),
                    )
                    .read(reovim_state::typed_refs::buf::LINES))
        {
            return minimum + 2;
        }
        let mut lo = LineOffset {
            line: if dir == 1 {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::BOTLINE)
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE)
                    - 1
            },
            filler: 0,
            height: 0,
        };
        lo.filler = plines::reovim_win_get_fill(current(), lo.line + i32::from(dir == -1))
            - if dir == 1 {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::FILLER_ROWS)
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPFILL)
            };
        lo.height = if lo.filler > 0 {
            1
        } else {
            plines::reovim_plines_win_nofill(current(), lo.line, true)
        };
        let h1 = lo.height;
        if h1 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(current(), &mut lo, true);
        } else {
            forwards(current(), &mut lo);
        }
        let h2 = lo.height;
        if h2 == i32::MAX || h2 + h1 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(current(), &mut lo, true);
        } else {
            forwards(current(), &mut lo);
        }
        let h3 = lo.height;
        if h3 == i32::MAX || h3 + h2 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(current(), &mut lo, true);
        } else {
            forwards(current(), &mut lo);
        }
        let h4 = lo.height;
        if h4 == i32::MAX || h4 + h3 + h2 > minimum || h3 + h2 + h1 > minimum {
            minimum + 1
        } else {
            minimum
        }
    }
}
unsafe fn smooth(dir: i32, mut count: i32, curscount: *mut i32) -> bool {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let sms = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::SMOOTHSCROLL);
        let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::SKIPCOL);
        let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPLINE);
        let fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPFILL);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .field(reovim_state::typed_refs::win::SMOOTHSCROLL) = 1;
        scroll_redraw(dir == 1, count);
        if sms == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::SKIPCOL)
                > 0
        {
            let mut fixdir = dir;
            if i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE)
                    - top,
            )
            .abs()
                > i64::from(dir == -1)
            {
                fixdir = -dir;
            }
            let width1 = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - col_off(current());
            let width2 = width1 + col_off2(current());
            count = 1
                + (reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    - width1
                    - 1)
                    / width2;
            if fixdir == 1 {
                count = 1
                    + (plines::reovim_linetabsize_eol(
                        current(),
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                            .read(reovim_state::typed_refs::win::TOPLINE),
                    ) - reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        - width1
                        + width2
                        - 1)
                        / width2;
            }
            scroll_redraw(fixdir == 1, count);
            *curscount += count * if fixdir == dir { 1 } else { -1 };
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .field(reovim_state::typed_refs::win::SMOOTHSCROLL) = sms;
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPLINE)
            != top
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::TOPFILL)
                != fill
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::SKIPCOL)
                != skip
    }
}
scroll!(reovim_scroll_redraw,(direction:i32,count:i32)->(),s,{scroll_redraw(direction!=0,count)});
scroll!(reovim_get_scroll_overlap,(direction:i32)->i32,s,{overlap(direction)});
scroll!(reovim_scroll_with_sms,(direction:i32,count:i32,curscount:*mut i32)->bool,s,{smooth(direction,count,curscount)});
unsafe fn halfway(w: *mut c_void, atend: bool, prefer_above: bool) {
    unsafe {
        let old_top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        let mut lo = LineOffset {
            line: (*position(w)).line,
            filler: 0,
            height: 0,
        };
        let mut bo = LineOffset {
            line: lo.line,
            filler: 0,
            height: 0,
        };
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            lo.line,
            &mut lo.line,
            &mut bo.line,
        );
        let mut used = plines::reovim_plines_win_nofill(w, lo.line, true);
        let mut top = lo.line;
        let mut skip = 0;
        let sms = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
                != 0;
        let mut want = 0;
        if sms {
            if atend {
                want = (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - used)
                    / 2;
                used = 0;
            } else {
                want = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
            }
        }
        let mut fill = 0;
        while top > 1 {
            if sms {
                backwards(w, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                used += lo.height;
                if !atend
                    && bo.line
                        < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                            .read(reovim_state::typed_refs::buf::LINES)
                {
                    forwards(w, &mut bo);
                    used += bo.height;
                }
                if used > want {
                    if used - lo.height < want {
                        top = lo.line;
                        fill = lo.filler;
                        skip = reovim_skipcol_from_plines(w, used - want);
                    }
                    break;
                }
                top = lo.line;
                fill = lo.filler;
                continue;
            }
            let mut done = false;
            let (mut above, mut below) = (0, 0);
            for round in 1..=2 {
                if if prefer_above {
                    round == 2 && below < above
                } else {
                    round == 1 && below <= above
                } {
                    if bo.line
                        < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                            .read(reovim_state::typed_refs::buf::LINES)
                    {
                        forwards(w, &mut bo);
                        used += bo.height;
                        if used
                            > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        {
                            done = true;
                            break;
                        }
                        below += bo.height;
                    } else {
                        below += 1;
                        if atend {
                            used += 1;
                        }
                    }
                }
                if if prefer_above {
                    round == 1 && below >= above
                } else {
                    round == 1 && below > above
                } {
                    backwards(w, &mut lo, true);
                    if lo.height == i32::MAX {
                        used = i32::MAX;
                    } else {
                        used += lo.height;
                    }
                    if used
                        > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    {
                        done = true;
                        break;
                    }
                    above += lo.height;
                    top = lo.line;
                    fill = lo.filler;
                }
            }
            if done {
                break;
            }
        }
        if !crate::value::window::eval_retired::reovim_window_folding(
            w,
            top,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE),
            ptr::null_mut(),
        ) && (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
            != top
            || skip != 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL)
                != 0)
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE) = top;
            if skip != 0 {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SKIPCOL) = skip;
                redraw(w, 40);
            } else if sms {
                reset_skip(w);
            }
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::TOPFILL) = fill;
        if old_top
            > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTFILL) = false;
        }
        reovim_check_topfill(w, false);
        *flags(w) &= !(1 | 16 | 32 | 64);
        *flags(w) |= 128;
    }
}
unsafe fn cursor_top(w: *mut c_void, min_scroll: i32, always: bool) {
    unsafe {
        let old_top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        let old_skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SKIPCOL);
        let old_fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPFILL);
        let mut off = crate::options::reovim_get_scrolloff_value(w);
        if *mouse_dragging_ptr() > 0 {
            off = i64::from(*mouse_dragging_ptr() - 1);
        }
        validate_height(w);
        let mut scrolled = 0;
        let mut used = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::CLINE_HEIGHT);
        if (*position(w)).line
            < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
        {
            scrolled = used;
        }
        let (mut top, mut bot) = (0, 0);
        if crate::value::window::eval_retired::reovim_window_folding(
            w,
            (*position(w)).line,
            &mut top,
            &mut bot,
        ) {
            top -= 1;
            bot += 1;
        } else {
            top = (*position(w)).line - 1;
            bot = (*position(w)).line + 1;
        }
        let mut new_top = top + 1;
        let mut extra = plines::reovim_win_get_fill(w, (*position(w)).line);
        while top > 0 {
            let n = plines::reovim_plines_win_nofill(w, top, true);
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                top,
                &mut top,
                ptr::null_mut(),
            );
            if top
                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
            {
                scrolled += n;
            }
            if (new_top
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
                || scrolled > min_scroll)
                && i64::from(extra) >= off
            {
                break;
            }
            used += n;
            if i64::from(extra + n) <= off
                && bot
                    < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                        .read(reovim_state::typed_refs::buf::LINES)
            {
                used +=
                    plines::reovim_plines_win_full(w, bot, &mut bot, ptr::null_mut(), true, true);
            }
            if used
                > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            {
                break;
            }
            extra += n;
            new_top = top;
            top -= 1;
            bot += 1;
        }
        if used
            > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
        {
            halfway(w, false, false);
        } else {
            if new_top
                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
                || always
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPLINE) = new_top;
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
                    .min((*position(w)).line);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPFILL) = plines::reovim_win_get_fill(
                w,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE),
            );
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPFILL)
                > 0
                && i64::from(extra) > off
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPFILL) -= extra - off as i32;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPFILL) =
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPFILL)
                        .max(0);
            }
            reovim_check_topfill(w, false);
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                != old_top
            {
                reset_skip(w);
            } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                == (*position(w)).line
            {
                validate_vcol(w);
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                {
                    reset_skip(w);
                }
            }
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                != old_top
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    != old_skip
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPFILL)
                    != old_fill
            {
                *flags(w) &= !(1 | 16 | 32 | 64);
            }
            *flags(w) |= 128;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
        }
    }
}
scroll!(reovim_scroll_cursor_top,(w:*mut c_void,min_scroll:i32,always:i32)->(),s,{cursor_top(w,min_scroll,always!=0)});
scroll!(reovim_scroll_cursor_halfway,(w:*mut c_void,atend:bool,prefer_above:bool)->(),s,{halfway(w,atend,prefer_above)});
unsafe fn page(
    dir: i32,
    mut count: i32,
    half: bool,
    operator: *mut c_void,
    command: *mut c_void,
) -> i32 {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let mut moved = false;
        let length = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .read(reovim_state::typed_refs::buf::LINES);
        let old_col = (*position(current())).col;
        let old_want = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::CURSWANT);
        let old_line = (*position(current())).line;
        if half {
            if count != 0 {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::SCROLL) = i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        .min(count),
                );
            }
            count = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                .min(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::SCROLL) as i32,
                );
            let mut curscount = count;
            if dir == 1
                && (reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE)
                    + reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    + count
                    > length
                    || reovim_display::decoration_lifecycle::reovim_win_lines_concealed(current()))
            {
                let mut n = correct_topline(
                    current(),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::TOPLINE),
                    ptr::null_mut(),
                    false,
                    ptr::null_mut(),
                );
                if n - count
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::TOPLINE)
                        < length
                {
                    n += plines::reovim_plines_m_win(
                        current(),
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                            .read(reovim_state::typed_refs::win::TOPLINE)
                            + 1,
                        length,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                            + count,
                    );
                }
                if n < reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    + count
                {
                    count = n - reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
                }
            }
            if count > 0 {
                moved = smooth(dir, count, &mut curscount);
                (*position(current())).line = old_line;
                (*position(current())).col = old_col;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::CURSWANT) = old_want;
            }
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::WRAP)
                != 0
            {
                let _ = super::retired::nv_screengo(operator, dir, curscount, true);
            } else if dir == 1 {
                crate::input::edit::motion::reovim_cursor_down_inner(current(), curscount, true);
            } else {
                crate::input::edit::motion::reovim_cursor_up_inner(current(), curscount, true);
            }
        } else {
            let window = *crate::value::window::host::window_option();
            count *= if *crate::value::window::host::first_win()
                == *crate::value::window::host::last_win()
                && window > 0
                && window < i64::from(*crate::value::window::host::rows() - 1)
            {
                (window as i32 - 2).max(1)
            } else {
                overlap(dir)
            };
            moved = smooth(dir, count, &mut count);
            if moved {
                reovim_validate_botline_win(current());
                let n = if dir == 1 {
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::TOPLINE)
                } else {
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::BOTLINE)
                        - 1
                };
                (*position(current())).line = n.max(1);
            }
        }
        if crate::options::reovim_get_scrolloff_value(current()) > 0 {
            correct(current());
        }
        super::retired::foldAdjustCursor(current());
        moved = moved
            || old_col != (*position(current())).col
            || old_line != (*position(current())).line;
        if !moved {
            crate::input::buffer::retired::beep_flush();
        } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
            == 0
        {
            crate::input::edit::motion::reovim_beginline(2 | 4);
        } else if *crate::value::window::host::start_of_line() != 0 {
            super::retired::nv_g_home_m_cmd(command);
        }
        i32::from(moved)
    }
}
scroll!(reovim_pagescroll,(dir:i32,count:i32,half:bool,operator:*mut c_void,command:*mut c_void)->i32,s,{page(dir,count,half,operator,command)});
unsafe fn cursor_bot(w: *mut c_void, min_scroll: i32, set_topbot: bool) {
    unsafe {
        let old_top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        let old_skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SKIPCOL);
        let old_fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPFILL);
        let old_bot = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::BOTLINE);
        let old_valid = *flags(w);
        let old_empty = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::EMPTY_ROWS);
        let cln = (*position(w)).line;
        let sms = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
                != 0;
        let mut lo = LineOffset {
            line: 0,
            filler: 0,
            height: 0,
        };
        if set_topbot {
            let mut used = 0;
            let mut last = cln;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                cln,
                ptr::null_mut(),
                &mut last,
            );
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTLINE) = last + 1;
            lo.line = last + 1;
            loop {
                backwards(w, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                if used + lo.height
                    > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                {
                    if sms
                        && used
                            < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    {
                        let offset = used + lo.height
                            - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
                        used = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPFILL) = lo.filler;
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPLINE) = lo.line;
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::SKIPCOL) =
                            reovim_skipcol_from_plines(w, offset);
                    }
                    break;
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPFILL) = lo.filler;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::TOPLINE) = lo.line;
                used += lo.height;
            }
            empty_rows(w, used);
            *flags(w) |= 32 | 64;
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                != old_top
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPFILL)
                    != old_fill
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    != old_skip
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    != 0
            {
                *flags(w) &= !(1 | 16);
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    != old_skip
                {
                    redraw(w, 40);
                } else {
                    reset_skip(w);
                }
            }
        } else {
            reovim_validate_botline_win(w);
        }
        let mut used = plines::reovim_plines_win_nofill(w, cln, true);
        let mut scrolled = 0;
        if cln
            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BOTLINE)
        {
            scrolled = used;
            if cln
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BOTLINE)
            {
                scrolled -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::EMPTY_ROWS);
            }
            if sms {
                let mut top_rows = plines::reovim_plines_win_nofill(
                    w,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE),
                    false,
                );
                let width1 = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - col_off(w);
                if width1 > 0 {
                    let width2 = width1 + col_off2(w);
                    let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL);
                    let skip_rows = if skip > width1 {
                        (skip - width1) / width2 + 1
                    } else {
                        i32::from(skip > 0)
                    };
                    top_rows -= skip_rows;
                    if top_rows
                        > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    {
                        scrolled += top_rows
                            - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
                    }
                }
            }
        }
        let mut bo = LineOffset {
            line: 0,
            filler: 0,
            height: 0,
        };
        if !crate::value::window::eval_retired::reovim_window_folding(
            w,
            (*position(w)).line,
            &mut lo.line,
            &mut bo.line,
        ) {
            lo.line = cln;
            bo.line = cln;
        }
        lo.filler = 0;
        bo.filler = 0;
        let fill_below = plines::reovim_win_get_fill(
            w,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BOTLINE),
        ) - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::FILLER_ROWS);
        let mut extra = 0;
        let so = crate::options::reovim_get_scrolloff_value(w);
        let wanted = || {
            if *mouse_dragging_ptr() > 0 {
                i64::from(*mouse_dragging_ptr() - 1)
            } else {
                so
            }
        };
        while lo.line > 1 {
            if (((scrolled <= 0 || scrolled >= min_scroll) && i64::from(extra) >= wanted())
                || bo.line + 1
                    > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                        .read(reovim_state::typed_refs::buf::LINES))
                && lo.line
                    <= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                && (lo.line
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                    || lo.filler >= fill_below)
            {
                break;
            }
            let previous = lo.line;
            backwards(w, &mut lo, true);
            if lo.height == i32::MAX {
                used = i32::MAX;
            } else {
                used += lo.height;
            }
            if used
                > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            {
                break;
            }
            if lo.line
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BOTLINE)
                && (lo.line
                    > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                    || lo.filler <= fill_below)
            {
                scrolled += lo.height;
                if lo.line
                    == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                    && previous
                        > reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )
                        .read(reovim_state::typed_refs::win::BOTLINE)
                {
                    scrolled -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::EMPTY_ROWS);
                }
            }
            if bo.line
                < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                    .read(reovim_state::typed_refs::buf::LINES)
            {
                let previous = bo.line;
                forwards(w, &mut bo);
                used += bo.height;
                if used
                    > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                {
                    break;
                }
                if i64::from(extra) < wanted() || scrolled < min_scroll {
                    extra += bo.height;
                    if bo.line
                        >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::BOTLINE)
                        || (bo.line + 1
                            == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::BOTLINE)
                            && bo.filler
                                > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::FILLER_ROWS))
                    {
                        scrolled += bo.height;
                        if bo.line
                            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            )
                            .read(reovim_state::typed_refs::win::BOTLINE)
                            && previous
                                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                    *crate::value::window::host::current_win(),
                                )
                                .read(reovim_state::typed_refs::win::BOTLINE)
                        {
                            scrolled -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::EMPTY_ROWS);
                        }
                    }
                }
            }
        }
        let line_count = if scrolled <= 0 {
            0
        } else if used
            > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
        {
            used
        } else {
            let mut count = 0;
            bo.filler = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPFILL);
            bo.line = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                - 1;
            let mut n = 0;
            while n < scrolled
                && bo.line
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE)
            {
                forwards(w, &mut bo);
                n += bo.height;
                count += 1;
            }
            if n < scrolled { 9999 } else { count }
        };
        if line_count
            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            && line_count > min_scroll
        {
            halfway(w, false, true);
        } else if line_count > 0 {
            up(w, if sms { scrolled } else { line_count }, true);
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
            == old_top
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL)
                == old_skip
            && set_topbot
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTLINE) = old_bot;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::EMPTY_ROWS) = old_empty;
            *flags(w) = old_valid;
        }
        *flags(w) |= 128;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
        if set_topbot {
            correct_sms(w);
        }
    }
}
scroll!(reovim_scroll_cursor_bot,(w:*mut c_void,min_scroll:i32,set_topbot:bool)->(),s,{cursor_bot(w,min_scroll,set_topbot)});
unsafe fn update_top(w: *mut c_void) {
    unsafe {
        let mut check_bot = false;
        let local = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::SCROLLOFF);
        let so = if *local >= 0 {
            local
        } else {
            crate::options::host::global_scrolloff().cast_mut()
        };
        let saved = *so;
        if reovim_base::editor_globals::skip_update_topline() {
            return;
        }
        if (*crate::startup::globals_retired::default_grid
            .get()
            .cast::<crate::value::abi_types::ScreenGrid>())
        .chars
        .is_null()
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                == 0
        {
            crate::cursor::reovim_check_cursor_lnum(w);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE) = (*position(w)).line;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTLINE) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::SCROLLBIND_POS) = 1;
            return;
        }
        check_moved(w);
        if *flags(w) & 128 != 0 {
            return;
        }
        if *mouse_dragging_ptr() > 0 {
            *so = i64::from(*mouse_dragging_ptr() - 1);
        }
        let old_top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        let old_fill = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPFILL);
        let b = buffer(w);
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::LINES)
            == 1
            && *crate::storage::memline::reovim_ml_get_buf(b, 1) == 0
        {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                != 1
            {
                redraw(w, 40);
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPLINE) = 1;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTLINE) = 2;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::SKIPCOL) = 0;
            *flags(w) |= 32 | 64;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::SCROLLBIND_POS) = 1;
        } else {
            let mut check_top = false;
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
                > 1
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    > 0
            {
                if (*position(w)).line
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                    || top_offset(w)
                {
                    check_top = true;
                } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    > 0
                    && (*position(w)).line
                        == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE)
                {
                    let mut col = 0;
                    plines::reovim_getvvcol(
                        w,
                        position(w),
                        &mut col,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    let overlap = marker(w, -1);
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        + overlap
                        > col
                    {
                        check_top = true;
                    }
                }
            }
            if !check_top
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPFILL)
                    > plines::reovim_win_get_fill(
                        w,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE),
                    )
            {
                check_top = true;
            }
            if check_top {
                let half = (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    / 2
                    - 1)
                .max(2);
                let mut n = 0i64;
                if reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w) {
                    let mut line = (*position(w)).line;
                    while i64::from(line)
                        < i64::from(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::TOPLINE),
                        ) + *so
                    {
                        if line
                            >= reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                                .read(reovim_state::typed_refs::buf::LINES)
                        {
                            break;
                        }
                        n += i64::from(
                            !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                                w, line, false,
                            ),
                        );
                        if n >= i64::from(half) {
                            break;
                        }
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            line,
                            ptr::null_mut(),
                            &mut line,
                        );
                        line += 1;
                    }
                } else {
                    n = i64::from(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE),
                    ) + *so
                        - i64::from((*position(w)).line);
                }
                if n >= i64::from(half) {
                    halfway(w, false, false);
                } else {
                    cursor_top(w, reovim_scrolljump_value(w), false);
                    check_bot = true;
                }
            } else {
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::TOPLINE),
                    ptr::null_mut(),
                );
                check_bot = true;
            }
        }
        if check_bot {
            if *flags(w) & 64 == 0 {
                reovim_validate_botline_win(w);
            }
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BOTLINE)
                <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                    .read(reovim_state::typed_refs::buf::LINES)
            {
                if (*position(w)).line
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                {
                    if i64::from((*position(w)).line)
                        >= i64::from(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::BOTLINE),
                        ) - *so
                        || reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w)
                    {
                        let mut n = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::EMPTY_ROWS);
                        let mut lo = LineOffset {
                            line: (*position(w)).line,
                            filler: 0,
                            height: 0,
                        };
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            lo.line,
                            ptr::null_mut(),
                            &mut lo.line,
                        );
                        n += reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::FILLER_ROWS);
                        while lo.line
                            < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::BOTLINE)
                            && (lo.line + 1
                                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::BOTLINE)
                                || lo.filler == 0)
                        {
                            n += lo.height;
                            if i64::from(n) >= *so {
                                break;
                            }
                            forwards(w, &mut lo);
                        }
                        if i64::from(n) >= *so {
                            check_bot = false;
                        }
                    } else {
                        check_bot = false;
                    }
                }
                if check_bot {
                    let mut n = 0i64;
                    if reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w) {
                        let mut line = (*position(w)).line;
                        while i64::from(line)
                            >= i64::from(
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::BOTLINE),
                            ) - *so
                        {
                            if line <= 0 {
                                break;
                            }
                            n += i64::from(
                                !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                                    w,
                                    line - 1,
                                    false,
                                ),
                            );
                            if n > i64::from(
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                                    + 1,
                            ) {
                                break;
                            }
                            crate::value::window::eval_retired::reovim_window_folding(
                                w,
                                line,
                                &mut line,
                                ptr::null_mut(),
                            );
                            line -= 1;
                        }
                    } else {
                        n = i64::from(
                            (*position(w)).line
                                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::BOTLINE)
                                + 1,
                        ) + *so;
                    }
                    if n <= i64::from(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                            + 1,
                    ) {
                        cursor_bot(w, reovim_scrolljump_value(w), false);
                    } else {
                        halfway(w, false, false);
                    }
                }
            }
        }
        *flags(w) |= 128;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
        anchored(w);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
            != old_top
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPFILL)
                != old_fill
        {
            reovim_base::editor_globals::set_dollar_vcol(-1);
            redraw(w, 10);
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
                == 0
            {
                reset_skip(w);
            } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL)
                != 0
            {
                redraw(w, 35);
            }
            if (*position(w)).line
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
            {
                columns(w, true);
            }
        }
        *so = saved;
    }
}
scroll!(reovim_update_topline,(w:*mut c_void)->(),s,{update_top(w)});
unsafe fn columns(w: *mut c_void, may_scroll: bool) {
    unsafe {
        update_top(w);
        if *flags(w) & 16 == 0 {
            cursor_rows(w);
        }
        let (mut start, mut end) = (0, 0);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::CLINE_FOLDED)
        {
            start = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN) = start;
            end = start;
        } else {
            plines::reovim_getvvcol(
                w,
                position(w),
                &mut start,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
                &mut end,
            );
        }
        if start > reovim_base::editor_globals::dollar_vcol() {
            reovim_base::editor_globals::set_dollar_vcol(-1);
        }
        let mut extra = col_off(w);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::WCOL) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                + extra;
        end += extra;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::WROW) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::CLINE_ROW);
        let width1 = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            - extra;
        let mut width2 = 0;
        let mut did_sub = false;
        if width1 <= 0 {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WCOL) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - 1;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WROW) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 1
                    - if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::WRAP)
                        != 0
                    {
                        0
                    } else {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::EMPTY_ROWS)
                    };
        } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                != 0
        {
            width2 = width1 + col_off2(w);
            let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL);
            if (*position(w)).line
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
                && skip > 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::WCOL)
                    >= skip
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::WCOL) -= if skip <= width1 {
                    width2
                } else {
                    width2 * ((skip - width1) / width2 + 1)
                };
                did_sub = true;
            }
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::WCOL)
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            {
                let n = (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::WCOL)
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH))
                    / width2
                    + 1;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::WCOL) -= n * width2;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::WROW) += n;
            }
        } else if may_scroll
            && !reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::CLINE_FOLDED)
        {
            let siso = crate::options::lifecycle::reovim_get_sidescrolloff_value(w);
            let left = i64::from(
                start
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::LEFTCOL),
            ) - siso;
            let right = i64::from(
                end - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LEFTCOL),
            ) - (i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH),
            ) - siso)
                + 1;
            if left < 0 || right > 0 {
                let mut diff = if left < 0 { -left } else { right };
                let new_left =
                    if *side_scroll_ptr() == 0 || diff >= i64::from(width1 / 2) || right >= left {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::WCOL)
                            - extra
                            - width1 / 2
                    } else {
                        if diff < *side_scroll_ptr() {
                            diff = *side_scroll_ptr();
                        }
                        if left < 0 {
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::LEFTCOL)
                                - diff as i32
                        } else {
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .read(reovim_state::typed_refs::win::LEFTCOL)
                                + diff as i32
                        }
                    }
                    .max(0);
                if new_left
                    != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::LEFTCOL)
                {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::LEFTCOL) = new_left;
                    anchored(w);
                    redraw(w, 40);
                }
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WCOL) -=
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LEFTCOL);
        } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WCOL)
            > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL)
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WCOL) -=
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LEFTCOL);
        } else {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WCOL) = 0;
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::WROW) += if (*position(w)).line
            == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
        {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPFILL)
        } else {
            plines::reovim_win_get_fill(w, (*position(w)).line)
        };
        let mut plines = 0;
        let so = crate::options::reovim_get_scrolloff_value(w);
        let previous = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SKIPCOL);
        let past = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WROW)
            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            || ((previous > 0
                || i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::WROW),
                ) + so
                    >= i64::from(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                    ))
                && {
                    plines = plines::reovim_plines_win_nofill(w, (*position(w)).line, false);
                    plines
                        > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                });
        if past
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                != 0
            && (*position(w)).line
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
            && width2 > 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                != 0
        {
            extra = 0;
            if i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL),
            ) + so * i64::from(width2)
                > i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
                )
            {
                extra = 1;
            }
            if plines == 0 {
                plines = plines::reovim_plines_win(w, (*position(w)).line, false);
            }
            plines -= 1;
            let mut n = if i64::from(plines)
                > i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::WROW),
                ) + so
            {
                (i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::WROW),
                ) + so) as i32
            } else {
                plines
            };
            if i64::from(n)
                >= i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::SKIPCOL)
                            / width2,
                ) - so
            {
                extra += 2;
            }
            if extra == 3
                || i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                ) <= so * 2
            {
                n = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                    / width2;
                n = if n > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    / 2
                {
                    n - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        / 2
                } else {
                    0
                };
                n = n.min(
                    plines
                        - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        + 1,
                );
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SKIPCOL) =
                    if n > 0 { width1 + (n - 1) * width2 } else { 0 };
            } else if extra == 1 {
                extra = ((i64::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL),
                ) + so * i64::from(width2)
                    - i64::from(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
                    )
                    + i64::from(width2 - 1))
                    / i64::from(width2)) as i32;
                if extra > 0 {
                    if extra * width2
                        > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::SKIPCOL)
                    {
                        extra = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::SKIPCOL)
                            / width2;
                    }
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::SKIPCOL) -= extra * width2;
                }
            } else if extra == 2 {
                end = (n - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    + 1)
                    * width2;
                while end
                    > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                {
                    end -= width2;
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SKIPCOL) =
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        .max(end);
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WROW) -= if did_sub {
                (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    - previous)
                    / width2
            } else {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    / width2
            };
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::WROW)
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            {
                extra = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::WROW)
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    + 1;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SKIPCOL) += extra * width2;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::WROW) -= extra;
            }
            extra = (previous
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL))
                / width2;
            if !(*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::GRIDVIEW)
                .cast::<crate::value::abi_types::GridView>())
            .target
            .is_null()
            {
                crate::upcalls_l6_screen::reovim_upcall_l6s_win_scroll_lines(w, 0, extra);
            }
        } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
            == 0
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::SKIPCOL) = 0;
        }
        if previous
            != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL)
        {
            redraw(w, 35);
        }
        redraw_column(w);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VALID_LEFTCOL) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VALID_SKIPCOL) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL);
        *flags(w) |= 2 | 1 | 4;
    }
}
scroll!(reovim_curs_columns,(w:*mut c_void,may_scroll:i32)->(),s,{columns(w,may_scroll!=0)});

pub use reovim_curs_columns as curs_columns;
pub(crate) use reovim_update_topline as update_topline;

#[cfg(test)]
mod scroll_safe_tests {
    use super::CursorbindState;
    use crate::value::mbyte::Position;

    #[test]
    fn cursorbind_state_detects_window_and_position_changes() {
        let mut st = CursorbindState::empty();
        let w1 = core::ptr::without_provenance_mut::<core::ffi::c_void>(0x1000);
        let w2 = core::ptr::without_provenance_mut::<core::ffi::c_void>(0x2000);
        let p1 = Position {
            line: 5,
            col: 2,
            extra: 0,
        };
        let p2 = Position {
            line: 5,
            col: 3,
            extra: 0,
        };

        assert!(st.update_if_changed(w1, p1));
        assert!(!st.update_if_changed(w1, p1));
        assert!(st.update_if_changed(w1, p2));
        assert!(!st.update_if_changed(w1, p2));
        assert!(st.update_if_changed(w2, p2));
    }
}

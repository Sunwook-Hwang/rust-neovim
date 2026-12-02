//! Line/filler stepping and screen coordinates share viewport/text owners.
use super::*;
pub(crate) use crate::value::abi_types::W_BOTFILL;
#[repr(C)]
pub struct ScrollHost(pub u8);
#[inline]
fn viewport_host() -> *const Host {
    &raw const super::retired::reovim_viewport_host
}
#[inline]
fn motion_host() -> *const crate::input::edit::motion::MotionHost {
    (&raw const crate::input::edit::retired::reovim_insert_motion_host).cast()
}
#[inline]
fn expression_host() -> *const crate::value::expression::ExpressionHost {
    (&raw const crate::input::edit::reovim_expression_host).cast()
}
#[inline]
fn mouse_host() -> *const crate::cursor::mouse::Host {
    (&raw const crate::cursor::mouse::retired::reovim_mouse_host).cast()
}
#[inline]
fn memline_host() -> *const crate::storage::memline::Host {
    (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST).cast()
}
#[inline]
fn mbyte_host() -> *const crate::value::mbyte::MbyteHost {
    (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast()
}
#[inline]
fn dollar_column_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::dollar_vcol).cast()
}
#[inline]
fn side_scroll_ptr() -> *const i64 {
    (&raw const crate::startup::globals_retired::p_ss).cast()
}
#[inline]
fn invalid_line_error_ptr() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_invalid_line_number_nr).cast()
}
#[inline]
fn mouse_dragging_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::mouse_dragging).cast()
}
#[inline]
fn cursorbind_previous_window_ptr() -> *mut *mut c_void {
    &raw mut super::retired::reovim_cursorbind_previous_window
}
#[inline]
fn cursorbind_previous_position_ptr() -> *mut Position {
    &raw mut super::retired::reovim_cursorbind_previous_position
}
#[inline]
fn visual_select_ptr() -> *mut bool {
    (&raw mut crate::startup::globals_retired::VIsual_select).cast()
}
#[repr(C)]
pub struct LineOffset {
    pub line: i32,
    pub filler: i32,
    pub height: i32,
}
macro_rules! scroll {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Borrowed editor state and callback reentry obey the corresponding Native contract.
 #[allow(unused_variables)] pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const ScrollHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
unsafe fn backwards(_h: &Host, w: *mut c_void, lp: *mut LineOffset, limit: bool) {
    unsafe {
        if (*lp).filler < plines::reovim_win_get_fill(w, (*lp).line, plines_host()) {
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
            plines::reovim_plines_win_nofill(w, (*lp).line, limit, plines_host())
        };
    }
}
unsafe fn forwards(h: &Host, w: *mut c_void, lp: *mut LineOffset) {
    unsafe {
        if (*lp).filler < plines::reovim_win_get_fill(w, (*lp).line + 1, plines_host()) {
            (*lp).filler += 1;
            (*lp).height = 1;
            return;
        }
        (*lp).line += 1;
        (*lp).filler = 0;
        (*lp).height = if (*lp).line > load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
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
            plines::reovim_plines_win_nofill(w, (*lp).line, true, plines_host())
        };
    }
}
unsafe fn top_offset(h: &Host, w: *mut c_void) -> bool {
    unsafe {
        let so = crate::options::reovim_get_scrolloff_value(w, options_host());
        let top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
        if i64::from((*position(h, w)).line) < i64::from(top) + so
            || crate::upcalls_l4_display::reovim_upcall_l4d_decor_win_lines_concealed(w)
        {
            let mut lo = LineOffset {
                line: (*position(h, w)).line,
                filler: 0,
                height: 0,
            };
            let mut n = load::<i32>(w, crate::value::window::WIN_TOPFILL);
            while i64::from(n) < so {
                backwards(h, w, &mut lo, true);
                if lo.line < load::<i32>(w, crate::value::window::WIN_TOPLINE)
                    || (lo.line == load::<i32>(w, crate::value::window::WIN_TOPLINE)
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
unsafe fn correct_sms(h: &Host, w: *mut c_void) {
    unsafe {
        if load::<i32>(w, super::W_P_SMS) == 0
            || load::<i32>(w, crate::value::window::WIN_WRAP) == 0
            || (*position(h, w)).line != load::<i32>(w, crate::value::window::WIN_TOPLINE)
        {
            return;
        }
        let so = crate::options::reovim_get_scrolloff_value(w, options_host());
        let width1 = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col_off(h, w);
        let width2 = width1 + col_off2(h, w);
        let mut so_cols = if so == 0 {
            0
        } else {
            i64::from(width1) + (so - 1) * i64::from(width2)
        };
        let space = (load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - 1) * width2;
        let size = if so == 0 {
            0
        } else {
            plines::reovim_linetabsize_eol(
                w,
                load(w, crate::value::window::WIN_TOPLINE),
                plines_host(),
            )
        };
        if load::<i32>(w, crate::value::window::WIN_TOPLINE) == 1
            && load::<i32>(w, crate::value::window::WIN_SKIPCOL) == 0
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
        let skip = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
        let overlap = if skip == 0 {
            0
        } else {
            marker(
                h,
                w,
                load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - width2,
            )
        };
        let top = i64::from(skip)
            + if so_cols != 0 {
                so_cols
            } else {
                i64::from(overlap)
            };
        let bot = i64::from(
            skip + width1 + (load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - 1) * width2,
        ) - so_cols;
        validate_vcol(h, w);
        let mut col = load::<i32>(w, crate::cursor::WIN_VIRTCOL);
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
        if col != load::<i32>(w, crate::cursor::WIN_VIRTCOL) {
            *field::<i32>(w, crate::value::window::WIN_CURSWANT) = col;
            let mut scratch =
                core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
            let rc = crate::cursor::reovim_coladvance(
                w,
                col,
                scratch.as_mut_ptr().cast(),
                cursor_host(),
            );
            *flags(h, w) &= !(1 | 2 | 8 | 16 | 4);
            if rc == 0
                && load::<i32>(w, crate::value::window::WIN_SKIPCOL) > 0
                && (*position(h, w)).line < load::<i32>(buffer(h, w), crate::cursor::BUF_LINES)
            {
                validate_vcol(h, w);
                if load::<i32>(w, crate::cursor::WIN_VIRTCOL)
                    < load::<i32>(w, crate::value::window::WIN_SKIPCOL) + overlap
                {
                    (*position(h, w)).line += 1;
                    (*position(h, w)).col = 0;
                    (*position(h, w)).extra = 0;
                    *field::<i32>(w, crate::value::window::WIN_CURSWANT) = 0;
                    *flags(h, w) &= !4;
                }
            }
        }
    }
}
// Mirrors the Native position plus four independent output pointers.
#[allow(clippy::too_many_arguments)]
unsafe fn screen_position(
    h: &Host,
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
        if n >= load::<i32>(w, crate::value::window::WIN_TOPLINE)
            && n <= load::<i32>(w, crate::value::window::WIN_BOTLINE)
        {
            folded = crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                &mut n,
                ptr::null_mut(),
            );
            row = plines::reovim_plines_m_win(
                w,
                load(w, crate::value::window::WIN_TOPLINE),
                n - 1,
                i32::MAX,
                plines_host(),
            );
            row -= adjust_plines(h, w);
            row += if n == load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                load(w, crate::value::window::WIN_TOPFILL)
            } else {
                plines::reovim_win_get_fill(w, n, plines_host())
            };
            visible = true;
        } else if local && n >= load::<i32>(w, crate::value::window::WIN_TOPLINE) {
            row = load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - 1;
        }
        if (local || visible) && n > 0 && n <= load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
            let coloff = col_off(h, w);
            let rowbase = if local {
                0
            } else {
                load::<i32>(w, crate::value::window::WIN_ROW)
                    + load::<i32>(w, crate::value::window::WIN_ROW_OFFSET)
            };
            let colbase = if local {
                0
            } else {
                load::<i32>(w, crate::value::window::WIN_COL)
                    + load::<i32>(w, crate::value::window::WIN_COL_OFFSET)
            };
            if folded {
                row += rowbase + 1;
                off = colbase + 1 + coloff;
            } else {
                plines::reovim_getvcol(w, pos, &mut scol, &mut ccol, &mut ecol, plines_host());
                let mut col = scol + coloff;
                let width =
                    load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - coloff + col_off2(h, w);
                if load::<i32>(w, crate::value::window::WIN_WRAP) != 0
                    && col >= load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH)
                    && width > 0
                {
                    let ro = if visible {
                        (col - load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH)) / width + 1
                    } else {
                        0
                    };
                    col -= ro * width;
                    row += ro;
                }
                col -= load::<i32>(w, crate::value::window::WIN_LEFTCOL);
                if col >= 0
                    && col < load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH)
                    && row >= 0
                    && row < load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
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
                            load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) + 1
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
unsafe fn virtual_column(_s: &ScrollHost, w: *mut c_void, n: i32, col: i32) -> i32 {
    unsafe {
        let h = &*viewport_host();
        let offset =
            crate::cursor::mouse::reovim_vcol2col(w, n, col - 1, ptr::null_mut(), mouse_host());
        let line = crate::storage::memline::reovim_ml_get_buf(buffer(h, w), n, memline_host());
        let mut p = line.add(offset as usize);
        if *p == 0 {
            if p == line {
                return 0;
            }
            p = p.sub(
                crate::value::mbyte::reovim_utf_head_off(line, p.sub(1), mbyte_host()) as usize + 1,
            );
        }
        p.offset_from(line) as i32 + 1
    }
}
scroll!(reovim_topline_back,(w:*mut c_void,lp:*mut LineOffset)->(),s,{backwards(&*viewport_host(),w,lp,true)});
scroll!(reovim_topline_back_winheight,(w:*mut c_void,lp:*mut LineOffset,limit:i32)->(),s,{backwards(&*viewport_host(),w,lp,limit!=0)});
scroll!(reovim_botline_forw,(w:*mut c_void,lp:*mut LineOffset)->(),s,{forwards(&*viewport_host(),w,lp)});
scroll!(reovim_check_top_offset,(w:*mut c_void)->bool,s,{top_offset(&*viewport_host(),w)});
scroll!(reovim_cursor_correct_sms,(w:*mut c_void)->(),s,{correct_sms(&*viewport_host(),w)});
scroll!(reovim_textpos2screenpos,(w:*mut c_void,p:*mut Position,row:*mut i32,start:*mut i32,col:*mut i32,end:*mut i32,local:bool)->(),s,{screen_position(&*viewport_host(),w,p,row,start,col,end,local)});
scroll!(reovim_virtcol2col,(w:*mut c_void,n:i32,col:i32)->i32,s,{virtual_column(s,w,n,col)});
scroll!(reovim_f_virtcol2col,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
 let h=&*viewport_host();let wh=&*windows_host();(*ret).data.number = -1;
 for i in 0..3{if crate::value::expression::reovim_tv_check_for_number_arg(expression_host(),args,i)==0{return;}}
 let w=crate::value::window::reovim_find_win_by_nr_or_id(args,wh);if w.is_null(){return;}
 let mut error=false;let n=crate::value::reovim_tv_get_number_chk(wh.values(),args.add(1),&mut error)as i32;if error||n<0||n>load::<i32>(buffer(h,w),crate::cursor::BUF_LINES){return;}
 let col=crate::value::reovim_tv_get_number_chk(wh.values(),args.add(2),&mut error)as i32;if error||col<0{return;}(*ret).data.number=i64::from(virtual_column(s,w,n,col));
});
scroll!(reovim_f_screenpos,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
 let h=&*viewport_host();let wh=&*windows_host();crate::value::reovim_tv_dict_alloc_ret(wh.values(),ret);let dict=(*ret).data.dict;let w=crate::value::window::reovim_find_win_by_nr_or_id(args,wh);if w.is_null(){return;}
 let mut p=Position{line:crate::value::reovim_tv_get_number_chk(wh.values(),args.add(1),ptr::null_mut())as i32,col:crate::value::reovim_tv_get_number_chk(wh.values(),args.add(2),ptr::null_mut())as i32-1,extra:0};
 if p.line>load::<i32>(buffer(h,w),crate::cursor::BUF_LINES){(crate::value::typval_retired::reovim_value_number_error)(invalid_line_error_ptr(),i64::from(p.line));return;}p.col=p.col.max(0);
 let(mut row,mut start,mut col,mut end)=(0,0,0,0);screen_position(h,w,&mut p,&mut row,&mut start,&mut col,&mut end,false);
 for (key,n)in[(c"row",row),(c"col",start),(c"curscol",col),(c"endcol",end)]{crate::value::reovim_tv_dict_add_nr(wh.values(),dict,key.as_ptr().cast(),key.to_bytes().len(),i64::from(n));}
});
#[inline(never)]
unsafe fn advance(_h: &Host, w: *mut c_void, col: i32) -> i32 {
    unsafe {
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        crate::cursor::reovim_coladvance(w, col, scratch.as_mut_ptr().cast(), cursor_host())
    }
}
unsafe fn correct(_s: &ScrollHost, w: *mut c_void) {
    unsafe {
        let h = &*viewport_host();
        let (mut above_wanted, mut below_wanted) = (
            crate::options::reovim_get_scrolloff_value(w, options_host()),
            crate::options::reovim_get_scrolloff_value(w, options_host()),
        );
        if *mouse_dragging_ptr() > 0 {
            above_wanted = i64::from(*mouse_dragging_ptr() - 1);
            below_wanted = above_wanted;
        }
        if load::<i32>(w, crate::value::window::WIN_TOPLINE) == 1 {
            above_wanted = 0;
            below_wanted = below_wanted.min(i64::from(
                load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) / 2,
            ));
        }
        reovim_validate_botline_win(w, h);
        if load::<i32>(w, crate::value::window::WIN_BOTLINE)
            == load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) + 1
            && *mouse_dragging_ptr() == 0
        {
            below_wanted = 0;
            above_wanted = above_wanted.min(i64::from(
                (load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - 1) / 2,
            ));
        }
        let cln = (*position(h, w)).line;
        if i64::from(cln)
            >= i64::from(load::<i32>(w, crate::value::window::WIN_TOPLINE)) + above_wanted
            && i64::from(cln)
                < i64::from(load::<i32>(w, crate::value::window::WIN_BOTLINE)) - below_wanted
            && !crate::upcalls_l4_display::reovim_upcall_l4d_decor_win_lines_concealed(w)
        {
            return;
        }
        if load::<i32>(w, super::W_P_SMS) != 0
            && load::<i32>(w, crate::value::window::WIN_WRAP) == 0
            && load::<i32>(w, super::W_CLINE_HEIGHT)
                == load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
        {
            reset_skip(h, w);
            return;
        }
        let (mut top, mut bot) = (
            load::<i32>(w, crate::value::window::WIN_TOPLINE),
            load::<i32>(w, crate::value::window::WIN_BOTLINE) - 1,
        );
        let (mut above, mut below) = (
            load::<i32>(w, crate::value::window::WIN_TOPFILL),
            load::<i32>(w, super::W_FILLER_ROWS),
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
                    plines_host(),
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
                above += plines::reovim_plines_win_nofill(w, top, true, plines_host());
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    top,
                    ptr::null_mut(),
                    &mut top,
                );
                if top < bot {
                    above += plines::reovim_win_get_fill(w, top + 1, plines_host());
                }
                top += 1;
            }
        }
        if top == bot || bot == 0 {
            (*position(h, w)).line = top;
        } else if top > bot {
            (*position(h, w)).line = bot;
        } else {
            if cln < top && load::<i32>(w, crate::value::window::WIN_TOPLINE) > 1 {
                (*position(h, w)).line = top;
                *flags(h, w) &= !(1 | 2 | 8 | 16);
            }
            if cln > bot
                && load::<i32>(w, crate::value::window::WIN_BOTLINE)
                    <= load::<i32>(buffer(h, w), crate::cursor::BUF_LINES)
            {
                (*position(h, w)).line = bot;
                *flags(h, w) &= !(1 | 2 | 8 | 16);
            }
        }
        check_moved(h, w);
        *flags(h, w) |= 128;
        *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
    }
}
unsafe fn down(_s: &ScrollHost, w: *mut c_void, count: i32, byfold: bool) -> bool {
    unsafe {
        let h = &*viewport_host();
        let mut done = 0;
        let (mut width1, mut width2) = (0, 0);
        let sms = load::<i32>(w, crate::value::window::WIN_WRAP) != 0
            && load::<i32>(w, super::W_P_SMS) != 0;
        if sms {
            width1 = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col_off(h, w);
            width2 = width1 + col_off2(h, w);
        }
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            load(w, crate::value::window::WIN_TOPLINE),
            field(w, crate::value::window::WIN_TOPLINE),
            ptr::null_mut(),
        );
        reovim_validate_cursor(w, h);
        let mut todo = count;
        while todo > 0 {
            let top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
            let fill = load::<i32>(w, crate::value::window::WIN_TOPFILL);
            let can_fill = fill < load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - 1
                && fill < plines::reovim_win_get_fill(w, top, plines_host());
            if top == 1
                && !can_fill
                && (!sms || load::<i32>(w, crate::value::window::WIN_SKIPCOL) < width1)
            {
                break;
            }
            if sms && load::<i32>(w, crate::value::window::WIN_SKIPCOL) >= width1 {
                let amount = if load::<i32>(w, crate::value::window::WIN_SKIPCOL) >= width1 + width2
                {
                    width2
                } else {
                    width1
                };
                *field::<i32>(w, crate::value::window::WIN_SKIPCOL) -= amount;
                redraw(h, w, 40);
                done += 1;
            } else if can_fill {
                *field::<i32>(w, crate::value::window::WIN_TOPFILL) += 1;
                done += 1;
            } else {
                *field::<i32>(w, crate::value::window::WIN_TOPLINE) -= 1;
                *field::<i32>(w, crate::value::window::WIN_SKIPCOL) = 0;
                *field::<i32>(w, crate::value::window::WIN_TOPFILL) = 0;
                let mut first = 0;
                if crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    load(w, crate::value::window::WIN_TOPLINE),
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
                        todo -= load::<i32>(w, crate::value::window::WIN_TOPLINE) - first - 1;
                    }
                    *field::<i32>(w, crate::value::window::WIN_BOTLINE) -=
                        load::<i32>(w, crate::value::window::WIN_TOPLINE) - first;
                    *field::<i32>(w, crate::value::window::WIN_TOPLINE) = first;
                } else if crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    load::<i32>(w, crate::value::window::WIN_TOPLINE) - 1,
                    false,
                ) {
                    todo += 1;
                } else if sms {
                    let mut size = plines::reovim_linetabsize_eol(
                        w,
                        load(w, crate::value::window::WIN_TOPLINE),
                        plines_host(),
                    );
                    if size > width1 {
                        *field::<i32>(w, crate::value::window::WIN_SKIPCOL) = width1;
                        size -= width1;
                        redraw(h, w, 40);
                    }
                    while size > width2 {
                        *field::<i32>(w, crate::value::window::WIN_SKIPCOL) += width2;
                        size -= width2;
                    }
                    done += 1;
                } else {
                    done += plines::reovim_plines_win_nofill(
                        w,
                        load(w, crate::value::window::WIN_TOPLINE),
                        true,
                        plines_host(),
                    );
                }
            }
            *field::<i32>(w, crate::value::window::WIN_BOTLINE) -= 1;
            *flags(h, w) &= !(32 | 64);
            todo -= 1;
        }
        while load::<i32>(w, crate::value::window::WIN_TOPLINE) > 1
            && crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                w,
                load::<i32>(w, crate::value::window::WIN_TOPLINE) - 2,
                false,
            )
        {
            *field::<i32>(w, crate::value::window::WIN_TOPLINE) -= 1;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                load(w, crate::value::window::WIN_TOPLINE),
                field(w, crate::value::window::WIN_TOPLINE),
                ptr::null_mut(),
            );
        }
        *field::<i32>(w, crate::value::window::WIN_WROW) += done;
        *field::<i32>(w, super::W_CLINE_ROW) += done;
        if (*position(h, w)).line == load::<i32>(w, crate::value::window::WIN_TOPLINE) {
            *field::<i32>(w, super::W_CLINE_ROW) = 0;
        }
        reovim_check_topfill(w, true, h);
        let mut row = load::<i32>(w, crate::value::window::WIN_WROW);
        if load::<i32>(w, crate::value::window::WIN_WRAP) != 0
            && load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) != 0
        {
            validate_vcol(h, w);
            validate_height(h, w);
            row += load::<i32>(w, super::W_CLINE_HEIGHT)
                - 1
                - load::<i32>(w, crate::cursor::WIN_VIRTCOL)
                    / load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH);
        }
        let mut moved = false;
        while row >= load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
            && (*position(h, w)).line > 1
        {
            let mut first = 0;
            let n = (*position(h, w)).line;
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
                (*position(h, w)).line = (first - 1).max(1);
            } else {
                row -= plines::reovim_plines_win(w, n, true, plines_host());
                (*position(h, w)).line -= 1;
            }
            *flags(h, w) &= !(1 | 2 | 8 | 16 | 4);
            moved = true;
        }
        if moved {
            super::retired::foldAdjustCursor(w);
            advance(h, w, load(w, crate::value::window::WIN_CURSWANT));
        }
        (*position(h, w)).line = (*position(h, w))
            .line
            .max(load(w, crate::value::window::WIN_TOPLINE));
        moved
    }
}
unsafe fn up(_s: &ScrollHost, w: *mut c_void, count: i32, byfold: bool) -> bool {
    unsafe {
        let h = &*viewport_host();
        let old_top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
        let old_bot = load::<i32>(w, crate::value::window::WIN_BOTLINE);
        let sms = load::<i32>(w, crate::value::window::WIN_WRAP) != 0
            && load::<i32>(w, super::W_P_SMS) != 0;
        if sms
            || (byfold && crate::upcalls_l4_display::reovim_upcall_l4d_decor_win_lines_concealed(w))
            || plines::reovim_win_may_fill(w, plines_host())
        {
            let width1 = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col_off(h, w);
            let width2 = width1 + col_off2(h, w);
            let mut size = 0;
            let previous = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
            if sms {
                size = plines::reovim_linetabsize_eol(
                    w,
                    load(w, crate::value::window::WIN_TOPLINE),
                    plines_host(),
                );
            }
            let mut todo = count;
            while todo > 0 {
                todo += i32::from(
                    crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        w,
                        load::<i32>(w, crate::value::window::WIN_TOPLINE) - 1,
                        false,
                    ),
                );
                if load::<i32>(w, crate::value::window::WIN_TOPFILL) > 0 {
                    *field::<i32>(w, crate::value::window::WIN_TOPFILL) -= 1;
                } else {
                    let mut n = load::<i32>(w, crate::value::window::WIN_TOPLINE);
                    if byfold {
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            n,
                            ptr::null_mut(),
                            &mut n,
                        );
                    }
                    if n == load::<i32>(w, crate::value::window::WIN_TOPLINE) && sms {
                        let add = if load::<i32>(w, crate::value::window::WIN_SKIPCOL) > 0 {
                            width2
                        } else {
                            width1
                        };
                        *field::<i32>(w, crate::value::window::WIN_SKIPCOL) += add;
                        if load::<i32>(w, crate::value::window::WIN_SKIPCOL) >= size {
                            if n == load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
                                *field::<i32>(w, crate::value::window::WIN_SKIPCOL) -= add;
                                break;
                            }
                            n += 1;
                        }
                    } else {
                        if n >= load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
                            break;
                        }
                        n += 1;
                    }
                    if n > load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                        *field::<i32>(w, crate::value::window::WIN_BOTLINE) +=
                            n - load::<i32>(w, crate::value::window::WIN_TOPLINE);
                        *field::<i32>(w, crate::value::window::WIN_TOPLINE) = n;
                        *field::<i32>(w, crate::value::window::WIN_TOPFILL) =
                            plines::reovim_win_get_fill(w, n, plines_host());
                        *field::<i32>(w, crate::value::window::WIN_SKIPCOL) = 0;
                        if todo > 1 && sms {
                            size = plines::reovim_linetabsize_eol(
                                w,
                                load(w, crate::value::window::WIN_TOPLINE),
                                plines_host(),
                            );
                        }
                    }
                }
                todo -= 1;
            }
            if previous > 0 || load::<i32>(w, crate::value::window::WIN_SKIPCOL) > 0 {
                redraw(h, w, 40);
            }
        } else {
            *field::<i32>(w, crate::value::window::WIN_TOPLINE) += count;
            *field::<i32>(w, crate::value::window::WIN_BOTLINE) += count;
        }
        let length = load::<i32>(buffer(h, w), crate::cursor::BUF_LINES);
        *field::<i32>(w, crate::value::window::WIN_TOPLINE) =
            load::<i32>(w, crate::value::window::WIN_TOPLINE).min(length);
        *field::<i32>(w, crate::value::window::WIN_BOTLINE) =
            load::<i32>(w, crate::value::window::WIN_BOTLINE).min(length + 1);
        reovim_check_topfill(w, false, h);
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            load(w, crate::value::window::WIN_TOPLINE),
            field(w, crate::value::window::WIN_TOPLINE),
            ptr::null_mut(),
        );
        *flags(h, w) &= !(1 | 16 | 32);
        if (*position(h, w)).line < load::<i32>(w, crate::value::window::WIN_TOPLINE) {
            (*position(h, w)).line = load(w, crate::value::window::WIN_TOPLINE);
            *flags(h, w) &= !(1 | 2 | 8 | 16 | 4);
            advance(h, w, load(w, crate::value::window::WIN_CURSWANT));
        }
        old_top != load::<i32>(w, crate::value::window::WIN_TOPLINE)
            || old_bot != load::<i32>(w, crate::value::window::WIN_BOTLINE)
    }
}
scroll!(reovim_cursor_correct,(w:*mut c_void)->(),s,{correct(s,w)});
scroll!(reovim_scrolldown,(w:*mut c_void,count:i32,byfold:i32)->bool,s,{down(s,w,count,byfold!=0)});
scroll!(reovim_scrollup,(w:*mut c_void,count:i32,byfold:bool)->bool,s,{up(s,w,count,byfold)});
unsafe fn down_clamp(_s: &ScrollHost) {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let current = || *wh.current_win();
        let fill = load::<i32>(current(), crate::value::window::WIN_TOPFILL)
            < plines::reovim_win_get_fill(
                current(),
                load(current(), crate::value::window::WIN_TOPLINE),
                plines_host(),
            );
        if load::<i32>(current(), crate::value::window::WIN_TOPLINE) <= 1 && !fill {
            return;
        }
        reovim_validate_cursor(current(), h);
        let mut row = load::<i32>(current(), crate::value::window::WIN_WROW);
        row += if fill {
            1
        } else {
            plines::reovim_plines_win_nofill(
                current(),
                load::<i32>(current(), crate::value::window::WIN_TOPLINE) - 1,
                true,
                plines_host(),
            )
        };
        if load::<i32>(current(), crate::value::window::WIN_WRAP) != 0
            && load::<i32>(current(), crate::value::window::WIN_VIEW_WIDTH) != 0
        {
            validate_height(h, current());
            validate_vcol(h, current());
            row += load::<i32>(current(), super::W_CLINE_HEIGHT)
                - 1
                - load::<i32>(current(), crate::cursor::WIN_VIRTCOL)
                    / load::<i32>(current(), crate::value::window::WIN_VIEW_WIDTH);
        }
        if i64::from(row)
            < i64::from(load::<i32>(
                current(),
                crate::value::window::WIN_VIEW_HEIGHT,
            )) - crate::options::reovim_get_scrolloff_value(current(), options_host())
        {
            if fill {
                *field::<i32>(current(), crate::value::window::WIN_TOPFILL) += 1;
                reovim_check_topfill(current(), true, h);
            } else {
                *field::<i32>(current(), crate::value::window::WIN_TOPLINE) -= 1;
                *field::<i32>(current(), crate::value::window::WIN_TOPFILL) = 0;
            }
            crate::value::window::eval_retired::reovim_window_folding(
                current(),
                load(current(), crate::value::window::WIN_TOPLINE),
                field(current(), crate::value::window::WIN_TOPLINE),
                ptr::null_mut(),
            );
            *field::<i32>(current(), crate::value::window::WIN_BOTLINE) -= 1;
            *flags(h, current()) &= !(1 | 16 | 32);
        }
    }
}
unsafe fn up_clamp(_s: &ScrollHost) {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let current = || *wh.current_win();
        if load::<i32>(current(), crate::value::window::WIN_TOPLINE)
            == load::<i32>(*wh.current_buf(), crate::cursor::BUF_LINES)
            && load::<i32>(current(), crate::value::window::WIN_TOPFILL) == 0
        {
            return;
        }
        reovim_validate_cursor(current(), h);
        let mut row = load::<i32>(current(), crate::value::window::WIN_WROW)
            - plines::reovim_plines_win_nofill(
                current(),
                load(current(), crate::value::window::WIN_TOPLINE),
                true,
                plines_host(),
            )
            - load::<i32>(current(), crate::value::window::WIN_TOPFILL);
        if load::<i32>(current(), crate::value::window::WIN_WRAP) != 0
            && load::<i32>(current(), crate::value::window::WIN_VIEW_WIDTH) != 0
        {
            validate_vcol(h, current());
            row -= load::<i32>(current(), crate::cursor::WIN_VIRTCOL)
                / load::<i32>(current(), crate::value::window::WIN_VIEW_WIDTH);
        }
        if i64::from(row) >= crate::options::reovim_get_scrolloff_value(current(), options_host()) {
            if load::<i32>(current(), crate::value::window::WIN_TOPFILL) > 0 {
                *field::<i32>(current(), crate::value::window::WIN_TOPFILL) -= 1;
            } else {
                crate::value::window::eval_retired::reovim_window_folding(
                    current(),
                    load(current(), crate::value::window::WIN_TOPLINE),
                    ptr::null_mut(),
                    field(current(), crate::value::window::WIN_TOPLINE),
                );
                *field::<i32>(current(), crate::value::window::WIN_TOPLINE) += 1;
            }
            *field::<i32>(current(), crate::value::window::WIN_BOTLINE) += 1;
            *flags(h, current()) &= !(1 | 16 | 32);
        }
    }
}
unsafe fn cursor_bind(s: &ScrollHost) {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let current = || *wh.current_win();
        let p = *position(h, current());
        let old = *cursorbind_previous_position_ptr();
        if current() == *cursorbind_previous_window_ptr()
            && p.line == old.line
            && p.col == old.col
            && p.extra == old.extra
        {
            return;
        }
        *cursorbind_previous_window_ptr() = current();
        *cursorbind_previous_position_ptr() = p;
        let want = load::<i32>(current(), crate::value::window::WIN_CURSWANT);
        let set_want = load::<bool>(current(), crate::value::window::WIN_SET_CURSWANT);
        let old_window = current();
        let old_buffer = *wh.current_buf();
        let old_select = *visual_select_ptr();
        let old_active = *wh.visual_active();
        *visual_select_ptr() = false;
        *wh.visual_active() = false;
        let mut w = *wh.first_win();
        while !w.is_null() {
            *wh.current_win() = w;
            *wh.current_buf() = buffer(h, current());
            if current() != old_window
                && load::<i32>(current(), crate::value::window::WIN_CURSORBIND) != 0
            {
                (*position(h, current())).line =
                    if load::<i32>(current(), crate::value::window::WIN_DIFF) != 0 {
                        super::retired::diff_get_corresponding_line(old_buffer, p.line)
                    } else {
                        p.line
                    };
                (*position(h, current())).col = p.col;
                (*position(h, current())).extra = p.extra;
                *field::<i32>(current(), crate::value::window::WIN_CURSWANT) = want;
                *field::<bool>(current(), crate::value::window::WIN_SET_CURSWANT) = set_want;
                let restart = *wh.restart_edit();
                *wh.restart_edit() = 1;
                crate::cursor::reovim_check_cursor(current(), cursor_host());
                if load::<i32>(current(), crate::value::window::WIN_SCROLLBIND) == 0 {
                    reovim_validate_cursor(current(), h);
                }
                *wh.restart_edit() = restart;
                crate::value::marks::reovim_mark_mb_adjustpos(
                    *wh.current_buf(),
                    position(h, current()),
                    (&raw const crate::value::marks::retired::reovim_mark_host),
                );
                redraw(h, current(), 10);
                if load::<i32>(current(), crate::value::window::WIN_SCROLLBIND) == 0 {
                    update_top(s, current());
                }
                *field::<bool>(current(), crate::value::window::WIN_REDR_STATUS) = true;
            }
            w = load(w, crate::value::window::WIN_NEXT);
        }
        *visual_select_ptr() = old_select;
        *wh.visual_active() = old_active;
        *wh.current_win() = old_window;
        *wh.current_buf() = old_buffer;
    }
}
scroll!(reovim_scrolldown_clamp,()->(),s,{down_clamp(s)});
scroll!(reovim_scrollup_clamp,()->(),s,{up_clamp(s)});
scroll!(reovim_do_check_cursorbind,()->(),s,{cursor_bind(s)});
unsafe fn scroll_redraw(s: &ScrollHost, forward: bool, count: i32) {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let current = || *wh.current_win();
        let top = load::<i32>(current(), crate::value::window::WIN_TOPLINE);
        let skip = load::<i32>(current(), crate::value::window::WIN_SKIPCOL);
        let fill = load::<i32>(current(), crate::value::window::WIN_TOPFILL);
        let line = (*position(h, current())).line;
        let moved = if forward {
            up(s, current(), count, true)
        } else {
            down(s, current(), count, true)
        };
        if crate::options::reovim_get_scrolloff_value(current(), options_host()) > 0 {
            correct(s, current());
            check_moved(h, current());
            *flags(h, current()) |= 128;
            while load::<i32>(current(), crate::value::window::WIN_TOPLINE) == top
                && load::<i32>(current(), crate::value::window::WIN_SKIPCOL) == skip
                && load::<i32>(current(), crate::value::window::WIN_TOPFILL) == fill
            {
                if forward {
                    if (*position(h, current())).line > line
                        || crate::input::edit::motion::reovim_cursor_down(1, false, motion_host())
                            == 0
                    {
                        break;
                    }
                } else if (*position(h, current())).line < line
                    || top == 1
                    || crate::input::edit::motion::reovim_cursor_up(1, false, motion_host()) == 0
                {
                    break;
                }
                check_moved(h, current());
                *flags(h, current()) |= 128;
            }
        }
        if moved {
            *field::<bool>(current(), super::W_VIEWPORT_INVALID) = true;
        }
        correct_sms(h, current());
        if (*position(h, current())).line != line {
            advance(
                h,
                current(),
                load(current(), crate::value::window::WIN_CURSWANT),
            );
        }
        redraw(h, current(), 10);
    }
}
unsafe fn overlap(_s: &ScrollHost, dir: i32) -> i32 {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let current = || *wh.current_win();
        let minimum = load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT) - 2;
        reovim_validate_botline_win(current(), h);
        if (dir == -1 && load::<i32>(current(), crate::value::window::WIN_TOPLINE) == 1)
            || (dir == 1
                && load::<i32>(current(), crate::value::window::WIN_BOTLINE)
                    > load::<i32>(*wh.current_buf(), crate::cursor::BUF_LINES))
        {
            return minimum + 2;
        }
        let mut lo = LineOffset {
            line: if dir == 1 {
                load(current(), crate::value::window::WIN_BOTLINE)
            } else {
                load::<i32>(current(), crate::value::window::WIN_TOPLINE) - 1
            },
            filler: 0,
            height: 0,
        };
        lo.filler =
            plines::reovim_win_get_fill(current(), lo.line + i32::from(dir == -1), plines_host())
                - if dir == 1 {
                    load::<i32>(current(), super::W_FILLER_ROWS)
                } else {
                    load::<i32>(current(), crate::value::window::WIN_TOPFILL)
                };
        lo.height = if lo.filler > 0 {
            1
        } else {
            plines::reovim_plines_win_nofill(current(), lo.line, true, plines_host())
        };
        let h1 = lo.height;
        if h1 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(h, current(), &mut lo, true);
        } else {
            forwards(h, current(), &mut lo);
        }
        let h2 = lo.height;
        if h2 == i32::MAX || h2 + h1 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(h, current(), &mut lo, true);
        } else {
            forwards(h, current(), &mut lo);
        }
        let h3 = lo.height;
        if h3 == i32::MAX || h3 + h2 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(h, current(), &mut lo, true);
        } else {
            forwards(h, current(), &mut lo);
        }
        let h4 = lo.height;
        if h4 == i32::MAX || h4 + h3 + h2 > minimum || h3 + h2 + h1 > minimum {
            minimum + 1
        } else {
            minimum
        }
    }
}
unsafe fn smooth(s: &ScrollHost, dir: i32, mut count: i32, curscount: *mut i32) -> bool {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let current = || *wh.current_win();
        let sms = load::<i32>(current(), super::W_P_SMS);
        let skip = load::<i32>(current(), crate::value::window::WIN_SKIPCOL);
        let top = load::<i32>(current(), crate::value::window::WIN_TOPLINE);
        let fill = load::<i32>(current(), crate::value::window::WIN_TOPFILL);
        *field::<i32>(current(), super::W_P_SMS) = 1;
        scroll_redraw(s, dir == 1, count);
        if sms == 0 && load::<i32>(current(), crate::value::window::WIN_SKIPCOL) > 0 {
            let mut fixdir = dir;
            if i64::from(load::<i32>(current(), crate::value::window::WIN_TOPLINE) - top).abs()
                > i64::from(dir == -1)
            {
                fixdir = -dir;
            }
            let width1 = load::<i32>(current(), crate::value::window::WIN_VIEW_WIDTH)
                - col_off(h, current());
            let width2 = width1 + col_off2(h, current());
            count = 1
                + (load::<i32>(current(), crate::value::window::WIN_SKIPCOL) - width1 - 1) / width2;
            if fixdir == 1 {
                count = 1
                    + (plines::reovim_linetabsize_eol(
                        current(),
                        load(current(), crate::value::window::WIN_TOPLINE),
                        plines_host(),
                    ) - load::<i32>(current(), crate::value::window::WIN_SKIPCOL)
                        - width1
                        + width2
                        - 1)
                        / width2;
            }
            scroll_redraw(s, fixdir == 1, count);
            *curscount += count * if fixdir == dir { 1 } else { -1 };
        }
        *field::<i32>(current(), super::W_P_SMS) = sms;
        load::<i32>(current(), crate::value::window::WIN_TOPLINE) != top
            || load::<i32>(current(), crate::value::window::WIN_TOPFILL) != fill
            || load::<i32>(current(), crate::value::window::WIN_SKIPCOL) != skip
    }
}
scroll!(reovim_scroll_redraw,(direction:i32,count:i32)->(),s,{scroll_redraw(s,direction!=0,count)});
scroll!(reovim_get_scroll_overlap,(direction:i32)->i32,s,{overlap(s,direction)});
scroll!(reovim_scroll_with_sms,(direction:i32,count:i32,curscount:*mut i32)->bool,s,{smooth(s,direction,count,curscount)});
unsafe fn halfway(_s: &ScrollHost, w: *mut c_void, atend: bool, prefer_above: bool) {
    unsafe {
        let h = &*viewport_host();
        let old_top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
        let mut lo = LineOffset {
            line: (*position(h, w)).line,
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
        let mut used = plines::reovim_plines_win_nofill(w, lo.line, true, plines_host());
        let mut top = lo.line;
        let mut skip = 0;
        let sms = load::<i32>(w, crate::value::window::WIN_WRAP) != 0
            && load::<i32>(w, super::W_P_SMS) != 0;
        let mut want = 0;
        if sms {
            if atend {
                want = (load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - used) / 2;
                used = 0;
            } else {
                want = load(w, crate::value::window::WIN_VIEW_HEIGHT);
            }
        }
        let mut fill = 0;
        while top > 1 {
            if sms {
                backwards(h, w, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                used += lo.height;
                if !atend && bo.line < load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
                    forwards(h, w, &mut bo);
                    used += bo.height;
                }
                if used > want {
                    if used - lo.height < want {
                        top = lo.line;
                        fill = lo.filler;
                        skip = reovim_skipcol_from_plines(w, used - want, h);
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
                    if bo.line < load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
                        forwards(h, w, &mut bo);
                        used += bo.height;
                        if used > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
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
                    backwards(h, w, &mut lo, true);
                    if lo.height == i32::MAX {
                        used = i32::MAX;
                    } else {
                        used += lo.height;
                    }
                    if used > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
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
            field(w, crate::value::window::WIN_TOPLINE),
            ptr::null_mut(),
        ) && (load::<i32>(w, crate::value::window::WIN_TOPLINE) != top
            || skip != 0
            || load::<i32>(w, crate::value::window::WIN_SKIPCOL) != 0)
        {
            *field::<i32>(w, crate::value::window::WIN_TOPLINE) = top;
            if skip != 0 {
                *field::<i32>(w, crate::value::window::WIN_SKIPCOL) = skip;
                redraw(h, w, 40);
            } else if sms {
                reset_skip(h, w);
            }
        }
        *field::<i32>(w, crate::value::window::WIN_TOPFILL) = fill;
        if old_top
            > load::<i32>(w, crate::value::window::WIN_TOPLINE)
                + load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
        {
            *field::<bool>(w, W_BOTFILL) = false;
        }
        reovim_check_topfill(w, false, h);
        *flags(h, w) &= !(1 | 16 | 32 | 64);
        *flags(h, w) |= 128;
    }
}
unsafe fn cursor_top(s: &ScrollHost, w: *mut c_void, min_scroll: i32, always: bool) {
    unsafe {
        let h = &*viewport_host();
        let old_top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
        let old_skip = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
        let old_fill = load::<i32>(w, crate::value::window::WIN_TOPFILL);
        let mut off = crate::options::reovim_get_scrolloff_value(w, options_host());
        if *mouse_dragging_ptr() > 0 {
            off = i64::from(*mouse_dragging_ptr() - 1);
        }
        validate_height(h, w);
        let mut scrolled = 0;
        let mut used = load::<i32>(w, super::W_CLINE_HEIGHT);
        if (*position(h, w)).line < load::<i32>(w, crate::value::window::WIN_TOPLINE) {
            scrolled = used;
        }
        let (mut top, mut bot) = (0, 0);
        if crate::value::window::eval_retired::reovim_window_folding(
            w,
            (*position(h, w)).line,
            &mut top,
            &mut bot,
        ) {
            top -= 1;
            bot += 1;
        } else {
            top = (*position(h, w)).line - 1;
            bot = (*position(h, w)).line + 1;
        }
        let mut new_top = top + 1;
        let mut extra = plines::reovim_win_get_fill(w, (*position(h, w)).line, plines_host());
        while top > 0 {
            let n = plines::reovim_plines_win_nofill(w, top, true, plines_host());
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                top,
                &mut top,
                ptr::null_mut(),
            );
            if top < load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                scrolled += n;
            }
            if (new_top >= load::<i32>(w, crate::value::window::WIN_TOPLINE)
                || scrolled > min_scroll)
                && i64::from(extra) >= off
            {
                break;
            }
            used += n;
            if i64::from(extra + n) <= off
                && bot < load::<i32>(buffer(h, w), crate::cursor::BUF_LINES)
            {
                used += plines::reovim_plines_win_full(
                    w,
                    bot,
                    &mut bot,
                    ptr::null_mut(),
                    true,
                    true,
                    plines_host(),
                );
            }
            if used > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
                break;
            }
            extra += n;
            new_top = top;
            top -= 1;
            bot += 1;
        }
        if used > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
            halfway(s, w, false, false);
        } else {
            if new_top < load::<i32>(w, crate::value::window::WIN_TOPLINE) || always {
                *field::<i32>(w, crate::value::window::WIN_TOPLINE) = new_top;
            }
            *field::<i32>(w, crate::value::window::WIN_TOPLINE) =
                load::<i32>(w, crate::value::window::WIN_TOPLINE).min((*position(h, w)).line);
            *field::<i32>(w, crate::value::window::WIN_TOPFILL) = plines::reovim_win_get_fill(
                w,
                load(w, crate::value::window::WIN_TOPLINE),
                plines_host(),
            );
            if load::<i32>(w, crate::value::window::WIN_TOPFILL) > 0 && i64::from(extra) > off {
                *field::<i32>(w, crate::value::window::WIN_TOPFILL) -= extra - off as i32;
                *field::<i32>(w, crate::value::window::WIN_TOPFILL) =
                    load::<i32>(w, crate::value::window::WIN_TOPFILL).max(0);
            }
            reovim_check_topfill(w, false, h);
            if load::<i32>(w, crate::value::window::WIN_TOPLINE) != old_top {
                reset_skip(h, w);
            } else if load::<i32>(w, crate::value::window::WIN_TOPLINE) == (*position(h, w)).line {
                validate_vcol(h, w);
                if load::<i32>(w, crate::value::window::WIN_SKIPCOL)
                    >= load::<i32>(w, crate::cursor::WIN_VIRTCOL)
                {
                    reset_skip(h, w);
                }
            }
            if load::<i32>(w, crate::value::window::WIN_TOPLINE) != old_top
                || load::<i32>(w, crate::value::window::WIN_SKIPCOL) != old_skip
                || load::<i32>(w, crate::value::window::WIN_TOPFILL) != old_fill
            {
                *flags(h, w) &= !(1 | 16 | 32 | 64);
            }
            *flags(h, w) |= 128;
            *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
        }
    }
}
scroll!(reovim_scroll_cursor_top,(w:*mut c_void,min_scroll:i32,always:i32)->(),s,{cursor_top(s,w,min_scroll,always!=0)});
scroll!(reovim_scroll_cursor_halfway,(w:*mut c_void,atend:bool,prefer_above:bool)->(),s,{halfway(s,w,atend,prefer_above)});
unsafe fn page(
    s: &ScrollHost,
    dir: i32,
    mut count: i32,
    half: bool,
    operator: *mut c_void,
    command: *mut c_void,
) -> i32 {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let current = || *wh.current_win();
        let mut moved = false;
        let length = load::<i32>(*wh.current_buf(), crate::cursor::BUF_LINES);
        let old_col = (*position(h, current())).col;
        let old_want = load::<i32>(current(), crate::value::window::WIN_CURSWANT);
        let old_line = (*position(h, current())).line;
        if half {
            if count != 0 {
                *field::<i64>(current(), crate::value::window::WIN_SCROLL) = i64::from(
                    load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT).min(count),
                );
            }
            count = load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT).min(load::<i64>(
                current(),
                crate::value::window::WIN_SCROLL,
            )
                as i32);
            let mut curscount = count;
            if dir == 1
                && (load::<i32>(current(), crate::value::window::WIN_TOPLINE)
                    + load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT)
                    + count
                    > length
                    || crate::upcalls_l4_display::reovim_upcall_l4d_decor_win_lines_concealed(
                        current(),
                    ))
            {
                let mut n = correct_topline(
                    h,
                    current(),
                    load(current(), crate::value::window::WIN_TOPLINE),
                    ptr::null_mut(),
                    false,
                    ptr::null_mut(),
                );
                if n - count < load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT)
                    && load::<i32>(current(), crate::value::window::WIN_TOPLINE) < length
                {
                    n += plines::reovim_plines_m_win(
                        current(),
                        load::<i32>(current(), crate::value::window::WIN_TOPLINE) + 1,
                        length,
                        load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT) + count,
                        plines_host(),
                    );
                }
                if n < load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT) + count {
                    count = n - load::<i32>(current(), crate::value::window::WIN_VIEW_HEIGHT);
                }
            }
            if count > 0 {
                moved = smooth(s, dir, count, &mut curscount);
                (*position(h, current())).line = old_line;
                (*position(h, current())).col = old_col;
                *field::<i32>(current(), crate::value::window::WIN_CURSWANT) = old_want;
            }
            if load::<i32>(current(), crate::value::window::WIN_WRAP) != 0 {
                let _ = super::retired::nv_screengo(operator, dir, curscount, true);
            } else if dir == 1 {
                crate::input::edit::motion::reovim_cursor_down_inner(
                    current(),
                    curscount,
                    true,
                    motion_host(),
                );
            } else {
                crate::input::edit::motion::reovim_cursor_up_inner(
                    current(),
                    curscount,
                    true,
                    motion_host(),
                );
            }
        } else {
            let window = *wh.window_option();
            count *= if *wh.first_win() == *wh.last_win()
                && window > 0
                && window < i64::from(*wh.rows() - 1)
            {
                (window as i32 - 2).max(1)
            } else {
                overlap(s, dir)
            };
            moved = smooth(s, dir, count, &mut count);
            if moved {
                reovim_validate_botline_win(current(), h);
                let n = if dir == 1 {
                    load::<i32>(current(), crate::value::window::WIN_TOPLINE)
                } else {
                    load::<i32>(current(), crate::value::window::WIN_BOTLINE) - 1
                };
                (*position(h, current())).line = n.max(1);
            }
        }
        if crate::options::reovim_get_scrolloff_value(current(), options_host()) > 0 {
            correct(s, current());
        }
        super::retired::foldAdjustCursor(current());
        moved = moved
            || old_col != (*position(h, current())).col
            || old_line != (*position(h, current())).line;
        if !moved {
            crate::input::buffer::retired::beep_flush();
        } else if load::<i32>(current(), super::W_P_SMS) == 0 {
            crate::input::edit::motion::reovim_beginline(2 | 4, motion_host());
        } else if *wh.start_of_line() != 0 {
            super::retired::nv_g_home_m_cmd(command);
        }
        i32::from(moved)
    }
}
scroll!(reovim_pagescroll,(dir:i32,count:i32,half:bool,operator:*mut c_void,command:*mut c_void)->i32,s,{page(s,dir,count,half,operator,command)});
unsafe fn cursor_bot(s: &ScrollHost, w: *mut c_void, min_scroll: i32, set_topbot: bool) {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let old_top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
        let old_skip = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
        let old_fill = load::<i32>(w, crate::value::window::WIN_TOPFILL);
        let old_bot = load::<i32>(w, crate::value::window::WIN_BOTLINE);
        let old_valid = *flags(h, w);
        let old_empty = load::<i32>(w, super::W_EMPTY_ROWS);
        let cln = (*position(h, w)).line;
        let sms = load::<i32>(w, crate::value::window::WIN_WRAP) != 0
            && load::<i32>(w, super::W_P_SMS) != 0;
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
            *field::<i32>(w, crate::value::window::WIN_BOTLINE) = last + 1;
            lo.line = last + 1;
            loop {
                backwards(h, w, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                if used + lo.height > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
                    if sms && used < load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
                        let offset = used + lo.height
                            - load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT);
                        used = load(w, crate::value::window::WIN_VIEW_HEIGHT);
                        *field::<i32>(w, crate::value::window::WIN_TOPFILL) = lo.filler;
                        *field::<i32>(w, crate::value::window::WIN_TOPLINE) = lo.line;
                        *field::<i32>(w, crate::value::window::WIN_SKIPCOL) =
                            reovim_skipcol_from_plines(w, offset, h);
                    }
                    break;
                }
                *field::<i32>(w, crate::value::window::WIN_TOPFILL) = lo.filler;
                *field::<i32>(w, crate::value::window::WIN_TOPLINE) = lo.line;
                used += lo.height;
            }
            empty_rows(h, w, used);
            *flags(h, w) |= 32 | 64;
            if load::<i32>(w, crate::value::window::WIN_TOPLINE) != old_top
                || load::<i32>(w, crate::value::window::WIN_TOPFILL) != old_fill
                || load::<i32>(w, crate::value::window::WIN_SKIPCOL) != old_skip
                || load::<i32>(w, crate::value::window::WIN_SKIPCOL) != 0
            {
                *flags(h, w) &= !(1 | 16);
                if load::<i32>(w, crate::value::window::WIN_SKIPCOL) != old_skip {
                    redraw(h, w, 40);
                } else {
                    reset_skip(h, w);
                }
            }
        } else {
            reovim_validate_botline_win(w, h);
        }
        let mut used = plines::reovim_plines_win_nofill(w, cln, true, plines_host());
        let mut scrolled = 0;
        if cln >= load::<i32>(w, crate::value::window::WIN_BOTLINE) {
            scrolled = used;
            if cln == load::<i32>(w, crate::value::window::WIN_BOTLINE) {
                scrolled -= load::<i32>(w, super::W_EMPTY_ROWS);
            }
            if sms {
                let mut top_rows = plines::reovim_plines_win_nofill(
                    w,
                    load(w, crate::value::window::WIN_TOPLINE),
                    false,
                    plines_host(),
                );
                let width1 = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col_off(h, w);
                if width1 > 0 {
                    let width2 = width1 + col_off2(h, w);
                    let skip = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
                    let skip_rows = if skip > width1 {
                        (skip - width1) / width2 + 1
                    } else {
                        i32::from(skip > 0)
                    };
                    top_rows -= skip_rows;
                    if top_rows > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
                        scrolled +=
                            top_rows - load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT);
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
            (*position(h, w)).line,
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
            load(w, crate::value::window::WIN_BOTLINE),
            plines_host(),
        ) - load::<i32>(w, super::W_FILLER_ROWS);
        let mut extra = 0;
        let so = crate::options::reovim_get_scrolloff_value(w, options_host());
        let wanted = || {
            if *mouse_dragging_ptr() > 0 {
                i64::from(*mouse_dragging_ptr() - 1)
            } else {
                so
            }
        };
        while lo.line > 1 {
            if (((scrolled <= 0 || scrolled >= min_scroll) && i64::from(extra) >= wanted())
                || bo.line + 1 > load::<i32>(buffer(h, w), crate::cursor::BUF_LINES))
                && lo.line <= load::<i32>(w, crate::value::window::WIN_BOTLINE)
                && (lo.line < load::<i32>(w, crate::value::window::WIN_BOTLINE)
                    || lo.filler >= fill_below)
            {
                break;
            }
            let previous = lo.line;
            backwards(h, w, &mut lo, true);
            if lo.height == i32::MAX {
                used = i32::MAX;
            } else {
                used += lo.height;
            }
            if used > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
                break;
            }
            if lo.line >= load::<i32>(w, crate::value::window::WIN_BOTLINE)
                && (lo.line > load::<i32>(w, crate::value::window::WIN_BOTLINE)
                    || lo.filler <= fill_below)
            {
                scrolled += lo.height;
                if lo.line == load::<i32>(w, crate::value::window::WIN_BOTLINE)
                    && previous > load::<i32>(*wh.current_win(), crate::value::window::WIN_BOTLINE)
                {
                    scrolled -= load::<i32>(w, super::W_EMPTY_ROWS);
                }
            }
            if bo.line < load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
                let previous = bo.line;
                forwards(h, w, &mut bo);
                used += bo.height;
                if used > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
                    break;
                }
                if i64::from(extra) < wanted() || scrolled < min_scroll {
                    extra += bo.height;
                    if bo.line >= load::<i32>(w, crate::value::window::WIN_BOTLINE)
                        || (bo.line + 1 == load::<i32>(w, crate::value::window::WIN_BOTLINE)
                            && bo.filler > load::<i32>(w, super::W_FILLER_ROWS))
                    {
                        scrolled += bo.height;
                        if bo.line
                            >= load::<i32>(*wh.current_win(), crate::value::window::WIN_BOTLINE)
                            && previous
                                < load::<i32>(*wh.current_win(), crate::value::window::WIN_BOTLINE)
                        {
                            scrolled -= load::<i32>(w, super::W_EMPTY_ROWS);
                        }
                    }
                }
            }
        }
        let line_count = if scrolled <= 0 {
            0
        } else if used > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) {
            used
        } else {
            let mut count = 0;
            bo.filler = load(w, crate::value::window::WIN_TOPFILL);
            bo.line = load::<i32>(w, crate::value::window::WIN_TOPLINE) - 1;
            let mut n = 0;
            while n < scrolled && bo.line < load::<i32>(w, crate::value::window::WIN_BOTLINE) {
                forwards(h, w, &mut bo);
                n += bo.height;
                count += 1;
            }
            if n < scrolled { 9999 } else { count }
        };
        if line_count >= load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
            && line_count > min_scroll
        {
            halfway(s, w, false, true);
        } else if line_count > 0 {
            up(s, w, if sms { scrolled } else { line_count }, true);
        }
        if load::<i32>(w, crate::value::window::WIN_TOPLINE) == old_top
            && load::<i32>(w, crate::value::window::WIN_SKIPCOL) == old_skip
            && set_topbot
        {
            *field::<i32>(w, crate::value::window::WIN_BOTLINE) = old_bot;
            *field::<i32>(w, super::W_EMPTY_ROWS) = old_empty;
            *flags(h, w) = old_valid;
        }
        *flags(h, w) |= 128;
        *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
        if set_topbot {
            correct_sms(h, w);
        }
    }
}
scroll!(reovim_scroll_cursor_bot,(w:*mut c_void,min_scroll:i32,set_topbot:bool)->(),s,{cursor_bot(s,w,min_scroll,set_topbot)});
unsafe fn update_top(s: &ScrollHost, w: *mut c_void) {
    unsafe {
        let h = &*viewport_host();
        let wh = &*windows_host();
        let mut check_bot = false;
        let local = field::<i64>(w, crate::value::window::WIN_SCROLLOFF);
        let so = if *local >= 0 {
            local
        } else {
            (*options_host()).global_scrolloff().cast_mut()
        };
        let saved = *so;
        if *wh.skip_update_topline() {
            return;
        }
        if (*(&raw mut crate::startup::globals_retired::default_grid)
            .cast::<crate::value::abi_types::ScreenGrid>())
        .chars
        .is_null()
            || load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) == 0
        {
            crate::cursor::reovim_check_cursor_lnum(w, cursor_host());
            *field::<i32>(w, crate::value::window::WIN_TOPLINE) = (*position(h, w)).line;
            *field::<i32>(w, crate::value::window::WIN_BOTLINE) =
                load(w, crate::value::window::WIN_TOPLINE);
            *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
            *field::<i32>(w, crate::value::window::WIN_SCBIND_POS) = 1;
            return;
        }
        check_moved(h, w);
        if *flags(h, w) & 128 != 0 {
            return;
        }
        if *mouse_dragging_ptr() > 0 {
            *so = i64::from(*mouse_dragging_ptr() - 1);
        }
        let old_top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
        let old_fill = load::<i32>(w, crate::value::window::WIN_TOPFILL);
        let b = buffer(h, w);
        if load::<i32>(b, crate::cursor::BUF_LINES) == 1
            && *crate::storage::memline::reovim_ml_get_buf(b, 1, memline_host()) == 0
        {
            if load::<i32>(w, crate::value::window::WIN_TOPLINE) != 1 {
                redraw(h, w, 40);
            }
            *field::<i32>(w, crate::value::window::WIN_TOPLINE) = 1;
            *field::<i32>(w, crate::value::window::WIN_BOTLINE) = 2;
            *field::<i32>(w, crate::value::window::WIN_SKIPCOL) = 0;
            *flags(h, w) |= 32 | 64;
            *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
            *field::<i32>(w, crate::value::window::WIN_SCBIND_POS) = 1;
        } else {
            let mut check_top = false;
            if load::<i32>(w, crate::value::window::WIN_TOPLINE) > 1
                || load::<i32>(w, crate::value::window::WIN_SKIPCOL) > 0
            {
                if (*position(h, w)).line < load::<i32>(w, crate::value::window::WIN_TOPLINE)
                    || top_offset(h, w)
                {
                    check_top = true;
                } else if load::<i32>(w, crate::value::window::WIN_SKIPCOL) > 0
                    && (*position(h, w)).line == load::<i32>(w, crate::value::window::WIN_TOPLINE)
                {
                    let mut col = 0;
                    plines::reovim_getvvcol(
                        w,
                        position(h, w),
                        &mut col,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        plines_host(),
                    );
                    let overlap = marker(h, w, -1);
                    if load::<i32>(w, crate::value::window::WIN_SKIPCOL) + overlap > col {
                        check_top = true;
                    }
                }
            }
            if !check_top
                && load::<i32>(w, crate::value::window::WIN_TOPFILL)
                    > plines::reovim_win_get_fill(
                        w,
                        load(w, crate::value::window::WIN_TOPLINE),
                        plines_host(),
                    )
            {
                check_top = true;
            }
            if check_top {
                let half = (load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) / 2 - 1).max(2);
                let mut n = 0i64;
                if crate::upcalls_l4_display::reovim_upcall_l4d_decor_win_lines_concealed(w) {
                    let mut line = (*position(h, w)).line;
                    while i64::from(line)
                        < i64::from(load::<i32>(w, crate::value::window::WIN_TOPLINE)) + *so
                    {
                        if line >= load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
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
                    n = i64::from(load::<i32>(w, crate::value::window::WIN_TOPLINE)) + *so
                        - i64::from((*position(h, w)).line);
                }
                if n >= i64::from(half) {
                    halfway(s, w, false, false);
                } else {
                    cursor_top(s, w, reovim_scrolljump_value(w, h), false);
                    check_bot = true;
                }
            } else {
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    load(w, crate::value::window::WIN_TOPLINE),
                    field(w, crate::value::window::WIN_TOPLINE),
                    ptr::null_mut(),
                );
                check_bot = true;
            }
        }
        if check_bot {
            if *flags(h, w) & 64 == 0 {
                reovim_validate_botline_win(w, h);
            }
            if load::<i32>(w, crate::value::window::WIN_BOTLINE)
                <= load::<i32>(buffer(h, w), crate::cursor::BUF_LINES)
            {
                if (*position(h, w)).line < load::<i32>(w, crate::value::window::WIN_BOTLINE) {
                    if i64::from((*position(h, w)).line)
                        >= i64::from(load::<i32>(w, crate::value::window::WIN_BOTLINE)) - *so
                        || crate::upcalls_l4_display::reovim_upcall_l4d_decor_win_lines_concealed(w)
                    {
                        let mut n = load::<i32>(w, super::W_EMPTY_ROWS);
                        let mut lo = LineOffset {
                            line: (*position(h, w)).line,
                            filler: 0,
                            height: 0,
                        };
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            lo.line,
                            ptr::null_mut(),
                            &mut lo.line,
                        );
                        n += load::<i32>(w, super::W_FILLER_ROWS);
                        while lo.line < load::<i32>(w, crate::value::window::WIN_BOTLINE)
                            && (lo.line + 1 < load::<i32>(w, crate::value::window::WIN_BOTLINE)
                                || lo.filler == 0)
                        {
                            n += lo.height;
                            if i64::from(n) >= *so {
                                break;
                            }
                            forwards(h, w, &mut lo);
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
                    if crate::upcalls_l4_display::reovim_upcall_l4d_decor_win_lines_concealed(w) {
                        let mut line = (*position(h, w)).line;
                        while i64::from(line)
                            >= i64::from(load::<i32>(w, crate::value::window::WIN_BOTLINE)) - *so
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
                                load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) + 1,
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
                            (*position(h, w)).line
                                - load::<i32>(w, crate::value::window::WIN_BOTLINE)
                                + 1,
                        ) + *so;
                    }
                    if n <= i64::from(load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) + 1) {
                        cursor_bot(s, w, reovim_scrolljump_value(w, h), false);
                    } else {
                        halfway(s, w, false, false);
                    }
                }
            }
        }
        *flags(h, w) |= 128;
        *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
        anchored(h, w);
        if load::<i32>(w, crate::value::window::WIN_TOPLINE) != old_top
            || load::<i32>(w, crate::value::window::WIN_TOPFILL) != old_fill
        {
            *dollar_column_ptr() = -1;
            redraw(h, w, 10);
            if load::<i32>(w, super::W_P_SMS) == 0 {
                reset_skip(h, w);
            } else if load::<i32>(w, crate::value::window::WIN_SKIPCOL) != 0 {
                redraw(h, w, 35);
            }
            if (*position(h, w)).line == load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                columns(s, w, true);
            }
        }
        *so = saved;
    }
}
scroll!(reovim_update_topline,(w:*mut c_void)->(),s,{update_top(s,w)});
unsafe fn columns(s: &ScrollHost, w: *mut c_void, may_scroll: bool) {
    unsafe {
        let h = &*viewport_host();
        update_top(s, w);
        if *flags(h, w) & 16 == 0 {
            cursor_rows(h, w);
        }
        let (mut start, mut end) = (0, 0);
        if load::<bool>(w, super::W_CLINE_FOLDED) {
            start = load(w, crate::value::window::WIN_LEFTCOL);
            *field::<i32>(w, crate::cursor::WIN_VIRTCOL) = start;
            end = start;
        } else {
            plines::reovim_getvvcol(
                w,
                position(h, w),
                &mut start,
                field(w, crate::cursor::WIN_VIRTCOL),
                &mut end,
                plines_host(),
            );
        }
        if start > *dollar_column_ptr() {
            *dollar_column_ptr() = -1;
        }
        let mut extra = col_off(h, w);
        *field::<i32>(w, crate::value::window::WIN_WCOL) =
            load::<i32>(w, crate::cursor::WIN_VIRTCOL) + extra;
        end += extra;
        *field::<i32>(w, crate::value::window::WIN_WROW) = load(w, super::W_CLINE_ROW);
        let width1 = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - extra;
        let mut width2 = 0;
        let mut did_sub = false;
        if width1 <= 0 {
            *field::<i32>(w, crate::value::window::WIN_WCOL) =
                load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - 1;
            *field::<i32>(w, crate::value::window::WIN_WROW) =
                load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
                    - 1
                    - if load::<i32>(w, crate::value::window::WIN_WRAP) != 0 {
                        0
                    } else {
                        load::<i32>(w, super::W_EMPTY_ROWS)
                    };
        } else if load::<i32>(w, crate::value::window::WIN_WRAP) != 0
            && load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) != 0
        {
            width2 = width1 + col_off2(h, w);
            let skip = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
            if (*position(h, w)).line == load::<i32>(w, crate::value::window::WIN_TOPLINE)
                && skip > 0
                && load::<i32>(w, crate::value::window::WIN_WCOL) >= skip
            {
                *field::<i32>(w, crate::value::window::WIN_WCOL) -= if skip <= width1 {
                    width2
                } else {
                    width2 * ((skip - width1) / width2 + 1)
                };
                did_sub = true;
            }
            if load::<i32>(w, crate::value::window::WIN_WCOL)
                >= load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH)
            {
                let n = (load::<i32>(w, crate::value::window::WIN_WCOL)
                    - load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH))
                    / width2
                    + 1;
                *field::<i32>(w, crate::value::window::WIN_WCOL) -= n * width2;
                *field::<i32>(w, crate::value::window::WIN_WROW) += n;
            }
        } else if may_scroll && !load::<bool>(w, super::W_CLINE_FOLDED) {
            let siso = crate::options::lifecycle::reovim_get_sidescrolloff_value(w);
            let left = i64::from(start - load::<i32>(w, crate::value::window::WIN_LEFTCOL)) - siso;
            let right = i64::from(end - load::<i32>(w, crate::value::window::WIN_LEFTCOL))
                - (i64::from(load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH)) - siso)
                + 1;
            if left < 0 || right > 0 {
                let mut diff = if left < 0 { -left } else { right };
                let new_left =
                    if *side_scroll_ptr() == 0 || diff >= i64::from(width1 / 2) || right >= left {
                        load::<i32>(w, crate::value::window::WIN_WCOL) - extra - width1 / 2
                    } else {
                        if diff < *side_scroll_ptr() {
                            diff = *side_scroll_ptr();
                        }
                        if left < 0 {
                            load::<i32>(w, crate::value::window::WIN_LEFTCOL) - diff as i32
                        } else {
                            load::<i32>(w, crate::value::window::WIN_LEFTCOL) + diff as i32
                        }
                    }
                    .max(0);
                if new_left != load::<i32>(w, crate::value::window::WIN_LEFTCOL) {
                    *field::<i32>(w, crate::value::window::WIN_LEFTCOL) = new_left;
                    anchored(h, w);
                    redraw(h, w, 40);
                }
            }
            *field::<i32>(w, crate::value::window::WIN_WCOL) -=
                load::<i32>(w, crate::value::window::WIN_LEFTCOL);
        } else if load::<i32>(w, crate::value::window::WIN_WCOL)
            > load::<i32>(w, crate::value::window::WIN_LEFTCOL)
        {
            *field::<i32>(w, crate::value::window::WIN_WCOL) -=
                load::<i32>(w, crate::value::window::WIN_LEFTCOL);
        } else {
            *field::<i32>(w, crate::value::window::WIN_WCOL) = 0;
        }
        *field::<i32>(w, crate::value::window::WIN_WROW) +=
            if (*position(h, w)).line == load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                load(w, crate::value::window::WIN_TOPFILL)
            } else {
                plines::reovim_win_get_fill(w, (*position(h, w)).line, plines_host())
            };
        let mut plines = 0;
        let so = crate::options::reovim_get_scrolloff_value(w, options_host());
        let previous = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
        let past = load::<i32>(w, crate::value::window::WIN_WROW)
            >= load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
            || ((previous > 0
                || i64::from(load::<i32>(w, crate::value::window::WIN_WROW)) + so
                    >= i64::from(load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)))
                && {
                    plines = plines::reovim_plines_win_nofill(
                        w,
                        (*position(h, w)).line,
                        false,
                        plines_host(),
                    );
                    plines > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
                });
        if past
            && load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) != 0
            && (*position(h, w)).line == load::<i32>(w, crate::value::window::WIN_TOPLINE)
            && width2 > 0
            && load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) != 0
        {
            extra = 0;
            if i64::from(load::<i32>(w, crate::value::window::WIN_SKIPCOL)) + so * i64::from(width2)
                > i64::from(load::<i32>(w, crate::cursor::WIN_VIRTCOL))
            {
                extra = 1;
            }
            if plines == 0 {
                plines = plines::reovim_plines_win(w, (*position(h, w)).line, false, plines_host());
            }
            plines -= 1;
            let mut n = if i64::from(plines)
                > i64::from(load::<i32>(w, crate::value::window::WIN_WROW)) + so
            {
                (i64::from(load::<i32>(w, crate::value::window::WIN_WROW)) + so) as i32
            } else {
                plines
            };
            if i64::from(n)
                >= i64::from(
                    load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
                        + load::<i32>(w, crate::value::window::WIN_SKIPCOL) / width2,
                ) - so
            {
                extra += 2;
            }
            if extra == 3
                || i64::from(load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)) <= so * 2
            {
                n = load::<i32>(w, crate::cursor::WIN_VIRTCOL) / width2;
                n = if n > load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) / 2 {
                    n - load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) / 2
                } else {
                    0
                };
                n = n.min(plines - load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) + 1);
                *field::<i32>(w, crate::value::window::WIN_SKIPCOL) =
                    if n > 0 { width1 + (n - 1) * width2 } else { 0 };
            } else if extra == 1 {
                extra = ((i64::from(load::<i32>(w, crate::value::window::WIN_SKIPCOL))
                    + so * i64::from(width2)
                    - i64::from(load::<i32>(w, crate::cursor::WIN_VIRTCOL))
                    + i64::from(width2 - 1))
                    / i64::from(width2)) as i32;
                if extra > 0 {
                    if extra * width2 > load::<i32>(w, crate::value::window::WIN_SKIPCOL) {
                        extra = load::<i32>(w, crate::value::window::WIN_SKIPCOL) / width2;
                    }
                    *field::<i32>(w, crate::value::window::WIN_SKIPCOL) -= extra * width2;
                }
            } else if extra == 2 {
                end = (n - load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) + 1) * width2;
                while end > load::<i32>(w, crate::cursor::WIN_VIRTCOL) {
                    end -= width2;
                }
                *field::<i32>(w, crate::value::window::WIN_SKIPCOL) =
                    load::<i32>(w, crate::value::window::WIN_SKIPCOL).max(end);
            }
            *field::<i32>(w, crate::value::window::WIN_WROW) -= if did_sub {
                (load::<i32>(w, crate::value::window::WIN_SKIPCOL) - previous) / width2
            } else {
                load::<i32>(w, crate::value::window::WIN_SKIPCOL) / width2
            };
            if load::<i32>(w, crate::value::window::WIN_WROW)
                >= load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
            {
                extra = load::<i32>(w, crate::value::window::WIN_WROW)
                    - load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT)
                    + 1;
                *field::<i32>(w, crate::value::window::WIN_SKIPCOL) += extra * width2;
                *field::<i32>(w, crate::value::window::WIN_WROW) -= extra;
            }
            extra = (previous - load::<i32>(w, crate::value::window::WIN_SKIPCOL)) / width2;
            if !(*field::<crate::value::abi_types::GridView>(w, crate::value::window::WIN_GRIDVIEW))
                .target
                .is_null()
            {
                crate::upcalls_l6_screen::reovim_upcall_l6s_win_scroll_lines(w, 0, extra);
            }
        } else if load::<i32>(w, super::W_P_SMS) == 0 {
            *field::<i32>(w, crate::value::window::WIN_SKIPCOL) = 0;
        }
        if previous != load::<i32>(w, crate::value::window::WIN_SKIPCOL) {
            redraw(h, w, 35);
        }
        redraw_column(h, w);
        *field::<i32>(w, super::W_VALID_LEFTCOL) = load(w, crate::value::window::WIN_LEFTCOL);
        *field::<i32>(w, super::W_VALID_SKIPCOL) = load(w, crate::value::window::WIN_SKIPCOL);
        *flags(h, w) |= 2 | 1 | 4;
    }
}
scroll!(reovim_curs_columns,(w:*mut c_void,may_scroll:i32)->(),s,{columns(s,w,may_scroll!=0)});

/// # Safety
/// Output is writable for capacity usize values or null for a size query.
pub unsafe extern "C" fn reovim_scroll_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<LineOffset>(),
        core::mem::align_of::<LineOffset>(),
        core::mem::offset_of!(LineOffset, line),
        core::mem::offset_of!(LineOffset, filler),
        core::mem::offset_of!(LineOffset, height),
    ];
    if !out.is_null() && capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}

pub unsafe fn curs_columns(w: *mut c_void, may_scroll: i32) {
    unsafe { reovim_curs_columns(w, may_scroll, crate::cursor::hosts::scroll()) }
}

pub(crate) unsafe fn update_topline(w: *mut c_void) {
    unsafe { reovim_update_topline(w, crate::cursor::hosts::scroll()) }
}

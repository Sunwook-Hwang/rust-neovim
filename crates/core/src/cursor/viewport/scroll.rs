//! Line/filler stepping and screen coordinates share viewport/text owners.
use super::*;
#[repr(C)]
pub struct ScrollHost {
    pub viewport: *const Host,
    pub motion: *const crate::input::edit::motion::MotionHost,
    pub win_botfill: usize,
    pub dollar_column: *mut i32,
    pub side_scroll: *const i64,
    pub options: *const crate::options::lifecycle::LifecycleHost,
    pub normal_screen_move: unsafe extern "C" fn(*mut c_void, i32, i32, bool),
    pub normal_home: unsafe extern "C" fn(*mut c_void),
    pub expression: *const crate::value::expression::ExpressionHost,
    pub mouse: *const crate::cursor::mouse::Host,
    pub invalid_line_error: *const u8,
    pub mouse_dragging: *const i32,
    pub fold_adjust: unsafe extern "C" fn(*mut c_void),
    pub cursorbind_previous_window: *mut *mut c_void,
    pub cursorbind_previous_position: *mut Position,
    pub visual_select: *mut bool,
    pub diff_line: unsafe extern "C" fn(*mut c_void, i32) -> i32,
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
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const ScrollHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
unsafe fn backwards(h: &Host, w: *mut c_void, lp: *mut LineOffset, limit: bool) {
    unsafe {
        if (*lp).filler < plines::reovim_win_get_fill(w, (*lp).line, h.text) {
            (*lp).filler += 1;
            (*lp).height = 1;
            return;
        }
        (*lp).line -= 1;
        (*lp).filler = 0;
        (*lp).height = if (*lp).line < 1 {
            i32::MAX
        } else if ((*h.windows).folding)(
            w,
            (*lp).line,
            ptr::addr_of_mut!((*lp).line),
            ptr::null_mut(),
        ) {
            i32::from(!crate::decoration::reovim_decor_conceal_line(
                w,
                (*lp).line - 1,
                false,
                (*h.text).decorations,
            ))
        } else {
            plines::reovim_plines_win_nofill(w, (*lp).line, limit, h.text)
        };
    }
}
unsafe fn forwards(h: &Host, w: *mut c_void, lp: *mut LineOffset) {
    unsafe {
        if (*lp).filler < plines::reovim_win_get_fill(w, (*lp).line + 1, h.text) {
            (*lp).filler += 1;
            (*lp).height = 1;
            return;
        }
        (*lp).line += 1;
        (*lp).filler = 0;
        (*lp).height = if (*lp).line > load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
            i32::MAX
        } else if ((*h.windows).folding)(
            w,
            (*lp).line,
            ptr::null_mut(),
            ptr::addr_of_mut!((*lp).line),
        ) {
            i32::from(!crate::decoration::reovim_decor_conceal_line(
                w,
                (*lp).line - 1,
                false,
                (*h.text).decorations,
            ))
        } else {
            plines::reovim_plines_win_nofill(w, (*lp).line, true, h.text)
        };
    }
}
unsafe fn top_offset(h: &Host, w: *mut c_void) -> bool {
    unsafe {
        let so = crate::options::reovim_get_scrolloff_value(w, h.options);
        let top = load::<i32>(w, (*h.windows).win_topline);
        if i64::from((*position(h, w)).line) < i64::from(top) + so
            || crate::decoration_lifecycle::reovim_win_lines_concealed(w, (*h.screen).lifecycle)
        {
            let mut lo = LineOffset {
                line: (*position(h, w)).line,
                filler: 0,
                height: 0,
            };
            let mut n = load::<i32>(w, (*h.windows).win_topfill);
            while i64::from(n) < so {
                backwards(h, w, &mut lo, true);
                if lo.line < load::<i32>(w, (*h.windows).win_topline)
                    || (lo.line == load::<i32>(w, (*h.windows).win_topline) && lo.filler > 0)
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
        let wh = &*h.windows;
        if load::<i32>(w, super::W_P_SMS) == 0
            || load::<i32>(w, wh.win_wrap) == 0
            || (*position(h, w)).line != load::<i32>(w, wh.win_topline)
        {
            return;
        }
        let so = crate::options::reovim_get_scrolloff_value(w, h.options);
        let width1 = load::<i32>(w, wh.win_view_width) - col_off(h, w);
        let width2 = width1 + col_off2(h, w);
        let mut so_cols = if so == 0 {
            0
        } else {
            i64::from(width1) + (so - 1) * i64::from(width2)
        };
        let space = (load::<i32>(w, wh.win_view_height) - 1) * width2;
        let size = if so == 0 {
            0
        } else {
            plines::reovim_linetabsize_eol(w, load(w, wh.win_topline), h.text)
        };
        if load::<i32>(w, wh.win_topline) == 1 && load::<i32>(w, wh.win_skipcol) == 0 {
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
        let skip = load::<i32>(w, wh.win_skipcol);
        let overlap = if skip == 0 {
            0
        } else {
            marker(h, w, load::<i32>(w, wh.win_view_width) - width2)
        };
        let top = i64::from(skip)
            + if so_cols != 0 {
                so_cols
            } else {
                i64::from(overlap)
            };
        let bot =
            i64::from(skip + width1 + (load::<i32>(w, wh.win_view_height) - 1) * width2) - so_cols;
        validate_vcol(h, w);
        let mut col = load::<i32>(w, (*h.cursor).win_virtcol);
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
        if col != load::<i32>(w, (*h.cursor).win_virtcol) {
            *field::<i32>(w, wh.win_curswant) = col;
            let mut scratch =
                core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
            let rc =
                crate::cursor::reovim_coladvance(w, col, scratch.as_mut_ptr().cast(), h.cursor);
            *flags(h, w) &= !(1 | 2 | 8 | 16 | 4);
            if rc == 0
                && load::<i32>(w, wh.win_skipcol) > 0
                && (*position(h, w)).line < load::<i32>(buffer(h, w), (*h.cursor).buf_lines)
            {
                validate_vcol(h, w);
                if load::<i32>(w, (*h.cursor).win_virtcol)
                    < load::<i32>(w, wh.win_skipcol) + overlap
                {
                    (*position(h, w)).line += 1;
                    (*position(h, w)).col = 0;
                    (*position(h, w)).extra = 0;
                    *field::<i32>(w, wh.win_curswant) = 0;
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
        let wh = &*h.windows;
        let (mut scol, mut ccol, mut ecol, mut row, mut off) = (0, 0, 0, 0, 0);
        let mut visible = false;
        let mut folded = false;
        let mut n = (*pos).line;
        if n >= load::<i32>(w, wh.win_topline) && n <= load::<i32>(w, wh.win_botline) {
            folded = (wh.folding)(w, n, &mut n, ptr::null_mut());
            row = plines::reovim_plines_m_win(w, load(w, wh.win_topline), n - 1, i32::MAX, h.text);
            row -= adjust_plines(h, w);
            row += if n == load::<i32>(w, wh.win_topline) {
                load(w, wh.win_topfill)
            } else {
                plines::reovim_win_get_fill(w, n, h.text)
            };
            visible = true;
        } else if local && n >= load::<i32>(w, wh.win_topline) {
            row = load::<i32>(w, wh.win_view_height) - 1;
        }
        if (local || visible) && n > 0 && n <= load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
            let coloff = col_off(h, w);
            let rowbase = if local {
                0
            } else {
                load::<i32>(w, wh.win_row) + load::<i32>(w, wh.win_row_offset)
            };
            let colbase = if local {
                0
            } else {
                load::<i32>(w, wh.win_col) + load::<i32>(w, wh.win_col_offset)
            };
            if folded {
                row += rowbase + 1;
                off = colbase + 1 + coloff;
            } else {
                plines::reovim_getvcol(w, pos, &mut scol, &mut ccol, &mut ecol, h.text);
                let mut col = scol + coloff;
                let width = load::<i32>(w, wh.win_view_width) - coloff + col_off2(h, w);
                if load::<i32>(w, wh.win_wrap) != 0
                    && col >= load::<i32>(w, wh.win_view_width)
                    && width > 0
                {
                    let ro = if visible {
                        (col - load::<i32>(w, wh.win_view_width)) / width + 1
                    } else {
                        0
                    };
                    col -= ro * width;
                    row += ro;
                }
                col -= load::<i32>(w, wh.win_leftcol);
                if col >= 0
                    && col < load::<i32>(w, wh.win_view_width)
                    && row >= 0
                    && row < load::<i32>(w, wh.win_view_height)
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
                            load::<i32>(w, wh.win_view_width) + 1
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
unsafe fn virtual_column(s: &ScrollHost, w: *mut c_void, n: i32, col: i32) -> i32 {
    unsafe {
        let h = &*s.viewport;
        let offset = crate::cursor::mouse::reovim_vcol2col(w, n, col - 1, ptr::null_mut(), s.mouse);
        let line = crate::storage::memline::reovim_ml_get_buf(buffer(h, w), n, (*h.cursor).memline);
        let mut p = line.add(offset as usize);
        if *p == 0 {
            if p == line {
                return 0;
            }
            p = p.sub(
                crate::value::mbyte::reovim_utf_head_off(line, p.sub(1), (*h.cursor).mbyte)
                    as usize
                    + 1,
            );
        }
        p.offset_from(line) as i32 + 1
    }
}
scroll!(reovim_topline_back,(w:*mut c_void,lp:*mut LineOffset)->(),s,{backwards(&*s.viewport,w,lp,true)});
scroll!(reovim_topline_back_winheight,(w:*mut c_void,lp:*mut LineOffset,limit:i32)->(),s,{backwards(&*s.viewport,w,lp,limit!=0)});
scroll!(reovim_botline_forw,(w:*mut c_void,lp:*mut LineOffset)->(),s,{forwards(&*s.viewport,w,lp)});
scroll!(reovim_check_top_offset,(w:*mut c_void)->bool,s,{top_offset(&*s.viewport,w)});
scroll!(reovim_cursor_correct_sms,(w:*mut c_void)->(),s,{correct_sms(&*s.viewport,w)});
scroll!(reovim_textpos2screenpos,(w:*mut c_void,p:*mut Position,row:*mut i32,start:*mut i32,col:*mut i32,end:*mut i32,local:bool)->(),s,{screen_position(&*s.viewport,w,p,row,start,col,end,local)});
scroll!(reovim_virtcol2col,(w:*mut c_void,n:i32,col:i32)->i32,s,{virtual_column(s,w,n,col)});
scroll!(reovim_f_virtcol2col,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
 let h=&*s.viewport;let wh=&*h.windows;(*ret).data.number = -1;
 for i in 0..3{if crate::value::expression::reovim_tv_check_for_number_arg(s.expression,args,i)==0{return;}}
 let w=crate::value::window::reovim_find_win_by_nr_or_id(args,wh);if w.is_null(){return;}
 let mut error=false;let n=crate::value::reovim_tv_get_number_chk(wh.values,args.add(1),&mut error)as i32;if error||n<0||n>load::<i32>(buffer(h,w),(*h.cursor).buf_lines){return;}
 let col=crate::value::reovim_tv_get_number_chk(wh.values,args.add(2),&mut error)as i32;if error||col<0{return;}(*ret).data.number=i64::from(virtual_column(s,w,n,col));
});
scroll!(reovim_f_screenpos,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
 let h=&*s.viewport;let wh=&*h.windows;crate::value::reovim_tv_dict_alloc_ret(wh.values,ret);let dict=(*ret).data.dict;let w=crate::value::window::reovim_find_win_by_nr_or_id(args,wh);if w.is_null(){return;}
 let mut p=Position{line:crate::value::reovim_tv_get_number_chk(wh.values,args.add(1),ptr::null_mut())as i32,col:crate::value::reovim_tv_get_number_chk(wh.values,args.add(2),ptr::null_mut())as i32-1,extra:0};
 if p.line>load::<i32>(buffer(h,w),(*h.cursor).buf_lines){((*wh.values).number_error)(s.invalid_line_error,i64::from(p.line));return;}p.col=p.col.max(0);
 let(mut row,mut start,mut col,mut end)=(0,0,0,0);screen_position(h,w,&mut p,&mut row,&mut start,&mut col,&mut end,false);
 for (key,n)in[(c"row",row),(c"col",start),(c"curscol",col),(c"endcol",end)]{crate::value::reovim_tv_dict_add_nr(wh.values,dict,key.as_ptr().cast(),key.to_bytes().len(),i64::from(n));}
});
#[inline(never)]
unsafe fn advance(h: &Host, w: *mut c_void, col: i32) -> i32 {
    unsafe {
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        crate::cursor::reovim_coladvance(w, col, scratch.as_mut_ptr().cast(), h.cursor)
    }
}
unsafe fn correct(s: &ScrollHost, w: *mut c_void) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let (mut above_wanted, mut below_wanted) = (
            crate::options::reovim_get_scrolloff_value(w, h.options),
            crate::options::reovim_get_scrolloff_value(w, h.options),
        );
        if *s.mouse_dragging > 0 {
            above_wanted = i64::from(*s.mouse_dragging - 1);
            below_wanted = above_wanted;
        }
        if load::<i32>(w, wh.win_topline) == 1 {
            above_wanted = 0;
            below_wanted = below_wanted.min(i64::from(load::<i32>(w, wh.win_view_height) / 2));
        }
        reovim_validate_botline_win(w, h);
        if load::<i32>(w, wh.win_botline) == load::<i32>(buffer(h, w), (*h.cursor).buf_lines) + 1
            && *s.mouse_dragging == 0
        {
            below_wanted = 0;
            above_wanted =
                above_wanted.min(i64::from((load::<i32>(w, wh.win_view_height) - 1) / 2));
        }
        let cln = (*position(h, w)).line;
        if i64::from(cln) >= i64::from(load::<i32>(w, wh.win_topline)) + above_wanted
            && i64::from(cln) < i64::from(load::<i32>(w, wh.win_botline)) - below_wanted
            && !crate::decoration_lifecycle::reovim_win_lines_concealed(w, (*h.screen).lifecycle)
        {
            return;
        }
        if load::<i32>(w, super::W_P_SMS) != 0
            && load::<i32>(w, wh.win_wrap) == 0
            && load::<i32>(w, super::W_CLINE_HEIGHT) == load::<i32>(w, wh.win_view_height)
        {
            reset_skip(h, w);
            return;
        }
        let (mut top, mut bot) = (
            load::<i32>(w, wh.win_topline),
            load::<i32>(w, wh.win_botline) - 1,
        );
        let (mut above, mut below) = (
            load::<i32>(w, wh.win_topfill),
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
                    h.text,
                );
                (wh.folding)(w, bot, &mut bot, ptr::null_mut());
                bot -= 1;
            }
            if i64::from(above) < above_wanted
                && (above < below || i64::from(below) >= below_wanted)
            {
                above += plines::reovim_plines_win_nofill(w, top, true, h.text);
                (wh.folding)(w, top, ptr::null_mut(), &mut top);
                if top < bot {
                    above += plines::reovim_win_get_fill(w, top + 1, h.text);
                }
                top += 1;
            }
        }
        if top == bot || bot == 0 {
            (*position(h, w)).line = top;
        } else if top > bot {
            (*position(h, w)).line = bot;
        } else {
            if cln < top && load::<i32>(w, wh.win_topline) > 1 {
                (*position(h, w)).line = top;
                *flags(h, w) &= !(1 | 2 | 8 | 16);
            }
            if cln > bot
                && load::<i32>(w, wh.win_botline)
                    <= load::<i32>(buffer(h, w), (*h.cursor).buf_lines)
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
unsafe fn down(s: &ScrollHost, w: *mut c_void, count: i32, byfold: bool) -> bool {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let mut done = 0;
        let (mut width1, mut width2) = (0, 0);
        let sms = load::<i32>(w, wh.win_wrap) != 0 && load::<i32>(w, super::W_P_SMS) != 0;
        if sms {
            width1 = load::<i32>(w, wh.win_view_width) - col_off(h, w);
            width2 = width1 + col_off2(h, w);
        }
        (wh.folding)(
            w,
            load(w, wh.win_topline),
            field(w, wh.win_topline),
            ptr::null_mut(),
        );
        reovim_validate_cursor(w, h);
        let mut todo = count;
        while todo > 0 {
            let top = load::<i32>(w, wh.win_topline);
            let fill = load::<i32>(w, wh.win_topfill);
            let can_fill = fill < load::<i32>(w, wh.win_view_height) - 1
                && fill < plines::reovim_win_get_fill(w, top, h.text);
            if top == 1 && !can_fill && (!sms || load::<i32>(w, wh.win_skipcol) < width1) {
                break;
            }
            if sms && load::<i32>(w, wh.win_skipcol) >= width1 {
                let amount = if load::<i32>(w, wh.win_skipcol) >= width1 + width2 {
                    width2
                } else {
                    width1
                };
                *field::<i32>(w, wh.win_skipcol) -= amount;
                redraw(h, w, 40);
                done += 1;
            } else if can_fill {
                *field::<i32>(w, wh.win_topfill) += 1;
                done += 1;
            } else {
                *field::<i32>(w, wh.win_topline) -= 1;
                *field::<i32>(w, wh.win_skipcol) = 0;
                *field::<i32>(w, wh.win_topfill) = 0;
                let mut first = 0;
                if (wh.folding)(w, load(w, wh.win_topline), &mut first, ptr::null_mut()) {
                    done += i32::from(!crate::decoration::reovim_decor_conceal_line(
                        w,
                        first - 1,
                        false,
                        (*h.text).decorations,
                    ));
                    if !byfold {
                        todo -= load::<i32>(w, wh.win_topline) - first - 1;
                    }
                    *field::<i32>(w, wh.win_botline) -= load::<i32>(w, wh.win_topline) - first;
                    *field::<i32>(w, wh.win_topline) = first;
                } else if crate::decoration::reovim_decor_conceal_line(
                    w,
                    load::<i32>(w, wh.win_topline) - 1,
                    false,
                    (*h.text).decorations,
                ) {
                    todo += 1;
                } else if sms {
                    let mut size =
                        plines::reovim_linetabsize_eol(w, load(w, wh.win_topline), h.text);
                    if size > width1 {
                        *field::<i32>(w, wh.win_skipcol) = width1;
                        size -= width1;
                        redraw(h, w, 40);
                    }
                    while size > width2 {
                        *field::<i32>(w, wh.win_skipcol) += width2;
                        size -= width2;
                    }
                    done += 1;
                } else {
                    done +=
                        plines::reovim_plines_win_nofill(w, load(w, wh.win_topline), true, h.text);
                }
            }
            *field::<i32>(w, wh.win_botline) -= 1;
            *flags(h, w) &= !(32 | 64);
            todo -= 1;
        }
        while load::<i32>(w, wh.win_topline) > 1
            && crate::decoration::reovim_decor_conceal_line(
                w,
                load::<i32>(w, wh.win_topline) - 2,
                false,
                (*h.text).decorations,
            )
        {
            *field::<i32>(w, wh.win_topline) -= 1;
            (wh.folding)(
                w,
                load(w, wh.win_topline),
                field(w, wh.win_topline),
                ptr::null_mut(),
            );
        }
        *field::<i32>(w, wh.win_wrow) += done;
        *field::<i32>(w, super::W_CLINE_ROW) += done;
        if (*position(h, w)).line == load::<i32>(w, wh.win_topline) {
            *field::<i32>(w, super::W_CLINE_ROW) = 0;
        }
        reovim_check_topfill(w, true, h);
        let mut row = load::<i32>(w, wh.win_wrow);
        if load::<i32>(w, wh.win_wrap) != 0 && load::<i32>(w, wh.win_view_width) != 0 {
            validate_vcol(h, w);
            validate_height(h, w);
            row += load::<i32>(w, super::W_CLINE_HEIGHT)
                - 1
                - load::<i32>(w, (*h.cursor).win_virtcol) / load::<i32>(w, wh.win_view_width);
        }
        let mut moved = false;
        while row >= load::<i32>(w, wh.win_view_height) && (*position(h, w)).line > 1 {
            let mut first = 0;
            let n = (*position(h, w)).line;
            if (wh.folding)(w, n, &mut first, ptr::null_mut()) {
                row -= i32::from(!crate::decoration::reovim_decor_conceal_line(
                    w,
                    n - 1,
                    false,
                    (*h.text).decorations,
                ));
                (*position(h, w)).line = (first - 1).max(1);
            } else {
                row -= plines::reovim_plines_win(w, n, true, h.text);
                (*position(h, w)).line -= 1;
            }
            *flags(h, w) &= !(1 | 2 | 8 | 16 | 4);
            moved = true;
        }
        if moved {
            (s.fold_adjust)(w);
            advance(h, w, load(w, wh.win_curswant));
        }
        (*position(h, w)).line = (*position(h, w)).line.max(load(w, wh.win_topline));
        moved
    }
}
unsafe fn up(s: &ScrollHost, w: *mut c_void, count: i32, byfold: bool) -> bool {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let old_top = load::<i32>(w, wh.win_topline);
        let old_bot = load::<i32>(w, wh.win_botline);
        let sms = load::<i32>(w, wh.win_wrap) != 0 && load::<i32>(w, super::W_P_SMS) != 0;
        if sms
            || (byfold
                && crate::decoration_lifecycle::reovim_win_lines_concealed(
                    w,
                    (*h.screen).lifecycle,
                ))
            || plines::reovim_win_may_fill(w, h.text)
        {
            let width1 = load::<i32>(w, wh.win_view_width) - col_off(h, w);
            let width2 = width1 + col_off2(h, w);
            let mut size = 0;
            let previous = load::<i32>(w, wh.win_skipcol);
            if sms {
                size = plines::reovim_linetabsize_eol(w, load(w, wh.win_topline), h.text);
            }
            let mut todo = count;
            while todo > 0 {
                todo += i32::from(crate::decoration::reovim_decor_conceal_line(
                    w,
                    load::<i32>(w, wh.win_topline) - 1,
                    false,
                    (*h.text).decorations,
                ));
                if load::<i32>(w, wh.win_topfill) > 0 {
                    *field::<i32>(w, wh.win_topfill) -= 1;
                } else {
                    let mut n = load::<i32>(w, wh.win_topline);
                    if byfold {
                        (wh.folding)(w, n, ptr::null_mut(), &mut n);
                    }
                    if n == load::<i32>(w, wh.win_topline) && sms {
                        let add = if load::<i32>(w, wh.win_skipcol) > 0 {
                            width2
                        } else {
                            width1
                        };
                        *field::<i32>(w, wh.win_skipcol) += add;
                        if load::<i32>(w, wh.win_skipcol) >= size {
                            if n == load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
                                *field::<i32>(w, wh.win_skipcol) -= add;
                                break;
                            }
                            n += 1;
                        }
                    } else {
                        if n >= load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
                            break;
                        }
                        n += 1;
                    }
                    if n > load::<i32>(w, wh.win_topline) {
                        *field::<i32>(w, wh.win_botline) += n - load::<i32>(w, wh.win_topline);
                        *field::<i32>(w, wh.win_topline) = n;
                        *field::<i32>(w, wh.win_topfill) =
                            plines::reovim_win_get_fill(w, n, h.text);
                        *field::<i32>(w, wh.win_skipcol) = 0;
                        if todo > 1 && sms {
                            size =
                                plines::reovim_linetabsize_eol(w, load(w, wh.win_topline), h.text);
                        }
                    }
                }
                todo -= 1;
            }
            if previous > 0 || load::<i32>(w, wh.win_skipcol) > 0 {
                redraw(h, w, 40);
            }
        } else {
            *field::<i32>(w, wh.win_topline) += count;
            *field::<i32>(w, wh.win_botline) += count;
        }
        let length = load::<i32>(buffer(h, w), (*h.cursor).buf_lines);
        *field::<i32>(w, wh.win_topline) = load::<i32>(w, wh.win_topline).min(length);
        *field::<i32>(w, wh.win_botline) = load::<i32>(w, wh.win_botline).min(length + 1);
        reovim_check_topfill(w, false, h);
        (wh.folding)(
            w,
            load(w, wh.win_topline),
            field(w, wh.win_topline),
            ptr::null_mut(),
        );
        *flags(h, w) &= !(1 | 16 | 32);
        if (*position(h, w)).line < load::<i32>(w, wh.win_topline) {
            (*position(h, w)).line = load(w, wh.win_topline);
            *flags(h, w) &= !(1 | 2 | 8 | 16 | 4);
            advance(h, w, load(w, wh.win_curswant));
        }
        old_top != load::<i32>(w, wh.win_topline) || old_bot != load::<i32>(w, wh.win_botline)
    }
}
scroll!(reovim_cursor_correct,(w:*mut c_void)->(),s,{correct(s,w)});
scroll!(reovim_scrolldown,(w:*mut c_void,count:i32,byfold:i32)->bool,s,{down(s,w,count,byfold!=0)});
scroll!(reovim_scrollup,(w:*mut c_void,count:i32,byfold:bool)->bool,s,{up(s,w,count,byfold)});
unsafe fn down_clamp(s: &ScrollHost) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let current = || *wh.current_win;
        let fill = load::<i32>(current(), wh.win_topfill)
            < plines::reovim_win_get_fill(current(), load(current(), wh.win_topline), h.text);
        if load::<i32>(current(), wh.win_topline) <= 1 && !fill {
            return;
        }
        reovim_validate_cursor(current(), h);
        let mut row = load::<i32>(current(), wh.win_wrow);
        row += if fill {
            1
        } else {
            plines::reovim_plines_win_nofill(
                current(),
                load::<i32>(current(), wh.win_topline) - 1,
                true,
                h.text,
            )
        };
        if load::<i32>(current(), wh.win_wrap) != 0
            && load::<i32>(current(), wh.win_view_width) != 0
        {
            validate_height(h, current());
            validate_vcol(h, current());
            row += load::<i32>(current(), super::W_CLINE_HEIGHT)
                - 1
                - load::<i32>(current(), (*h.cursor).win_virtcol)
                    / load::<i32>(current(), wh.win_view_width);
        }
        if i64::from(row)
            < i64::from(load::<i32>(current(), wh.win_view_height))
                - crate::options::reovim_get_scrolloff_value(current(), h.options)
        {
            if fill {
                *field::<i32>(current(), wh.win_topfill) += 1;
                reovim_check_topfill(current(), true, h);
            } else {
                *field::<i32>(current(), wh.win_topline) -= 1;
                *field::<i32>(current(), wh.win_topfill) = 0;
            }
            (wh.folding)(
                current(),
                load(current(), wh.win_topline),
                field(current(), wh.win_topline),
                ptr::null_mut(),
            );
            *field::<i32>(current(), wh.win_botline) -= 1;
            *flags(h, current()) &= !(1 | 16 | 32);
        }
    }
}
unsafe fn up_clamp(s: &ScrollHost) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let current = || *wh.current_win;
        if load::<i32>(current(), wh.win_topline)
            == load::<i32>(*wh.current_buf, (*h.cursor).buf_lines)
            && load::<i32>(current(), wh.win_topfill) == 0
        {
            return;
        }
        reovim_validate_cursor(current(), h);
        let mut row = load::<i32>(current(), wh.win_wrow)
            - plines::reovim_plines_win_nofill(
                current(),
                load(current(), wh.win_topline),
                true,
                h.text,
            )
            - load::<i32>(current(), wh.win_topfill);
        if load::<i32>(current(), wh.win_wrap) != 0
            && load::<i32>(current(), wh.win_view_width) != 0
        {
            validate_vcol(h, current());
            row -= load::<i32>(current(), (*h.cursor).win_virtcol)
                / load::<i32>(current(), wh.win_view_width);
        }
        if i64::from(row) >= crate::options::reovim_get_scrolloff_value(current(), h.options) {
            if load::<i32>(current(), wh.win_topfill) > 0 {
                *field::<i32>(current(), wh.win_topfill) -= 1;
            } else {
                (wh.folding)(
                    current(),
                    load(current(), wh.win_topline),
                    ptr::null_mut(),
                    field(current(), wh.win_topline),
                );
                *field::<i32>(current(), wh.win_topline) += 1;
            }
            *field::<i32>(current(), wh.win_botline) += 1;
            *flags(h, current()) &= !(1 | 16 | 32);
        }
    }
}
unsafe fn cursor_bind(s: &ScrollHost) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let current = || *wh.current_win;
        let p = *position(h, current());
        let old = *s.cursorbind_previous_position;
        if current() == *s.cursorbind_previous_window
            && p.line == old.line
            && p.col == old.col
            && p.extra == old.extra
        {
            return;
        }
        *s.cursorbind_previous_window = current();
        *s.cursorbind_previous_position = p;
        let want = load::<i32>(current(), wh.win_curswant);
        let set_want = load::<bool>(current(), wh.win_set_curswant);
        let old_window = current();
        let old_buffer = *wh.current_buf;
        let old_select = *s.visual_select;
        let old_active = *wh.visual_active;
        *s.visual_select = false;
        *wh.visual_active = false;
        let mut w = *wh.first_win;
        while !w.is_null() {
            *wh.current_win = w;
            *wh.current_buf = buffer(h, current());
            if current() != old_window && load::<i32>(current(), wh.win_cursorbind) != 0 {
                (*position(h, current())).line = if load::<i32>(current(), wh.win_diff) != 0 {
                    (s.diff_line)(old_buffer, p.line)
                } else {
                    p.line
                };
                (*position(h, current())).col = p.col;
                (*position(h, current())).extra = p.extra;
                *field::<i32>(current(), wh.win_curswant) = want;
                *field::<bool>(current(), wh.win_set_curswant) = set_want;
                let restart = *wh.restart_edit;
                *wh.restart_edit = 1;
                crate::cursor::reovim_check_cursor(current(), h.cursor);
                if load::<i32>(current(), wh.win_scrollbind) == 0 {
                    reovim_validate_cursor(current(), h);
                }
                *wh.restart_edit = restart;
                crate::value::marks::reovim_mark_mb_adjustpos(
                    *wh.current_buf,
                    position(h, current()),
                    wh.marks_host,
                );
                redraw(h, current(), 10);
                if load::<i32>(current(), wh.win_scrollbind) == 0 {
                    update_top(s, current());
                }
                *field::<bool>(current(), wh.win_redr_status) = true;
            }
            w = load(w, wh.win_next);
        }
        *s.visual_select = old_select;
        *wh.visual_active = old_active;
        *wh.current_win = old_window;
        *wh.current_buf = old_buffer;
    }
}
scroll!(reovim_scrolldown_clamp,()->(),s,{down_clamp(s)});
scroll!(reovim_scrollup_clamp,()->(),s,{up_clamp(s)});
scroll!(reovim_do_check_cursorbind,()->(),s,{cursor_bind(s)});
unsafe fn scroll_redraw(s: &ScrollHost, forward: bool, count: i32) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let current = || *wh.current_win;
        let top = load::<i32>(current(), wh.win_topline);
        let skip = load::<i32>(current(), wh.win_skipcol);
        let fill = load::<i32>(current(), wh.win_topfill);
        let line = (*position(h, current())).line;
        let moved = if forward {
            up(s, current(), count, true)
        } else {
            down(s, current(), count, true)
        };
        if crate::options::reovim_get_scrolloff_value(current(), h.options) > 0 {
            correct(s, current());
            check_moved(h, current());
            *flags(h, current()) |= 128;
            while load::<i32>(current(), wh.win_topline) == top
                && load::<i32>(current(), wh.win_skipcol) == skip
                && load::<i32>(current(), wh.win_topfill) == fill
            {
                if forward {
                    if (*position(h, current())).line > line
                        || crate::input::edit::motion::reovim_cursor_down(1, false, s.motion) == 0
                    {
                        break;
                    }
                } else if (*position(h, current())).line < line
                    || top == 1
                    || crate::input::edit::motion::reovim_cursor_up(1, false, s.motion) == 0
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
            advance(h, current(), load(current(), wh.win_curswant));
        }
        redraw(h, current(), 10);
    }
}
unsafe fn overlap(s: &ScrollHost, dir: i32) -> i32 {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let current = || *wh.current_win;
        let minimum = load::<i32>(current(), wh.win_view_height) - 2;
        reovim_validate_botline_win(current(), h);
        if (dir == -1 && load::<i32>(current(), wh.win_topline) == 1)
            || (dir == 1
                && load::<i32>(current(), wh.win_botline)
                    > load::<i32>(*wh.current_buf, (*h.cursor).buf_lines))
        {
            return minimum + 2;
        }
        let mut lo = LineOffset {
            line: if dir == 1 {
                load(current(), wh.win_botline)
            } else {
                load::<i32>(current(), wh.win_topline) - 1
            },
            filler: 0,
            height: 0,
        };
        lo.filler = plines::reovim_win_get_fill(current(), lo.line + i32::from(dir == -1), h.text)
            - if dir == 1 {
                load::<i32>(current(), super::W_FILLER_ROWS)
            } else {
                load::<i32>(current(), wh.win_topfill)
            };
        lo.height = if lo.filler > 0 {
            1
        } else {
            plines::reovim_plines_win_nofill(current(), lo.line, true, h.text)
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
        let h = &*s.viewport;
        let wh = &*h.windows;
        let current = || *wh.current_win;
        let sms = load::<i32>(current(), super::W_P_SMS);
        let skip = load::<i32>(current(), wh.win_skipcol);
        let top = load::<i32>(current(), wh.win_topline);
        let fill = load::<i32>(current(), wh.win_topfill);
        *field::<i32>(current(), super::W_P_SMS) = 1;
        scroll_redraw(s, dir == 1, count);
        if sms == 0 && load::<i32>(current(), wh.win_skipcol) > 0 {
            let mut fixdir = dir;
            if i64::from(load::<i32>(current(), wh.win_topline) - top).abs() > i64::from(dir == -1)
            {
                fixdir = -dir;
            }
            let width1 = load::<i32>(current(), wh.win_view_width) - col_off(h, current());
            let width2 = width1 + col_off2(h, current());
            count = 1 + (load::<i32>(current(), wh.win_skipcol) - width1 - 1) / width2;
            if fixdir == 1 {
                count = 1
                    + (plines::reovim_linetabsize_eol(
                        current(),
                        load(current(), wh.win_topline),
                        h.text,
                    ) - load::<i32>(current(), wh.win_skipcol)
                        - width1
                        + width2
                        - 1)
                        / width2;
            }
            scroll_redraw(s, fixdir == 1, count);
            *curscount += count * if fixdir == dir { 1 } else { -1 };
        }
        *field::<i32>(current(), super::W_P_SMS) = sms;
        load::<i32>(current(), wh.win_topline) != top
            || load::<i32>(current(), wh.win_topfill) != fill
            || load::<i32>(current(), wh.win_skipcol) != skip
    }
}
scroll!(reovim_scroll_redraw,(direction:i32,count:i32)->(),s,{scroll_redraw(s,direction!=0,count)});
scroll!(reovim_get_scroll_overlap,(direction:i32)->i32,s,{overlap(s,direction)});
scroll!(reovim_scroll_with_sms,(direction:i32,count:i32,curscount:*mut i32)->bool,s,{smooth(s,direction,count,curscount)});
unsafe fn halfway(s: &ScrollHost, w: *mut c_void, atend: bool, prefer_above: bool) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let old_top = load::<i32>(w, wh.win_topline);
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
        (wh.folding)(w, lo.line, &mut lo.line, &mut bo.line);
        let mut used = plines::reovim_plines_win_nofill(w, lo.line, true, h.text);
        let mut top = lo.line;
        let mut skip = 0;
        let sms = load::<i32>(w, wh.win_wrap) != 0 && load::<i32>(w, super::W_P_SMS) != 0;
        let mut want = 0;
        if sms {
            if atend {
                want = (load::<i32>(w, wh.win_view_height) - used) / 2;
                used = 0;
            } else {
                want = load(w, wh.win_view_height);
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
                if !atend && bo.line < load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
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
                    if bo.line < load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
                        forwards(h, w, &mut bo);
                        used += bo.height;
                        if used > load::<i32>(w, wh.win_view_height) {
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
                    if used > load::<i32>(w, wh.win_view_height) {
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
        if !(wh.folding)(w, top, field(w, wh.win_topline), ptr::null_mut())
            && (load::<i32>(w, wh.win_topline) != top
                || skip != 0
                || load::<i32>(w, wh.win_skipcol) != 0)
        {
            *field::<i32>(w, wh.win_topline) = top;
            if skip != 0 {
                *field::<i32>(w, wh.win_skipcol) = skip;
                redraw(h, w, 40);
            } else if sms {
                reset_skip(h, w);
            }
        }
        *field::<i32>(w, wh.win_topfill) = fill;
        if old_top > load::<i32>(w, wh.win_topline) + load::<i32>(w, wh.win_view_height) {
            *field::<bool>(w, s.win_botfill) = false;
        }
        reovim_check_topfill(w, false, h);
        *flags(h, w) &= !(1 | 16 | 32 | 64);
        *flags(h, w) |= 128;
    }
}
unsafe fn cursor_top(s: &ScrollHost, w: *mut c_void, min_scroll: i32, always: bool) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let old_top = load::<i32>(w, wh.win_topline);
        let old_skip = load::<i32>(w, wh.win_skipcol);
        let old_fill = load::<i32>(w, wh.win_topfill);
        let mut off = crate::options::reovim_get_scrolloff_value(w, h.options);
        if *s.mouse_dragging > 0 {
            off = i64::from(*s.mouse_dragging - 1);
        }
        validate_height(h, w);
        let mut scrolled = 0;
        let mut used = load::<i32>(w, super::W_CLINE_HEIGHT);
        if (*position(h, w)).line < load::<i32>(w, wh.win_topline) {
            scrolled = used;
        }
        let (mut top, mut bot) = (0, 0);
        if (wh.folding)(w, (*position(h, w)).line, &mut top, &mut bot) {
            top -= 1;
            bot += 1;
        } else {
            top = (*position(h, w)).line - 1;
            bot = (*position(h, w)).line + 1;
        }
        let mut new_top = top + 1;
        let mut extra = plines::reovim_win_get_fill(w, (*position(h, w)).line, h.text);
        while top > 0 {
            let n = plines::reovim_plines_win_nofill(w, top, true, h.text);
            (wh.folding)(w, top, &mut top, ptr::null_mut());
            if top < load::<i32>(w, wh.win_topline) {
                scrolled += n;
            }
            if (new_top >= load::<i32>(w, wh.win_topline) || scrolled > min_scroll)
                && i64::from(extra) >= off
            {
                break;
            }
            used += n;
            if i64::from(extra + n) <= off && bot < load::<i32>(buffer(h, w), (*h.cursor).buf_lines)
            {
                used += plines::reovim_plines_win_full(
                    w,
                    bot,
                    &mut bot,
                    ptr::null_mut(),
                    true,
                    true,
                    h.text,
                );
            }
            if used > load::<i32>(w, wh.win_view_height) {
                break;
            }
            extra += n;
            new_top = top;
            top -= 1;
            bot += 1;
        }
        if used > load::<i32>(w, wh.win_view_height) {
            halfway(s, w, false, false);
        } else {
            if new_top < load::<i32>(w, wh.win_topline) || always {
                *field::<i32>(w, wh.win_topline) = new_top;
            }
            *field::<i32>(w, wh.win_topline) =
                load::<i32>(w, wh.win_topline).min((*position(h, w)).line);
            *field::<i32>(w, wh.win_topfill) =
                plines::reovim_win_get_fill(w, load(w, wh.win_topline), h.text);
            if load::<i32>(w, wh.win_topfill) > 0 && i64::from(extra) > off {
                *field::<i32>(w, wh.win_topfill) -= extra - off as i32;
                *field::<i32>(w, wh.win_topfill) = load::<i32>(w, wh.win_topfill).max(0);
            }
            reovim_check_topfill(w, false, h);
            if load::<i32>(w, wh.win_topline) != old_top {
                reset_skip(h, w);
            } else if load::<i32>(w, wh.win_topline) == (*position(h, w)).line {
                validate_vcol(h, w);
                if load::<i32>(w, wh.win_skipcol) >= load::<i32>(w, (*h.cursor).win_virtcol) {
                    reset_skip(h, w);
                }
            }
            if load::<i32>(w, wh.win_topline) != old_top
                || load::<i32>(w, wh.win_skipcol) != old_skip
                || load::<i32>(w, wh.win_topfill) != old_fill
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
        let h = &*s.viewport;
        let wh = &*h.windows;
        let current = || *wh.current_win;
        let mut moved = false;
        let length = load::<i32>(*wh.current_buf, (*h.cursor).buf_lines);
        let old_col = (*position(h, current())).col;
        let old_want = load::<i32>(current(), wh.win_curswant);
        let old_line = (*position(h, current())).line;
        if half {
            if count != 0 {
                *field::<i64>(current(), wh.win_scroll) =
                    i64::from(load::<i32>(current(), wh.win_view_height).min(count));
            }
            count = load::<i32>(current(), wh.win_view_height)
                .min(load::<i64>(current(), wh.win_scroll) as i32);
            let mut curscount = count;
            if dir == 1
                && (load::<i32>(current(), wh.win_topline)
                    + load::<i32>(current(), wh.win_view_height)
                    + count
                    > length
                    || crate::decoration_lifecycle::reovim_win_lines_concealed(
                        current(),
                        (*h.screen).lifecycle,
                    ))
            {
                let mut n = correct_topline(
                    h,
                    current(),
                    load(current(), wh.win_topline),
                    ptr::null_mut(),
                    false,
                    ptr::null_mut(),
                );
                if n - count < load::<i32>(current(), wh.win_view_height)
                    && load::<i32>(current(), wh.win_topline) < length
                {
                    n += plines::reovim_plines_m_win(
                        current(),
                        load::<i32>(current(), wh.win_topline) + 1,
                        length,
                        load::<i32>(current(), wh.win_view_height) + count,
                        h.text,
                    );
                }
                if n < load::<i32>(current(), wh.win_view_height) + count {
                    count = n - load::<i32>(current(), wh.win_view_height);
                }
            }
            if count > 0 {
                moved = smooth(s, dir, count, &mut curscount);
                (*position(h, current())).line = old_line;
                (*position(h, current())).col = old_col;
                *field::<i32>(current(), wh.win_curswant) = old_want;
            }
            if load::<i32>(current(), wh.win_wrap) != 0 {
                (s.normal_screen_move)(operator, dir, curscount, true);
            } else if dir == 1 {
                crate::input::edit::motion::reovim_cursor_down_inner(
                    current(),
                    curscount,
                    true,
                    s.motion,
                );
            } else {
                crate::input::edit::motion::reovim_cursor_up_inner(
                    current(),
                    curscount,
                    true,
                    s.motion,
                );
            }
        } else {
            let window = *wh.window_option;
            count *= if *wh.first_win == *wh.last_win
                && window > 0
                && window < i64::from(*wh.rows - 1)
            {
                (window as i32 - 2).max(1)
            } else {
                overlap(s, dir)
            };
            moved = smooth(s, dir, count, &mut count);
            if moved {
                reovim_validate_botline_win(current(), h);
                let n = if dir == 1 {
                    load::<i32>(current(), wh.win_topline)
                } else {
                    load::<i32>(current(), wh.win_botline) - 1
                };
                (*position(h, current())).line = n.max(1);
            }
        }
        if crate::options::reovim_get_scrolloff_value(current(), h.options) > 0 {
            correct(s, current());
        }
        (s.fold_adjust)(current());
        moved = moved
            || old_col != (*position(h, current())).col
            || old_line != (*position(h, current())).line;
        if !moved {
            (wh.beep)();
        } else if load::<i32>(current(), super::W_P_SMS) == 0 {
            crate::input::edit::motion::reovim_beginline(2 | 4, s.motion);
        } else if *wh.start_of_line != 0 {
            (s.normal_home)(command);
        }
        i32::from(moved)
    }
}
scroll!(reovim_pagescroll,(dir:i32,count:i32,half:bool,operator:*mut c_void,command:*mut c_void)->i32,s,{page(s,dir,count,half,operator,command)});
unsafe fn cursor_bot(s: &ScrollHost, w: *mut c_void, min_scroll: i32, set_topbot: bool) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        let old_top = load::<i32>(w, wh.win_topline);
        let old_skip = load::<i32>(w, wh.win_skipcol);
        let old_fill = load::<i32>(w, wh.win_topfill);
        let old_bot = load::<i32>(w, wh.win_botline);
        let old_valid = *flags(h, w);
        let old_empty = load::<i32>(w, super::W_EMPTY_ROWS);
        let cln = (*position(h, w)).line;
        let sms = load::<i32>(w, wh.win_wrap) != 0 && load::<i32>(w, super::W_P_SMS) != 0;
        let mut lo = LineOffset {
            line: 0,
            filler: 0,
            height: 0,
        };
        if set_topbot {
            let mut used = 0;
            let mut last = cln;
            (wh.folding)(w, cln, ptr::null_mut(), &mut last);
            *field::<i32>(w, wh.win_botline) = last + 1;
            lo.line = last + 1;
            loop {
                backwards(h, w, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                if used + lo.height > load::<i32>(w, wh.win_view_height) {
                    if sms && used < load::<i32>(w, wh.win_view_height) {
                        let offset = used + lo.height - load::<i32>(w, wh.win_view_height);
                        used = load(w, wh.win_view_height);
                        *field::<i32>(w, wh.win_topfill) = lo.filler;
                        *field::<i32>(w, wh.win_topline) = lo.line;
                        *field::<i32>(w, wh.win_skipcol) = reovim_skipcol_from_plines(w, offset, h);
                    }
                    break;
                }
                *field::<i32>(w, wh.win_topfill) = lo.filler;
                *field::<i32>(w, wh.win_topline) = lo.line;
                used += lo.height;
            }
            empty_rows(h, w, used);
            *flags(h, w) |= 32 | 64;
            if load::<i32>(w, wh.win_topline) != old_top
                || load::<i32>(w, wh.win_topfill) != old_fill
                || load::<i32>(w, wh.win_skipcol) != old_skip
                || load::<i32>(w, wh.win_skipcol) != 0
            {
                *flags(h, w) &= !(1 | 16);
                if load::<i32>(w, wh.win_skipcol) != old_skip {
                    redraw(h, w, 40);
                } else {
                    reset_skip(h, w);
                }
            }
        } else {
            reovim_validate_botline_win(w, h);
        }
        let mut used = plines::reovim_plines_win_nofill(w, cln, true, h.text);
        let mut scrolled = 0;
        if cln >= load::<i32>(w, wh.win_botline) {
            scrolled = used;
            if cln == load::<i32>(w, wh.win_botline) {
                scrolled -= load::<i32>(w, super::W_EMPTY_ROWS);
            }
            if sms {
                let mut top_rows =
                    plines::reovim_plines_win_nofill(w, load(w, wh.win_topline), false, h.text);
                let width1 = load::<i32>(w, wh.win_view_width) - col_off(h, w);
                if width1 > 0 {
                    let width2 = width1 + col_off2(h, w);
                    let skip = load::<i32>(w, wh.win_skipcol);
                    let skip_rows = if skip > width1 {
                        (skip - width1) / width2 + 1
                    } else {
                        i32::from(skip > 0)
                    };
                    top_rows -= skip_rows;
                    if top_rows > load::<i32>(w, wh.win_view_height) {
                        scrolled += top_rows - load::<i32>(w, wh.win_view_height);
                    }
                }
            }
        }
        let mut bo = LineOffset {
            line: 0,
            filler: 0,
            height: 0,
        };
        if !(wh.folding)(w, (*position(h, w)).line, &mut lo.line, &mut bo.line) {
            lo.line = cln;
            bo.line = cln;
        }
        lo.filler = 0;
        bo.filler = 0;
        let fill_below = plines::reovim_win_get_fill(w, load(w, wh.win_botline), h.text)
            - load::<i32>(w, super::W_FILLER_ROWS);
        let mut extra = 0;
        let so = crate::options::reovim_get_scrolloff_value(w, h.options);
        let wanted = || {
            if *s.mouse_dragging > 0 {
                i64::from(*s.mouse_dragging - 1)
            } else {
                so
            }
        };
        while lo.line > 1 {
            if (((scrolled <= 0 || scrolled >= min_scroll) && i64::from(extra) >= wanted())
                || bo.line + 1 > load::<i32>(buffer(h, w), (*h.cursor).buf_lines))
                && lo.line <= load::<i32>(w, wh.win_botline)
                && (lo.line < load::<i32>(w, wh.win_botline) || lo.filler >= fill_below)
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
            if used > load::<i32>(w, wh.win_view_height) {
                break;
            }
            if lo.line >= load::<i32>(w, wh.win_botline)
                && (lo.line > load::<i32>(w, wh.win_botline) || lo.filler <= fill_below)
            {
                scrolled += lo.height;
                if lo.line == load::<i32>(w, wh.win_botline)
                    && previous > load::<i32>(*wh.current_win, wh.win_botline)
                {
                    scrolled -= load::<i32>(w, super::W_EMPTY_ROWS);
                }
            }
            if bo.line < load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
                let previous = bo.line;
                forwards(h, w, &mut bo);
                used += bo.height;
                if used > load::<i32>(w, wh.win_view_height) {
                    break;
                }
                if i64::from(extra) < wanted() || scrolled < min_scroll {
                    extra += bo.height;
                    if bo.line >= load::<i32>(w, wh.win_botline)
                        || (bo.line + 1 == load::<i32>(w, wh.win_botline)
                            && bo.filler > load::<i32>(w, super::W_FILLER_ROWS))
                    {
                        scrolled += bo.height;
                        if bo.line >= load::<i32>(*wh.current_win, wh.win_botline)
                            && previous < load::<i32>(*wh.current_win, wh.win_botline)
                        {
                            scrolled -= load::<i32>(w, super::W_EMPTY_ROWS);
                        }
                    }
                }
            }
        }
        let line_count = if scrolled <= 0 {
            0
        } else if used > load::<i32>(w, wh.win_view_height) {
            used
        } else {
            let mut count = 0;
            bo.filler = load(w, wh.win_topfill);
            bo.line = load::<i32>(w, wh.win_topline) - 1;
            let mut n = 0;
            while n < scrolled && bo.line < load::<i32>(w, wh.win_botline) {
                forwards(h, w, &mut bo);
                n += bo.height;
                count += 1;
            }
            if n < scrolled { 9999 } else { count }
        };
        if line_count >= load::<i32>(w, wh.win_view_height) && line_count > min_scroll {
            halfway(s, w, false, true);
        } else if line_count > 0 {
            up(s, w, if sms { scrolled } else { line_count }, true);
        }
        if load::<i32>(w, wh.win_topline) == old_top
            && load::<i32>(w, wh.win_skipcol) == old_skip
            && set_topbot
        {
            *field::<i32>(w, wh.win_botline) = old_bot;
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
        let h = &*s.viewport;
        let wh = &*h.windows;
        let mut check_bot = false;
        let local = field::<i64>(w, wh.win_scrolloff);
        let so = if *local >= 0 {
            local
        } else {
            (*h.options).global_scrolloff.cast_mut()
        };
        let saved = *so;
        if *wh.skip_update_topline {
            return;
        }
        if (*(*h.screen).default_grid).chars.is_null() || load::<i32>(w, wh.win_view_height) == 0 {
            crate::cursor::reovim_check_cursor_lnum(w, h.cursor);
            *field::<i32>(w, wh.win_topline) = (*position(h, w)).line;
            *field::<i32>(w, wh.win_botline) = load(w, wh.win_topline);
            *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
            *field::<i32>(w, wh.win_scbind_pos) = 1;
            return;
        }
        check_moved(h, w);
        if *flags(h, w) & 128 != 0 {
            return;
        }
        if *s.mouse_dragging > 0 {
            *so = i64::from(*s.mouse_dragging - 1);
        }
        let old_top = load::<i32>(w, wh.win_topline);
        let old_fill = load::<i32>(w, wh.win_topfill);
        let b = buffer(h, w);
        if load::<i32>(b, (*h.cursor).buf_lines) == 1
            && *crate::storage::memline::reovim_ml_get_buf(b, 1, (*h.cursor).memline) == 0
        {
            if load::<i32>(w, wh.win_topline) != 1 {
                redraw(h, w, 40);
            }
            *field::<i32>(w, wh.win_topline) = 1;
            *field::<i32>(w, wh.win_botline) = 2;
            *field::<i32>(w, wh.win_skipcol) = 0;
            *flags(h, w) |= 32 | 64;
            *field::<bool>(w, super::W_VIEWPORT_INVALID) = true;
            *field::<i32>(w, wh.win_scbind_pos) = 1;
        } else {
            let mut check_top = false;
            if load::<i32>(w, wh.win_topline) > 1 || load::<i32>(w, wh.win_skipcol) > 0 {
                if (*position(h, w)).line < load::<i32>(w, wh.win_topline) || top_offset(h, w) {
                    check_top = true;
                } else if load::<i32>(w, wh.win_skipcol) > 0
                    && (*position(h, w)).line == load::<i32>(w, wh.win_topline)
                {
                    let mut col = 0;
                    plines::reovim_getvvcol(
                        w,
                        position(h, w),
                        &mut col,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        h.text,
                    );
                    let overlap = marker(h, w, -1);
                    if load::<i32>(w, wh.win_skipcol) + overlap > col {
                        check_top = true;
                    }
                }
            }
            if !check_top
                && load::<i32>(w, wh.win_topfill)
                    > plines::reovim_win_get_fill(w, load(w, wh.win_topline), h.text)
            {
                check_top = true;
            }
            if check_top {
                let half = (load::<i32>(w, wh.win_view_height) / 2 - 1).max(2);
                let mut n = 0i64;
                if crate::decoration_lifecycle::reovim_win_lines_concealed(w, (*h.screen).lifecycle)
                {
                    let mut line = (*position(h, w)).line;
                    while i64::from(line) < i64::from(load::<i32>(w, wh.win_topline)) + *so {
                        if line >= load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
                            break;
                        }
                        n += i64::from(!crate::decoration::reovim_decor_conceal_line(
                            w,
                            line,
                            false,
                            (*h.text).decorations,
                        ));
                        if n >= i64::from(half) {
                            break;
                        }
                        (wh.folding)(w, line, ptr::null_mut(), &mut line);
                        line += 1;
                    }
                } else {
                    n = i64::from(load::<i32>(w, wh.win_topline)) + *so
                        - i64::from((*position(h, w)).line);
                }
                if n >= i64::from(half) {
                    halfway(s, w, false, false);
                } else {
                    cursor_top(s, w, reovim_scrolljump_value(w, h), false);
                    check_bot = true;
                }
            } else {
                (wh.folding)(
                    w,
                    load(w, wh.win_topline),
                    field(w, wh.win_topline),
                    ptr::null_mut(),
                );
                check_bot = true;
            }
        }
        if check_bot {
            if *flags(h, w) & 64 == 0 {
                reovim_validate_botline_win(w, h);
            }
            if load::<i32>(w, wh.win_botline) <= load::<i32>(buffer(h, w), (*h.cursor).buf_lines) {
                if (*position(h, w)).line < load::<i32>(w, wh.win_botline) {
                    if i64::from((*position(h, w)).line)
                        >= i64::from(load::<i32>(w, wh.win_botline)) - *so
                        || crate::decoration_lifecycle::reovim_win_lines_concealed(
                            w,
                            (*h.screen).lifecycle,
                        )
                    {
                        let mut n = load::<i32>(w, super::W_EMPTY_ROWS);
                        let mut lo = LineOffset {
                            line: (*position(h, w)).line,
                            filler: 0,
                            height: 0,
                        };
                        (wh.folding)(w, lo.line, ptr::null_mut(), &mut lo.line);
                        n += load::<i32>(w, super::W_FILLER_ROWS);
                        while lo.line < load::<i32>(w, wh.win_botline)
                            && (lo.line + 1 < load::<i32>(w, wh.win_botline) || lo.filler == 0)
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
                    if crate::decoration_lifecycle::reovim_win_lines_concealed(
                        w,
                        (*h.screen).lifecycle,
                    ) {
                        let mut line = (*position(h, w)).line;
                        while i64::from(line) >= i64::from(load::<i32>(w, wh.win_botline)) - *so {
                            if line <= 0 {
                                break;
                            }
                            n += i64::from(!crate::decoration::reovim_decor_conceal_line(
                                w,
                                line - 1,
                                false,
                                (*h.text).decorations,
                            ));
                            if n > i64::from(load::<i32>(w, wh.win_view_height) + 1) {
                                break;
                            }
                            (wh.folding)(w, line, &mut line, ptr::null_mut());
                            line -= 1;
                        }
                    } else {
                        n = i64::from((*position(h, w)).line - load::<i32>(w, wh.win_botline) + 1)
                            + *so;
                    }
                    if n <= i64::from(load::<i32>(w, wh.win_view_height) + 1) {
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
        if load::<i32>(w, wh.win_topline) != old_top || load::<i32>(w, wh.win_topfill) != old_fill {
            *s.dollar_column = -1;
            redraw(h, w, 10);
            if load::<i32>(w, super::W_P_SMS) == 0 {
                reset_skip(h, w);
            } else if load::<i32>(w, wh.win_skipcol) != 0 {
                redraw(h, w, 35);
            }
            if (*position(h, w)).line == load::<i32>(w, wh.win_topline) {
                columns(s, w, true);
            }
        }
        *so = saved;
    }
}
scroll!(reovim_update_topline,(w:*mut c_void)->(),s,{update_top(s,w)});
unsafe fn columns(s: &ScrollHost, w: *mut c_void, may_scroll: bool) {
    unsafe {
        let h = &*s.viewport;
        let wh = &*h.windows;
        update_top(s, w);
        if *flags(h, w) & 16 == 0 {
            cursor_rows(h, w);
        }
        let (mut start, mut end) = (0, 0);
        if load::<bool>(w, super::W_CLINE_FOLDED) {
            start = load(w, wh.win_leftcol);
            *field::<i32>(w, (*h.cursor).win_virtcol) = start;
            end = start;
        } else {
            plines::reovim_getvvcol(
                w,
                position(h, w),
                &mut start,
                field(w, (*h.cursor).win_virtcol),
                &mut end,
                h.text,
            );
        }
        if start > *s.dollar_column {
            *s.dollar_column = -1;
        }
        let mut extra = col_off(h, w);
        *field::<i32>(w, wh.win_wcol) = load::<i32>(w, (*h.cursor).win_virtcol) + extra;
        end += extra;
        *field::<i32>(w, wh.win_wrow) = load(w, super::W_CLINE_ROW);
        let width1 = load::<i32>(w, wh.win_view_width) - extra;
        let mut width2 = 0;
        let mut did_sub = false;
        if width1 <= 0 {
            *field::<i32>(w, wh.win_wcol) = load::<i32>(w, wh.win_view_width) - 1;
            *field::<i32>(w, wh.win_wrow) = load::<i32>(w, wh.win_view_height)
                - 1
                - if load::<i32>(w, wh.win_wrap) != 0 {
                    0
                } else {
                    load::<i32>(w, super::W_EMPTY_ROWS)
                };
        } else if load::<i32>(w, wh.win_wrap) != 0 && load::<i32>(w, wh.win_view_width) != 0 {
            width2 = width1 + col_off2(h, w);
            let skip = load::<i32>(w, wh.win_skipcol);
            if (*position(h, w)).line == load::<i32>(w, wh.win_topline)
                && skip > 0
                && load::<i32>(w, wh.win_wcol) >= skip
            {
                *field::<i32>(w, wh.win_wcol) -= if skip <= width1 {
                    width2
                } else {
                    width2 * ((skip - width1) / width2 + 1)
                };
                did_sub = true;
            }
            if load::<i32>(w, wh.win_wcol) >= load::<i32>(w, wh.win_view_width) {
                let n =
                    (load::<i32>(w, wh.win_wcol) - load::<i32>(w, wh.win_view_width)) / width2 + 1;
                *field::<i32>(w, wh.win_wcol) -= n * width2;
                *field::<i32>(w, wh.win_wrow) += n;
            }
        } else if may_scroll && !load::<bool>(w, super::W_CLINE_FOLDED) {
            let siso = crate::options::lifecycle::reovim_get_sidescrolloff_value(w, s.options);
            let left = i64::from(start - load::<i32>(w, wh.win_leftcol)) - siso;
            let right = i64::from(end - load::<i32>(w, wh.win_leftcol))
                - (i64::from(load::<i32>(w, wh.win_view_width)) - siso)
                + 1;
            if left < 0 || right > 0 {
                let mut diff = if left < 0 { -left } else { right };
                let new_left =
                    if *s.side_scroll == 0 || diff >= i64::from(width1 / 2) || right >= left {
                        load::<i32>(w, wh.win_wcol) - extra - width1 / 2
                    } else {
                        if diff < *s.side_scroll {
                            diff = *s.side_scroll;
                        }
                        if left < 0 {
                            load::<i32>(w, wh.win_leftcol) - diff as i32
                        } else {
                            load::<i32>(w, wh.win_leftcol) + diff as i32
                        }
                    }
                    .max(0);
                if new_left != load::<i32>(w, wh.win_leftcol) {
                    *field::<i32>(w, wh.win_leftcol) = new_left;
                    anchored(h, w);
                    redraw(h, w, 40);
                }
            }
            *field::<i32>(w, wh.win_wcol) -= load::<i32>(w, wh.win_leftcol);
        } else if load::<i32>(w, wh.win_wcol) > load::<i32>(w, wh.win_leftcol) {
            *field::<i32>(w, wh.win_wcol) -= load::<i32>(w, wh.win_leftcol);
        } else {
            *field::<i32>(w, wh.win_wcol) = 0;
        }
        *field::<i32>(w, wh.win_wrow) += if (*position(h, w)).line == load::<i32>(w, wh.win_topline)
        {
            load(w, wh.win_topfill)
        } else {
            plines::reovim_win_get_fill(w, (*position(h, w)).line, h.text)
        };
        let mut plines = 0;
        let so = crate::options::reovim_get_scrolloff_value(w, h.options);
        let previous = load::<i32>(w, wh.win_skipcol);
        let past = load::<i32>(w, wh.win_wrow) >= load::<i32>(w, wh.win_view_height)
            || ((previous > 0
                || i64::from(load::<i32>(w, wh.win_wrow)) + so
                    >= i64::from(load::<i32>(w, wh.win_view_height)))
                && {
                    plines =
                        plines::reovim_plines_win_nofill(w, (*position(h, w)).line, false, h.text);
                    plines > load::<i32>(w, wh.win_view_height)
                });
        if past
            && load::<i32>(w, wh.win_view_height) != 0
            && (*position(h, w)).line == load::<i32>(w, wh.win_topline)
            && width2 > 0
            && load::<i32>(w, wh.win_view_width) != 0
        {
            extra = 0;
            if i64::from(load::<i32>(w, wh.win_skipcol)) + so * i64::from(width2)
                > i64::from(load::<i32>(w, (*h.cursor).win_virtcol))
            {
                extra = 1;
            }
            if plines == 0 {
                plines = plines::reovim_plines_win(w, (*position(h, w)).line, false, h.text);
            }
            plines -= 1;
            let mut n = if i64::from(plines) > i64::from(load::<i32>(w, wh.win_wrow)) + so {
                (i64::from(load::<i32>(w, wh.win_wrow)) + so) as i32
            } else {
                plines
            };
            if i64::from(n)
                >= i64::from(
                    load::<i32>(w, wh.win_view_height) + load::<i32>(w, wh.win_skipcol) / width2,
                ) - so
            {
                extra += 2;
            }
            if extra == 3 || i64::from(load::<i32>(w, wh.win_view_height)) <= so * 2 {
                n = load::<i32>(w, (*h.cursor).win_virtcol) / width2;
                n = if n > load::<i32>(w, wh.win_view_height) / 2 {
                    n - load::<i32>(w, wh.win_view_height) / 2
                } else {
                    0
                };
                n = n.min(plines - load::<i32>(w, wh.win_view_height) + 1);
                *field::<i32>(w, wh.win_skipcol) =
                    if n > 0 { width1 + (n - 1) * width2 } else { 0 };
            } else if extra == 1 {
                extra = ((i64::from(load::<i32>(w, wh.win_skipcol)) + so * i64::from(width2)
                    - i64::from(load::<i32>(w, (*h.cursor).win_virtcol))
                    + i64::from(width2 - 1))
                    / i64::from(width2)) as i32;
                if extra > 0 {
                    if extra * width2 > load::<i32>(w, wh.win_skipcol) {
                        extra = load::<i32>(w, wh.win_skipcol) / width2;
                    }
                    *field::<i32>(w, wh.win_skipcol) -= extra * width2;
                }
            } else if extra == 2 {
                end = (n - load::<i32>(w, wh.win_view_height) + 1) * width2;
                while end > load::<i32>(w, (*h.cursor).win_virtcol) {
                    end -= width2;
                }
                *field::<i32>(w, wh.win_skipcol) = load::<i32>(w, wh.win_skipcol).max(end);
            }
            *field::<i32>(w, wh.win_wrow) -= if did_sub {
                (load::<i32>(w, wh.win_skipcol) - previous) / width2
            } else {
                load::<i32>(w, wh.win_skipcol) / width2
            };
            if load::<i32>(w, wh.win_wrow) >= load::<i32>(w, wh.win_view_height) {
                extra = load::<i32>(w, wh.win_wrow) - load::<i32>(w, wh.win_view_height) + 1;
                *field::<i32>(w, wh.win_skipcol) += extra * width2;
                *field::<i32>(w, wh.win_wrow) -= extra;
            }
            extra = (previous - load::<i32>(w, wh.win_skipcol)) / width2;
            if !(*field::<crate::grid::controller::View>(w, wh.win_gridview))
                .target
                .is_null()
            {
                screen::reovim_win_scroll_lines(w, 0, extra, h.screen);
            }
        } else if load::<i32>(w, super::W_P_SMS) == 0 {
            *field::<i32>(w, wh.win_skipcol) = 0;
        }
        if previous != load::<i32>(w, wh.win_skipcol) {
            redraw(h, w, 35);
        }
        redraw_column(h, w);
        *field::<i32>(w, super::W_VALID_LEFTCOL) = load(w, wh.win_leftcol);
        *field::<i32>(w, super::W_VALID_SKIPCOL) = load(w, wh.win_skipcol);
        *flags(h, w) |= 2 | 1 | 4;
    }
}
scroll!(reovim_curs_columns,(w:*mut c_void,may_scroll:i32)->(),s,{columns(s,w,may_scroll!=0)});

/// # Safety
/// Output is writable for capacity usize values or null for a size query.
pub unsafe extern "C" fn reovim_scroll_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<ScrollHost>(),
        core::mem::align_of::<ScrollHost>(),
        core::mem::offset_of!(ScrollHost, viewport),
        core::mem::offset_of!(ScrollHost, motion),
        core::mem::offset_of!(ScrollHost, win_botfill),
        core::mem::offset_of!(ScrollHost, dollar_column),
        core::mem::offset_of!(ScrollHost, side_scroll),
        core::mem::offset_of!(ScrollHost, options),
        core::mem::offset_of!(ScrollHost, normal_screen_move),
        core::mem::offset_of!(ScrollHost, normal_home),
        core::mem::offset_of!(ScrollHost, expression),
        core::mem::offset_of!(ScrollHost, mouse),
        core::mem::offset_of!(ScrollHost, invalid_line_error),
        core::mem::offset_of!(ScrollHost, mouse_dragging),
        core::mem::offset_of!(ScrollHost, fold_adjust),
        core::mem::offset_of!(ScrollHost, cursorbind_previous_window),
        core::mem::offset_of!(ScrollHost, cursorbind_previous_position),
        core::mem::offset_of!(ScrollHost, visual_select),
        core::mem::offset_of!(ScrollHost, diff_line),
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

pub(crate) unsafe fn curs_columns(w: *mut c_void, may_scroll: i32) {
    unsafe { reovim_curs_columns(w, may_scroll, crate::host_tables::scroll()) }
}

pub(crate) unsafe fn update_topline(w: *mut c_void) {
    unsafe { reovim_update_topline(w, crate::host_tables::scroll()) }
}

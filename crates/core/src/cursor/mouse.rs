//! Mouse byte/virtual-column and screen-line decisions reuse the window text owner.
pub mod click;
pub mod control;
pub mod jump;
pub mod retired;
use super::viewport::{Host as ViewportHost, buffer, col_off, col_off2, position};
use super::{field, load, plines};
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
#[repr(transparent)]
pub struct Host(pub u8);
pub(crate) const BUFFER_CHARTAB: usize = 5592;
#[inline(always)]
pub(super) fn viewport() -> &'static ViewportHost {
    &crate::cursor::viewport::retired::reovim_viewport_host
}
#[inline(always)]
pub(super) fn mouse_grid() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::mouse_grid).cast()
}
#[inline(always)]
pub(super) fn mouse_row() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::mouse_row).cast()
}
#[inline(always)]
pub(super) fn mouse_col() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::mouse_col).cast()
}
#[inline(always)]
pub(super) fn mouse_model() -> *const *mut u8 {
    (&raw const crate::startup::globals_retired::p_mousem).cast()
}
macro_rules! mouse {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Editor pointers and screen/line state satisfy the corresponding Native mouse contract.
 #[allow(unused_unsafe)]
 pub unsafe extern "C" fn $name($($arg:$ty,)*_host:*const Host)->$ret{unsafe{$body}}
 };
}
unsafe fn next(_h: &ViewportHost, ci: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    unsafe {
        let p = ci.ptr.add(ci.chr.len as usize);
        if *p < 128 {
            crate::render::char_info(p)
        } else {
            crate::render::reovim_utfc_next_direct(
                ci,
                crate::grapheme::utf8proc_grapheme_break_stateful,
                crate::value::mbyte::MbyteHost::arabic_shaping(),
            )
        }
    }
}
#[inline(never)]
unsafe fn column(h: &ViewportHost, w: *mut c_void, n: i32, target: i32, add: *mut i32) -> i32 {
    unsafe {
        let line = crate::storage::memline::reovim_ml_get_buf(
            buffer(h, w),
            n,
            crate::host_tables::memline(),
        );
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        let context = scratch.as_mut_ptr();
        let typ =
            plines::reovim_init_charsize_arg(context, w, n, line, crate::host_tables::plines());
        let mut ci = crate::render::char_info(line);
        let mut col = 0;
        while col < target && *ci.ptr != 0 {
            let size = if typ {
                plines::reovim_charsize_fast(
                    context,
                    ci.ptr,
                    col,
                    ci.chr.value,
                    crate::host_tables::plines(),
                )
            } else {
                plines::reovim_charsize_regular(
                    context,
                    ci.ptr,
                    col,
                    ci.chr.value,
                    crate::host_tables::plines(),
                )
            };
            let after = col + size.width;
            if after > target {
                break;
            }
            col = after;
            ci = next(h, ci);
        }
        if !add.is_null() {
            *add = target - col;
        }
        ci.ptr.offset_from(line) as i32
    }
}
unsafe fn compose(
    h: &ViewportHost,
    w: *mut c_void,
    rowp: *mut i32,
    colp: *mut i32,
    linep: *mut i32,
) -> bool {
    unsafe {
        let mut col = *colp;
        let mut row = *rowp;
        let mut past = false;
        if load::<i32>(w, crate::value::abi_types::WIN_RIGHTLEFT) != 0 {
            col = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - 1 - col;
        }
        let mut n = load::<i32>(w, crate::value::window::WIN_TOPLINE);
        while row > 0 {
            let mut count = if plines::reovim_win_may_fill(w, crate::host_tables::plines()) {
                row -= if n == load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                    load::<i32>(w, crate::value::window::WIN_TOPFILL)
                } else {
                    plines::reovim_win_get_fill(w, n, crate::host_tables::plines())
                };
                plines::reovim_plines_win_nofill(w, n, false, crate::host_tables::plines())
            } else {
                plines::reovim_plines_win(w, n, false, crate::host_tables::plines())
            };
            if load::<i32>(w, crate::value::window::WIN_SKIPCOL) > 0
                && n == load::<i32>(w, crate::value::window::WIN_TOPLINE)
            {
                let width = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col_off(h, w);
                if width > 0 {
                    let skip = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
                    count -= if skip > width {
                        (skip - width) / (width + col_off2(h, w)) + 1
                    } else {
                        i32::from(skip > 0)
                    };
                }
            }
            if count > row {
                break;
            }
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                ptr::null_mut(),
                &mut n,
            );
            if n == load::<i32>(buffer(h, w), crate::cursor::BUF_LINES) {
                past = true;
                break;
            }
            row -= count;
            n += 1;
        }
        while n < load::<i32>(buffer(h, w), crate::cursor::BUF_LINES)
            && crate::decoration::reovim_decor_conceal_line(
                w,
                n - 1,
                false,
                (&raw const crate::decoration_retired::reovim_decoration_host).cast(),
            )
        {
            n += 1;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                ptr::null_mut(),
                &mut n,
            );
        }
        if !past {
            let off = col_off(h, w) - col_off2(h, w);
            col = col.max(off);
            col += row * (load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - off);
            if n == load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                col += load::<i32>(w, crate::value::window::WIN_SKIPCOL);
            }
        }
        if load::<i32>(w, crate::value::window::WIN_WRAP) == 0 {
            col += load::<i32>(w, crate::value::window::WIN_LEFTCOL);
        }
        col -= col_off(h, w);
        col = col.max(0);
        *colp = col;
        *rowp = row;
        *linep = n;
        past
    }
}
unsafe fn line_len(_h: &ViewportHost, n: i32) -> i32 {
    unsafe {
        let mut col = 0;
        let mut line = crate::storage::memline::reovim_ml_get(n, crate::host_tables::memline());
        if *line != 0 {
            loop {
                let width = plines::reovim_win_chartabsize(
                    *(*crate::host_tables::window()).current_win(),
                    line,
                    col,
                    crate::host_tables::plines(),
                );
                line = line.add(crate::grapheme::reovim_utfc_ptr2len(
                    line,
                    crate::value::mbyte::retired::utf_composinglike,
                ) as usize);
                if *line == 0 {
                    break;
                }
                col += width;
            }
        }
        col
    }
}
unsafe fn longest(h: &ViewportHost) -> i32 {
    unsafe {
        let wh = &*crate::host_tables::window();
        let current = || *wh.current_win();
        let mut best = 0;
        if load::<i32>(current(), crate::value::window::WIN_TOPLINE)
            <= (*position(h, current())).line
            && load::<i32>(current(), crate::value::window::WIN_BOTLINE)
                > (*position(h, current())).line
            && load::<i32>(current(), crate::value::window::WIN_BOTLINE)
                <= load::<i32>(*wh.current_buf(), crate::cursor::BUF_LINES) + 1
        {
            let mut maximum = 0;
            let mut n = load::<i32>(current(), crate::value::window::WIN_TOPLINE);
            while n < load::<i32>(current(), crate::value::window::WIN_BOTLINE) {
                let length = line_len(h, n);
                if length > maximum {
                    maximum = length;
                    best = n;
                } else if length == maximum
                    && (n - (*position(h, current())).line).abs()
                        < (best - (*position(h, current())).line).abs()
                {
                    best = n;
                }
                n += 1;
            }
        } else {
            best = (*position(h, current())).line;
        }
        best
    }
}
unsafe fn class(p: *mut u8) -> i32 {
    unsafe {
        let _h = viewport();
        let table = field::<u64>(
            *(*crate::host_tables::window()).current_buf(),
            BUFFER_CHARTAB,
        );
        let property = crate::value::mbyte::retired::reovim_unicode_property;
        if crate::utf8::lead_length(*p) > 1 {
            return crate::unicode::reovim_mb_class(p, table, property);
        }
        let c = *p;
        if c == b' ' || c == b'\t' {
            return 0;
        }
        if crate::unicode::reovim_isword(i32::from(c), table, property) {
            return 2;
        }
        if c != 0 && b"-+*/%<>&|^!=".contains(&c) {
            1
        } else {
            i32::from(c)
        }
    }
}
unsafe fn word_start(p: *mut Position) {
    unsafe {
        let _h = viewport();
        let line = crate::storage::memline::reovim_ml_get((*p).line, crate::host_tables::memline());
        let category = class(line.add((*p).col as usize));
        while (*p).col > 0 {
            let mut col = (*p).col - 1;
            col -= crate::value::mbyte::reovim_utf_head_off(
                line,
                line.add(col as usize),
                crate::host_tables::mbyte(),
            );
            if class(line.add(col as usize)) != category {
                break;
            }
            (*p).col = col;
        }
    }
}
unsafe fn word_end(p: *mut Position) {
    unsafe {
        let _h = viewport();
        let line = crate::storage::memline::reovim_ml_get((*p).line, crate::host_tables::memline());
        if **(&raw const crate::startup::globals_retired::p_sel).cast::<*mut u8>() == b'e'
            && (*p).col > 0
        {
            (*p).col -= 1;
            (*p).col -= crate::value::mbyte::reovim_utf_head_off(
                line,
                line.add((*p).col as usize),
                crate::host_tables::mbyte(),
            );
        }
        let category = class(line.add((*p).col as usize));
        while *line.add((*p).col as usize) != 0 {
            let col = (*p).col
                + crate::grapheme::reovim_utfc_ptr2len(
                    line.add((*p).col as usize),
                    crate::value::mbyte::retired::utf_composinglike,
                );
            if class(line.add(col as usize)) != category {
                if **(&raw const crate::startup::globals_retired::p_sel).cast::<*mut u8>() == b'e' {
                    (*p).col = col;
                }
                break;
            }
            (*p).col = col;
        }
    }
}
unsafe fn grid_window(gridp: *mut i32, rowp: *mut i32, colp: *mut i32) -> *mut c_void {
    unsafe {
        let _h = viewport();
        let wh = &*crate::host_tables::window();
        if *gridp
            == (*(&raw mut crate::startup::globals_retired::msg_grid)
                .cast::<crate::compositor::Grid>())
            .handle
        {
            *rowp += *(&raw const crate::startup::globals_retired::msg_grid_pos).cast::<i32>();
            *gridp = 1;
        } else if *gridp > 1 {
            let w = crate::grid::controller::get_win_by_grid_handle(
                *gridp,
                &*(*(&raw const crate::decoration_retired::reovim_decoration_host)
                    .cast::<crate::decoration::DecorationHost>())
                .grids(),
            );
            if !w.is_null()
                && !(*field::<crate::compositor::Grid>(w, crate::value::window::WIN_GRID))
                    .chars
                    .is_null()
                && !(load::<bool>(w, crate::value::window::WIN_FLOATING)
                    && !load::<bool>(w, crate::value::window::CONFIG_MOUSE))
            {
                *rowp = (*rowp
                    - load::<i32>(
                        w,
                        crate::value::window::WIN_GRIDVIEW
                            + core::mem::offset_of!(crate::grid::controller::View, row),
                    ))
                .min(load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - 1);
                *colp = (*colp
                    - load::<i32>(
                        w,
                        crate::value::window::WIN_GRIDVIEW
                            + core::mem::offset_of!(crate::grid::controller::View, col),
                    ))
                .min(load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - 1);
                return w;
            }
        } else if *gridp == 0 {
            let grid = crate::compositor::reovim_ui_comp_mouse_focus(
                *rowp,
                *colp,
                (&raw const crate::compositor::retired::reovim_compositor_host),
            );
            if grid == (&raw mut crate::startup::globals_retired::pum_grid).cast() {
                *gridp = (*grid).handle;
                *rowp -= (*grid).comp_row;
                *colp -= (*grid).comp_col;
                return ptr::null_mut();
            }
            let mut w = *wh.first_win();
            while !w.is_null() {
                if field::<crate::compositor::Grid>(w, crate::value::window::WIN_GRID) == grid {
                    *gridp = (*grid).handle;
                    *rowp -= load::<i32>(w, crate::value::window::WIN_ROW)
                        + load::<i32>(
                            w,
                            crate::value::window::WIN_GRIDVIEW
                                + core::mem::offset_of!(crate::grid::controller::View, row),
                        );
                    *colp -= load::<i32>(w, crate::value::window::WIN_COL)
                        + load::<i32>(
                            w,
                            crate::value::window::WIN_GRIDVIEW
                                + core::mem::offset_of!(crate::grid::controller::View, col),
                        );
                    return w;
                }
                w = load(w, crate::value::window::WIN_NEXT);
            }
            *gridp = 1;
        }
        ptr::null_mut()
    }
}
unsafe fn inner(gridp: *mut i32, rowp: *mut i32, colp: *mut i32) -> *mut c_void {
    unsafe {
        let _h = viewport();
        let wh = &*crate::host_tables::window();
        let grid = grid_window(gridp, rowp, colp);
        if !grid.is_null() {
            return grid;
        }
        if *gridp > 1 {
            return ptr::null_mut();
        }
        let mut frame = *wh.topframe();
        *rowp -= load::<i32>(*wh.first_win(), crate::value::window::WIN_ROW);
        loop {
            let layout = load::<u8>(frame, crate::value::window::FRAME_LAYOUT);
            if layout == 0 {
                break;
            }
            let row_layout = layout == 1;
            frame = load(frame, crate::value::window::FRAME_CHILD);
            while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                let width = load::<i32>(
                    frame,
                    if row_layout {
                        crate::value::window::FRAME_WIDTH
                    } else {
                        crate::value::window::FRAME_HEIGHT
                    },
                );
                let coordinate = if row_layout { &mut *colp } else { &mut *rowp };
                if *coordinate < width {
                    break;
                }
                *coordinate -= width;
                frame = load(frame, crate::value::window::FRAME_NEXT);
            }
        }
        let candidate = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
        let mut w = *wh.first_win();
        while !w.is_null() {
            if w == candidate {
                *rowp -= load::<i32>(w, crate::value::window::WIN_BAR_HEIGHT);
                return w;
            }
            w = load(w, crate::value::window::WIN_NEXT);
        }
        ptr::null_mut()
    }
}
mouse!(reovim_vcol2col,(w:*mut c_void,n:i32,col:i32,add:*mut i32)->i32,{column(viewport(),w,n,col,add)});
mouse!(reovim_mouse_comp_pos,(w:*mut c_void,row:*mut i32,col:*mut i32,n:*mut i32)->bool,{compose(viewport(),w,row,col,n)});
mouse!(reovim_scroll_line_len,(n:i32)->i32,{line_len(viewport(),n)});
mouse!(reovim_find_longest_lnum,()->i32,{longest(viewport())});
mouse!(reovim_get_mouse_class,(p:*mut u8)->i32,{class(p)});
mouse!(reovim_find_start_of_word,(p:*mut Position)->(),{word_start(p)});
mouse!(reovim_find_end_of_word,(p:*mut Position)->(),{word_end(p)});
mouse!(reovim_mouse_find_grid_win,(grid:*mut i32,row:*mut i32,col:*mut i32)->*mut c_void,{grid_window(grid,row,col)});
mouse!(reovim_mouse_find_win_inner,(grid:*mut i32,row:*mut i32,col:*mut i32)->*mut c_void,{inner(grid,row,col)});
mouse!(reovim_mouse_find_win_outer,(grid:*mut i32,row:*mut i32,col:*mut i32)->*mut c_void,{let w=inner(grid,row,col);if !w.is_null(){*row+=load::<i32>(w,crate::value::window::WIN_ROW_OFFSET);*col+=load::<i32>(w,crate::value::window::WIN_COL_OFFSET);}w});

#[inline(never)]
unsafe fn horizontal(left: i32) -> bool {
    unsafe {
        let h = viewport();
        let w = *(*crate::host_tables::window()).current_win();
        if load::<i32>(w, crate::value::window::WIN_WRAP) != 0
            || load::<i32>(w, crate::value::window::WIN_LEFTCOL) == left
        {
            return false;
        }
        if !crate::foundations::state_retired::entry_virtual_active(w)
            && left > line_len(h, (*position(h, w)).line)
        {
            (*position(h, w)).line = longest(h);
            (*position(h, w)).col = 0;
        }
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        super::reovim_set_leftcol(
            left,
            scratch.as_mut_ptr().cast(),
            crate::host_tables::cursor(),
        )
    }
}
unsafe fn mouse_position(p: *mut Position) -> i32 {
    unsafe {
        let h = viewport();
        let wh = &*crate::host_tables::window();
        let mut grid = *mouse_grid();
        let mut row = *mouse_row();
        let mut col = *mouse_col();
        if row < 0 || col < 0 {
            return 0;
        }
        let w = inner(&mut grid, &mut row, &mut col);
        if w.is_null() {
            return 0;
        }
        let wr = row;
        let wc = col;
        let past = compose(h, w, &mut row, &mut col, &mut (*p).line);
        if !past
            && *load::<*mut u8>(w, crate::cursor::viewport::W_P_STC) != 0
            && (if load::<i32>(w, crate::value::abi_types::WIN_RIGHTLEFT) != 0 {
                wc >= load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col_off(h, w)
            } else {
                wc < col_off(h, w)
            })
        {
            return 0x1000;
        }
        let height = load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT);
        if wr >= height + load::<i32>(w, crate::value::window::WIN_STATUS_HEIGHT) {
            let bottom = *wh.rows() - *wh.command_height() as i32;
            return if *mouse_grid() <= 1
                && *mouse_row() < bottom
                && *mouse_row() >= bottom - crate::value::window::reovim_global_stl_height(wh)
            {
                2
            } else {
                0
            };
        } else if wr >= height {
            return 2;
        }
        if wr < 0 && wr + load::<i32>(w, crate::value::window::WIN_BAR_HEIGHT) >= 0 {
            return 0x800;
        }
        if wc >= load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) {
            return 4;
        }
        if w != *wh.current_win() || past {
            return 0;
        }
        (*p).col = column(h, w, (*p).line, col, &mut (*p).extra);
        1
    }
}
unsafe fn check_grid(col: *mut i32, flags: *mut i32) {
    unsafe {
        let _h = viewport();
        let wh = &*crate::host_tables::window();
        let w = *wh.current_win();
        let mut g = *mouse_grid();
        let mut r = *mouse_row();
        let mut c = *mouse_col();
        if inner(&mut g, &mut r, &mut c) != w
            || load::<i32>(w, crate::value::window::WIN_REDRAW_TYPE) != 0
        {
            return;
        }
        let mut sr = 0;
        let mut sc = 0;
        let grid = crate::grid::controller::grid_adjust(
            field(w, crate::value::window::WIN_GRIDVIEW),
            &mut sr,
            &mut sc,
        );
        if (*grid).handle != g || (*grid).chars.is_null() {
            return;
        }
        r += sr;
        c += sc;
        if r < 0 || r >= (*grid).rows || c < 0 || c >= (*grid).cols {
            return;
        }
        let v = *(*grid)
            .vcols
            .add(*(*grid).line_offset.add(r as usize) + c as usize);
        if v >= 0 {
            *col = v;
        } else if v == -2 {
            *flags |= 0x400;
        } else if v == -3 {
            *flags |= 0x200;
        }
    }
}
mouse!(reovim_setmouse,()->(),{let ui=(&raw const crate::ui::retired::reovim_ui_host).cast();crate::ui::reovim_ui_cursor_shape(ui);crate::ui::reovim_ui_check_mouse(ui);});
mouse!(reovim_is_mouse_key,(key:i32)->bool,{retired::reovim_mouse_keys.contains(&key)});
mouse!(reovim_mouse_model_popup,()->bool,{**mouse_model()==b'p'});
mouse!(reovim_set_mouse_topline,(w:*mut c_void)->(),{retired::orig_topline=load(w,crate::value::window::WIN_TOPLINE);retired::orig_topfill=load(w,crate::value::window::WIN_TOPFILL);});
mouse!(reovim_reset_dragwin,()->(),{retired::dragwin=ptr::null_mut();});
mouse!(reovim_do_mousescroll_horiz,(left:i32)->bool,{horizontal(left)});
mouse!(reovim_get_fpos_of_mouse,(p:*mut Position)->i32,{mouse_position(p)});
mouse!(reovim_mouse_check_grid,(col:*mut i32,flags:*mut i32)->(),{check_grid(col,flags)});

mouse!(reovim_f_getmousepos,(_args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),{
 let v=viewport();let wh=&*crate::host_tables::window();let(mut r,mut c,mut g)=(*mouse_row(),*mouse_col(),*mouse_grid());
 let(mut id,mut wr,mut wc,mut n,mut col,mut add)=(0,0,0,0,0,0);
 crate::value::reovim_tv_dict_alloc_ret(wh.values(),ret);let d=(*ret).data.dict;
 for(key,value)in[(c"screenrow",i64::from(*mouse_row())+1),(c"screencol",i64::from(*mouse_col())+1)]{crate::value::reovim_tv_dict_add_nr(wh.values(),d,key.as_ptr().cast(),key.to_bytes().len(),value);}
 let w=inner(&mut g,&mut r,&mut c);
 if !w.is_null(){let height=load::<i32>(w,crate::value::window::WIN_HEIGHT)+load::<i32>(w,crate::value::window::WIN_HSEP)+load::<i32>(w,crate::value::window::WIN_STATUS_HEIGHT);
  if r<height+*field::<i32>(w,crate::value::window::WIN_BORDER_ADJ).add(2){
   id=load(w,crate::value::window::WIN_HANDLE);wr=r+1+load::<i32>(w,crate::value::window::WIN_ROW_OFFSET);wc=c+1+load::<i32>(w,crate::value::window::WIN_COL_OFFSET);
   if r>=0&&r<load::<i32>(w,crate::value::window::WIN_HEIGHT)&&c>=0&&c<load::<i32>(w,crate::value::window::WIN_WIDTH){compose(v,w,&mut r,&mut c,&mut n);col=column(v,w,n,c,&mut add)+1;}
  }
 }
 for(key,value)in[(c"winid",id),(c"winrow",wr),(c"wincol",wc),(c"line",n),(c"column",col),(c"coladd",add)]{crate::value::reovim_tv_dict_add_nr(wh.values(),d,key.as_ptr().cast(),key.to_bytes().len(),i64::from(value));}
});

pub(crate) unsafe fn mouse_find_win_inner(
    grid: *mut i32,
    row: *mut i32,
    col: *mut i32,
) -> *mut c_void {
    unsafe { reovim_mouse_find_win_inner(grid, row, col, crate::host_tables::mouse()) }
}

pub(crate) unsafe fn setmouse() {
    unsafe { reovim_setmouse(crate::host_tables::mouse()) }
}

//! Screen builtin bounds and UTF-8 traversal are local Rust control.
use super::*;
use crate::value::abi_types::ScreenGrid as Grid;
macro_rules! screen_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native grids and decoded cells follow the screen builtin contracts.
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn coordinates(args: *mut Value) -> (i32, i32) {
    unsafe {
        (
            (crate::value::reovim_tv_get_number_chk(args, ptr::null_mut()) as i32).wrapping_sub(1),
            (crate::value::reovim_tv_get_number_chk(args.add(1), ptr::null_mut()) as i32)
                .wrapping_sub(1),
        )
    }
}
#[inline]
fn grid_in_bounds(grid: &Grid, row: i32, col: i32) -> bool {
    rect_in_bounds(grid.rows, grid.cols, row, col)
}

#[inline]
fn rect_in_bounds(rows: i32, cols: i32, row: i32, col: i32) -> bool {
    row >= 0 && row < rows && col >= 0 && col < cols
}
screen_builtin!(screenchar_adjust,reovim_screenchar_adjust,(h,grid:*mut *mut Grid,row:*mut i32,col:*mut i32)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{funcs_retired::native::msg_scroll_flush();*grid=funcs_retired::native::ui_comp_get_grid_at_coord(*row,*col);*row-= (**grid).comp_row;*col-= (**grid).comp_col;}
});
screen_builtin!(f_screenattr,reovim_f_screenattr,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let(mut row,mut col)=coordinates(args);let mut grid=ptr::null_mut();screenchar_adjust(&mut grid,&mut row,&mut col);(*ret).data.number=if !grid_in_bounds(&*grid,row,col){-1}else{i64::from(*(*grid).attrs.add(*(*grid).line_offset.add(row as usize)+col as usize))};}
});
screen_builtin!(f_screenchar,reovim_f_screenchar,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let(mut row,mut col)=coordinates(args);let mut grid=ptr::null_mut();screenchar_adjust(&mut grid,&mut row,&mut col);(*ret).data.number=if !grid_in_bounds(&*grid,row,col){-1}else{let mut buf=[0u8;33];funcs_retired::native::schar_get(buf.as_mut_ptr(),funcs_retired::native::grid_getchar(grid,row,col,ptr::null_mut()));i64::from(crate::utf8::reovim_utf_ptr2char(buf.as_ptr()))};}
});
screen_builtin!(f_screenchars,reovim_f_screenchars,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let(mut row,mut col)=coordinates(args);let mut grid=ptr::null_mut();screenchar_adjust(&mut grid,&mut row,&mut col);crate::value::reovim_tv_list_alloc_ret(ret,-3);if !grid_in_bounds(&*grid,row,col){return;}let mut buf=[0u8;33];funcs_retired::native::schar_get(buf.as_mut_ptr(),funcs_retired::native::grid_getchar(grid,row,col,ptr::null_mut()));let mut i=0;loop{let p=buf.as_ptr().add(i);let ch=crate::utf8::reovim_utf_ptr2char(p);crate::value::reovim_tv_list_append_number((*ret).data.list,i64::from(ch));i+=crate::utf8::reovim_utf_ptr2len(p) as usize;if buf[i]==0{break;}}}
});
screen_builtin!(f_screenstring,reovim_f_screenstring,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{(*ret).data.string=ptr::null_mut();(*ret).kind=STRING;let(mut row,mut col)=coordinates(args);let mut grid=ptr::null_mut();screenchar_adjust(&mut grid,&mut row,&mut col);if !grid_in_bounds(&*grid,row,col){return;}let mut buf=[0u8;33];funcs_retired::native::schar_get(buf.as_mut_ptr(),funcs_retired::native::grid_getchar(grid,row,col,ptr::null_mut()));(*ret).data.string=crate::allocation::xstrdup(buf.as_ptr());}
});
screen_builtin!(f_screencol,reovim_f_screencol,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=i64::from(funcs_retired::native::ui_current_col()+1)}});
screen_builtin!(f_screenrow,reovim_f_screenrow,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=i64::from(funcs_retired::native::ui_current_row()+1)}});

#[path = "screen_builtins_funcs_retired.rs"]
pub(crate) mod screen_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::rect_in_bounds;

    #[test]
    fn grid_in_bounds_checks_rectangular_limits() {
        assert!(rect_in_bounds(24, 80, 0, 0));
        assert!(rect_in_bounds(24, 80, 23, 79));
        assert!(!rect_in_bounds(24, 80, -1, 0));
        assert!(!rect_in_bounds(24, 80, 0, -1));
        assert!(!rect_in_bounds(24, 80, 24, 0));
        assert!(!rect_in_bounds(24, 80, 0, 80));
    }
}

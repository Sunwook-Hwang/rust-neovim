//! Screen builtin bounds and UTF-8 traversal are local Rust control.
use super::*;
use crate::compositor::Grid;
#[repr(C)]
pub struct ScreenBuiltinHost {
    evaluator: *const EvaluatorHost,
    flush: unsafe extern "C" fn(),
    grid: unsafe extern "C" fn(i32, i32) -> *mut Grid,
    character: unsafe extern "C" fn(*mut Grid, i32, i32, *mut i32) -> u32,
    decode: unsafe extern "C" fn(*mut u8, u32) -> usize,
    current_row: unsafe extern "C" fn() -> i32,
    current_column: unsafe extern "C" fn() -> i32,
}
macro_rules! screen_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&ScreenBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native grids and decoded cells follow the screen builtin contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const ScreenBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &ScreenBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn coordinates(h: &ScreenBuiltinHost, args: *mut Value) -> (i32, i32) {
    unsafe {
        let v = values(h);
        (
            (crate::value::reovim_tv_get_number_chk(v, args, ptr::null_mut()) as i32)
                .wrapping_sub(1),
            (crate::value::reovim_tv_get_number_chk(v, args.add(1), ptr::null_mut()) as i32)
                .wrapping_sub(1),
        )
    }
}
unsafe fn valid(grid: *const Grid, row: i32, col: i32) -> bool {
    unsafe { row >= 0 && row < (*grid).rows && col >= 0 && col < (*grid).cols }
}
screen_builtin!(screenchar_adjust,reovim_screenchar_adjust,(h,grid:*mut *mut Grid,row:*mut i32,col:*mut i32)->(),{
 unsafe{(h.flush)();*grid=(h.grid)(*row,*col);*row-= (**grid).comp_row;*col-= (**grid).comp_col;}
});
screen_builtin!(f_screenattr,reovim_f_screenattr,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let(mut row,mut col)=coordinates(h,args);let mut grid=ptr::null_mut();screenchar_adjust(h,&mut grid,&mut row,&mut col);(*ret).data.number=if !valid(grid,row,col){-1}else{i64::from(*(*grid).attrs.add(*(*grid).line_offset.add(row as usize)+col as usize))};}
});
screen_builtin!(f_screenchar,reovim_f_screenchar,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let(mut row,mut col)=coordinates(h,args);let mut grid=ptr::null_mut();screenchar_adjust(h,&mut grid,&mut row,&mut col);(*ret).data.number=if !valid(grid,row,col){-1}else{let mut buf=[0u8;33];(h.decode)(buf.as_mut_ptr(),(h.character)(grid,row,col,ptr::null_mut()));i64::from(crate::utf8::reovim_utf_ptr2char(buf.as_ptr()))};}
});
screen_builtin!(f_screenchars,reovim_f_screenchars,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let(mut row,mut col)=coordinates(h,args);let mut grid=ptr::null_mut();screenchar_adjust(h,&mut grid,&mut row,&mut col);crate::value::reovim_tv_list_alloc_ret(v,ret,-3);if !valid(grid,row,col){return;}let mut buf=[0u8;33];(h.decode)(buf.as_mut_ptr(),(h.character)(grid,row,col,ptr::null_mut()));let mut i=0;loop{let p=buf.as_ptr().add(i);let ch=crate::utf8::reovim_utf_ptr2char(p);crate::value::reovim_tv_list_append_number(v,(*ret).data.list,i64::from(ch));i+=crate::utf8::reovim_utf_ptr2len(p) as usize;if buf[i]==0{break;}}}
});
screen_builtin!(f_screenstring,reovim_f_screenstring,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);(*ret).data.string=ptr::null_mut();(*ret).kind=STRING;let(mut row,mut col)=coordinates(h,args);let mut grid=ptr::null_mut();screenchar_adjust(h,&mut grid,&mut row,&mut col);if !valid(grid,row,col){return;}let mut buf=[0u8;33];(h.decode)(buf.as_mut_ptr(),(h.character)(grid,row,col,ptr::null_mut()));let size=garray::string_len(buf.as_ptr())+1;let text=(v.malloc)(size).cast::<u8>();ptr::copy_nonoverlapping(buf.as_ptr(),text,size);(*ret).data.string=text;}
});
screen_builtin!(f_screencol,reovim_f_screencol,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=i64::from((h.current_column)()+1)}});
screen_builtin!(f_screenrow,reovim_f_screenrow,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=i64::from((h.current_row)()+1)}});
crate::foundations::layout!(
    reovim_screen_builtin_layout,
    ScreenBuiltinHost {
        evaluator,
        flush,
        grid,
        character,
        decode,
        current_row,
        current_column
    },
    Grid {
        handle,
        chars,
        attrs,
        vcols,
        line_offset,
        dirty_col,
        rows,
        cols,
        valid,
        throttled,
        blending,
        mouse_enabled,
        zindex,
        comp_row,
        comp_col,
        comp_width,
        comp_height,
        comp_index,
        comp_disabled,
        pending_comp_index_update
    }
);

#[path = "screen_builtins_funcs_retired.rs"]
pub(crate) mod screen_builtins_funcs_retired;

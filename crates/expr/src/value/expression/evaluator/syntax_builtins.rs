//! Syntax builtin dispatch and result traversal use native syntax lookup primitives.
#![allow(non_snake_case)]
#[allow(unused_imports)]
use self::syntax_builtins_funcs_retired::*;
use super::*;
const WINDOW: *const *mut u8 = curwin.get().cast_const().cast();
const BUFFER: *const *mut u8 = curbuf.get().cast_const().cast();
const OFFSETS: [usize; 3] = [8, 1128, 272];
const ATTRIBUTES: [i32; 15] = [
    0x8000, 0x02, 0x10000, 0x200, 0x20000, 0x01, 0x04, 0x400, 0x80, 0x40, 0x08, 0x10, 0x28, 0x18,
    0x20,
];
const CONCEAL: i32 = 0x20000;
macro_rules! syntax_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  #[allow(non_snake_case)]
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native syntax state, option offsets and builtin values remain live across callbacks.
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn string(tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(tv, buf);
        if p.is_null() {
            crate::value::host::empty()
        } else {
            p
        }
    }
}
unsafe fn location(args: *mut Value) -> (i32, i32) {
    unsafe {
        (
            crate::value::expression::reovim_tv_get_lnum(args),
            (crate::value::reovim_tv_get_number_chk(args.add(1), ptr::null_mut()) as i32)
                .wrapping_sub(1),
        )
    }
}
unsafe fn in_lines(line: i32) -> bool {
    unsafe { line >= 1 && line <= *(*BUFFER).add(OFFSETS[0]).cast::<i32>() }
}
syntax_builtin!(f_synID,reovim_f_synID,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
 unsafe{let(line,col)=location(args);let mut error=false;let trans=crate::value::reovim_tv_get_number_chk(args.add(2),&mut error) as i32;let id=if !error && in_lines(line) && col>=0 && col<funcs_retired::native::ml_get_len(line){funcs_retired::native::syn_get_id((*WINDOW).cast(),line,col,trans,ptr::null_mut(),0)}else{0};(*ret).data.number=i64::from(id);}
});
/// Pure Safe Rust classification of the `{what}` argument to `synIDattr()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynAttrQuery {
    Color,
    Name,
    AttrFlag(usize),
    Unknown,
}

/// Pure Safe Rust parser for `synIDattr()`'s `{what}` selector using bounds-checked byte indexing.
pub fn classify_syn_attr_query(what: &[u8]) -> SynAttrQuery {
    let lower = |i: usize| what.get(i).map_or(0, u8::to_ascii_lowercase);
    match lower(0) {
        b'b' => {
            if lower(1) == b'g' {
                SynAttrQuery::Color
            } else {
                SynAttrQuery::AttrFlag(usize::from(lower(1) != b'l'))
            }
        }
        b'c' => SynAttrQuery::AttrFlag(2),
        b'd' => SynAttrQuery::AttrFlag(3),
        b'o' => SynAttrQuery::AttrFlag(4),
        b'f' => SynAttrQuery::Color,
        b'i' => SynAttrQuery::AttrFlag(if lower(1) == b'n' { 5 } else { 6 }),
        b'n' => {
            if lower(1) == b'o' {
                SynAttrQuery::AttrFlag(7)
            } else {
                SynAttrQuery::Name
            }
        }
        b'r' => SynAttrQuery::AttrFlag(5),
        b's' => {
            if lower(1) == b'p' {
                SynAttrQuery::Color
            } else if lower(1) == b't' && lower(2) == b'r' {
                SynAttrQuery::AttrFlag(8)
            } else {
                SynAttrQuery::AttrFlag(9)
            }
        }
        b'u' => {
            if what.len() >= 9 {
                let idx = if lower(5) == b'l' {
                    10
                } else if lower(5) != b'd' {
                    11
                } else if lower(6) != b'o' {
                    12
                } else if lower(7) == b'u' {
                    13
                } else {
                    14
                };
                SynAttrQuery::AttrFlag(idx)
            } else {
                SynAttrQuery::Color
            }
        }
        _ => SynAttrQuery::Unknown,
    }
}

syntax_builtin!(f_synIDattr,reovim_f_synIDattr,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{
  let id=crate::value::reovim_tv_get_number_chk(args,ptr::null_mut()) as i32;
  let mut whatbuf=[0u8;65];
  let what=string(args.add(1),whatbuf.as_mut_ptr());
  let mode=if (*args.add(2)).kind!=UNKNOWN{let mut buf=[0u8;65];let ch=(*string(args.add(2),buf.as_mut_ptr())).to_ascii_lowercase();if matches!(ch,b'c'|b'g'){i32::from(ch)}else{0}}else if funcs_retired::native::ui_rgb_attached(){i32::from(b'g')}else{i32::from(b'c')};
  let what_bytes = core::ffi::CStr::from_ptr(what.cast()).to_bytes();
  let result = match classify_syn_attr_query(what_bytes) {
   SynAttrQuery::Color => funcs_retired::native::highlight_color(id, what, mode),
   SynAttrQuery::Name => syntax_builtins_funcs_retired::reovim_syntax_builtin_name(id.wrapping_sub(1)),
   SynAttrQuery::AttrFlag(flag) => funcs_retired::native::highlight_has_attr(id, ATTRIBUTES[flag], mode),
   SynAttrQuery::Unknown => ptr::null(),
  };
  (*ret).kind=STRING;(*ret).data.string=if result.is_null(){ptr::null_mut()}else{let size=garray::string_len(result)+1;let p=crate::allocation::xmalloc(size).cast::<u8>();ptr::copy_nonoverlapping(result,p,size);p};
 }
});
syntax_builtin!(f_synIDtrans,reovim_f_synIDtrans,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let id=crate::value::reovim_tv_get_number_chk(args,ptr::null_mut()) as i32;(*ret).data.number=i64::from(if id>0{funcs_retired::native::syn_get_final_id(id)}else{0});}
});
syntax_builtin!(f_synconcealed,reovim_f_synconcealed,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut flags=0;let mut matchid=0;(*ret).kind=LIST;(*ret).data.list=ptr::null_mut();let(line,col)=location(args);let mut text=[0u8;65];
  if in_lines(line) && col>=0 && col<=funcs_retired::native::ml_get_len(line) && *(*WINDOW).add(OFFSETS[1]).cast::<i64>()>0{funcs_retired::native::syn_get_id((*WINDOW).cast(),line,col,0,ptr::null_mut(),0);flags=funcs_retired::native::get_syntax_info(&mut matchid);
   if flags&CONCEAL!=0 && *(*WINDOW).add(OFFSETS[1]).cast::<i64>()<3{let mut ch=funcs_retired::native::schar_from_char(funcs_retired::native::syn_get_sub_char());if ch==0 && *(*WINDOW).add(OFFSETS[1]).cast::<i64>()==1{let fallback=*(*WINDOW).add(OFFSETS[2]).cast::<u32>();ch=if fallback==0{u32::from(b' ')}else{fallback};}
if ch!=0{funcs_retired::native::schar_get(text.as_mut_ptr(),ch);}}
  }crate::value::reovim_tv_list_alloc_ret(ret,3);let list=(*ret).data.list;crate::value::reovim_tv_list_append_number(list,i64::from(flags&CONCEAL!=0));crate::value::reovim_tv_list_append_string(list,text.as_ptr(),-1);crate::value::reovim_tv_list_append_number(list,i64::from(matchid));
 }
});
syntax_builtin!(f_synstack,reovim_f_synstack,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{(*ret).kind=LIST;(*ret).data.list=ptr::null_mut();let(line,col)=location(args);if in_lines(line) && col>=0 && col<=funcs_retired::native::ml_get_len(line){crate::value::reovim_tv_list_alloc_ret(ret,-3);funcs_retired::native::syn_get_id((*WINDOW).cast(),line,col,0,ptr::null_mut(),1);let mut i=0;loop{let id=funcs_retired::native::syn_get_stack_item(i);i+=1;if id<0{break;}crate::value::reovim_tv_list_append_number((*ret).data.list,i64::from(id));}}}
});

#[path = "syntax_builtins_funcs_retired.rs"]
pub(crate) mod syntax_builtins_funcs_retired;

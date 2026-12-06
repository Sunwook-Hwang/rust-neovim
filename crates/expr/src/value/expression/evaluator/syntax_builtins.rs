//! Syntax builtin dispatch and result traversal use native syntax lookup primitives.
#![allow(non_snake_case)]
#[allow(unused_imports)]
use self::syntax_builtins_funcs_retired::*;
use super::*;
const WINDOW: *const *mut u8 = (&raw const curwin).cast();
const BUFFER: *const *mut u8 = (&raw const curbuf).cast();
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
syntax_builtin!(f_synIDattr,reovim_f_synIDattr,(h,args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let id=crate::value::reovim_tv_get_number_chk(args,ptr::null_mut()) as i32;let mut whatbuf=[0u8;65];let what=string(args.add(1),whatbuf.as_mut_ptr());let mode=if (*args.add(2)).kind!=UNKNOWN{let mut buf=[0u8;65];let ch=(*string(args.add(2),buf.as_mut_ptr())).to_ascii_lowercase();if matches!(ch,b'c'|b'g'){i32::from(ch)}else{0}}else if funcs_retired::native::ui_rgb_attached(){i32::from(b'g')}else{i32::from(b'c')};
  let lower=|i:usize|(*what.add(i)).to_ascii_lowercase();let mut flag=None;let mut result=ptr::null();match lower(0){
   b'b'=>{if lower(1)==b'g'{result=funcs_retired::native::highlight_color(id,what,mode);}else{flag=Some(if lower(1)==b'l'{0}else{1});}},b'c'=>flag=Some(2),b'd'=>flag=Some(3),b'o'=>flag=Some(4),b'f'=>result=funcs_retired::native::highlight_color(id,what,mode),b'i'=>flag=Some(if lower(1)==b'n'{5}else{6}),b'n'=>{if lower(1)==b'o'{flag=Some(7);}else{result=syntax_builtins_funcs_retired::reovim_syntax_builtin_name(id.wrapping_sub(1));}},b'r'=>flag=Some(5),
   b's'=>{if lower(1)==b'p'{result=funcs_retired::native::highlight_color(id,what,mode);}else if lower(1)==b't' && lower(2)==b'r'{flag=Some(8);}else{flag=Some(9);}},
   b'u'=>{if garray::string_len(what)>=9{flag=Some(if lower(5)==b'l'{10}else if lower(5)!=b'd'{11}else if lower(6)!=b'o'{12}else if lower(7)==b'u'{13}else{14});}else{result=funcs_retired::native::highlight_color(id,what,mode);}},_=>{}
  }if let Some(flag)=flag{result=funcs_retired::native::highlight_has_attr(id,ATTRIBUTES[flag],mode);}(*ret).kind=STRING;(*ret).data.string=if result.is_null(){ptr::null_mut()}else{let size=garray::string_len(result)+1;let p=crate::allocation::xmalloc(size).cast::<u8>();ptr::copy_nonoverlapping(result,p,size);p};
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

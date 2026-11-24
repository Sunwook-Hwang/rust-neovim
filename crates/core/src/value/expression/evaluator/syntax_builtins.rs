//! Syntax builtin dispatch and result traversal use native syntax lookup primitives.
use super::*;
#[repr(C)]
pub struct SyntaxBuiltinHost {
    evaluator: *const EvaluatorHost,
    window: *const *mut u8,
    buffer: *const *mut u8,
    offsets: [usize; 3],
    attributes: [i32; 15],
    conceal: i32,
    line_length: unsafe extern "C" fn(i32) -> i32,
    id: unsafe extern "C" fn(*mut u8, i32, i32, i32, *mut bool, i32) -> i32,
    info: unsafe extern "C" fn(*mut i32) -> i32,
    sub_char: unsafe extern "C" fn() -> i32,
    from_char: unsafe extern "C" fn(i32) -> u32,
    decode: unsafe extern "C" fn(*mut u8, u32) -> usize,
    stack: unsafe extern "C" fn(i32) -> i32,
    final_id: unsafe extern "C" fn(i32) -> i32,
    rgb: unsafe extern "C" fn() -> bool,
    color: unsafe extern "C" fn(i32, *const u8, i32) -> *const u8,
    attribute: unsafe extern "C" fn(i32, i32, i32) -> *const u8,
    name: unsafe extern "C" fn(i32) -> *const u8,
}
macro_rules! syntax_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  #[allow(non_snake_case)]
  unsafe fn $name($h:&SyntaxBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native syntax state, option offsets and builtin values remain live across callbacks.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const SyntaxBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &SyntaxBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn string(h: &SyntaxBuiltinHost, tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(h), tv, buf);
        if p.is_null() { values(h).empty } else { p }
    }
}
unsafe fn location(h: &SyntaxBuiltinHost, args: *mut Value) -> (i32, i32) {
    unsafe {
        (
            crate::value::expression::reovim_tv_get_lnum((*h.evaluator).expression, args),
            (crate::value::reovim_tv_get_number_chk(values(h), args.add(1), ptr::null_mut())
                as i32)
                .wrapping_sub(1),
        )
    }
}
unsafe fn in_lines(h: &SyntaxBuiltinHost, line: i32) -> bool {
    unsafe { line >= 1 && line <= *(*h.buffer).add(h.offsets[0]).cast::<i32>() }
}
syntax_builtin!(f_synID,reovim_f_synID,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let(line,col)=location(h,args);let mut error=false;let trans=crate::value::reovim_tv_get_number_chk(values(h),args.add(2),&mut error) as i32;let id=if !error && in_lines(h,line) && col>=0 && col<(h.line_length)(line){(h.id)(*h.window,line,col,trans,ptr::null_mut(),0)}else{0};(*ret).data.number=i64::from(id);}
});
syntax_builtin!(f_synIDattr,reovim_f_synIDattr,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let id=crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()) as i32;let mut whatbuf=[0u8;65];let what=string(h,args.add(1),whatbuf.as_mut_ptr());let mode=if (*args.add(2)).kind!=UNKNOWN{let mut buf=[0u8;65];let ch=(*string(h,args.add(2),buf.as_mut_ptr())).to_ascii_lowercase();if matches!(ch,b'c'|b'g'){i32::from(ch)}else{0}}else if (h.rgb)(){i32::from(b'g')}else{i32::from(b'c')};
  let lower=|i:usize|(*what.add(i)).to_ascii_lowercase();let mut flag=None;let mut result=ptr::null();match lower(0){
   b'b'=>{if lower(1)==b'g'{result=(h.color)(id,what,mode);}else{flag=Some(if lower(1)==b'l'{0}else{1});}},b'c'=>flag=Some(2),b'd'=>flag=Some(3),b'o'=>flag=Some(4),b'f'=>result=(h.color)(id,what,mode),b'i'=>flag=Some(if lower(1)==b'n'{5}else{6}),b'n'=>{if lower(1)==b'o'{flag=Some(7);}else{result=(h.name)(id.wrapping_sub(1));}},b'r'=>flag=Some(5),
   b's'=>{if lower(1)==b'p'{result=(h.color)(id,what,mode);}else if lower(1)==b't' && lower(2)==b'r'{flag=Some(8);}else{flag=Some(9);}},
   b'u'=>{if garray::string_len(what)>=9{flag=Some(if lower(5)==b'l'{10}else if lower(5)!=b'd'{11}else if lower(6)!=b'o'{12}else if lower(7)==b'u'{13}else{14});}else{result=(h.color)(id,what,mode);}},_=>{}
  }if let Some(flag)=flag{result=(h.attribute)(id,h.attributes[flag],mode);}(*ret).kind=STRING;(*ret).data.string=if result.is_null(){ptr::null_mut()}else{let size=garray::string_len(result)+1;let p=(v.malloc)(size).cast::<u8>();ptr::copy_nonoverlapping(result,p,size);p};
 }
});
syntax_builtin!(f_synIDtrans,reovim_f_synIDtrans,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let id=crate::value::reovim_tv_get_number_chk(values(h),args,ptr::null_mut()) as i32;(*ret).data.number=i64::from(if id>0{(h.final_id)(id)}else{0});}
});
syntax_builtin!(f_synconcealed,reovim_f_synconcealed,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let mut flags=0;let mut matchid=0;(*ret).kind=LIST;(*ret).data.list=ptr::null_mut();let(line,col)=location(h,args);let mut text=[0u8;65];
  if in_lines(h,line) && col>=0 && col<=(h.line_length)(line) && *(*h.window).add(h.offsets[1]).cast::<i64>()>0{(h.id)(*h.window,line,col,0,ptr::null_mut(),0);flags=(h.info)(&mut matchid);
   if flags&h.conceal!=0 && *(*h.window).add(h.offsets[1]).cast::<i64>()<3{let mut ch=(h.from_char)((h.sub_char)());if ch==0 && *(*h.window).add(h.offsets[1]).cast::<i64>()==1{let fallback=*(*h.window).add(h.offsets[2]).cast::<u32>();ch=if fallback==0{u32::from(b' ')}else{fallback};}
if ch!=0{(h.decode)(text.as_mut_ptr(),ch);}}
  }crate::value::reovim_tv_list_alloc_ret(v,ret,3);let list=(*ret).data.list;crate::value::reovim_tv_list_append_number(v,list,i64::from(flags&h.conceal!=0));crate::value::reovim_tv_list_append_string(v,list,text.as_ptr(),-1);crate::value::reovim_tv_list_append_number(v,list,i64::from(matchid));
 }
});
syntax_builtin!(f_synstack,reovim_f_synstack,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);(*ret).kind=LIST;(*ret).data.list=ptr::null_mut();let(line,col)=location(h,args);if in_lines(h,line) && col>=0 && col<=(h.line_length)(line){crate::value::reovim_tv_list_alloc_ret(v,ret,-3);(h.id)(*h.window,line,col,0,ptr::null_mut(),1);let mut i=0;loop{let id=(h.stack)(i);i+=1;if id<0{break;}crate::value::reovim_tv_list_append_number(v,(*ret).data.list,i64::from(id));}}}
});
crate::foundations::layout!(
    reovim_syntax_builtin_layout,
    SyntaxBuiltinHost {
        evaluator,
        window,
        buffer,
        offsets,
        attributes,
        conceal,
        line_length,
        id,
        info,
        sub_char,
        from_char,
        decode,
        stack,
        final_id,
        rgb,
        color,
        attribute,
        name
    }
);

#[path = "syntax_builtins_funcs_retired.rs"]
pub(crate) mod syntax_builtins_funcs_retired;

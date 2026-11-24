//! Register builtins own argument decoding, value construction and temporary strings.
use super::*;
use crate::value::expression::text::{self, TextHost};
#[repr(C)]
pub struct RegisterHost {
    evaluator: *const EvaluatorHost,
    text: *const TextHost,
    vim_register: i32,
    flags: [i32; 2],
    motions: [i32; 4],
    contents: unsafe extern "C" fn(i32, i32) -> *mut c_void,
    register_type: unsafe extern "C" fn(i32, *mut i32) -> i32,
    format_type: unsafe extern "C" fn(i32, i32, *mut u8, usize),
    unnamed_name: unsafe extern "C" fn() -> i32,
    executing: *const i32,
    recording: *const i32,
    recorded: *const i32,
    write_list: unsafe extern "C" fn(i32, *mut *mut u8, bool, i32, i32),
    write_string: unsafe extern "C" fn(i32, *const u8, isize, bool, i32, i32),
    select_yank: unsafe extern "C" fn(i32),
    previous: unsafe extern "C" fn(i8) -> bool,
}
macro_rules! register{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&RegisterHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native register services and values obey builtin and allocation ownership contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const RegisterHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &RegisterHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn duplicate(h: &RegisterHost, p: *const u8) -> *mut u8 {
    unsafe {
        let size = garray::string_len(p) + 1;
        let out = (values(h).malloc)(size).cast::<u8>();
        ptr::copy_nonoverlapping(p, out, size);
        out
    }
}
unsafe fn dictionary_string(
    h: &RegisterHost,
    d: *mut Dict,
    key: *const u8,
    buf: *mut u8,
) -> *mut u8 {
    unsafe { crate::value::reovim_tv_dict_get_string(values(h), d, key, false, buf) }
}
register!(getreg_get_regname,reovim_getreg_get_regname,(h,args:*mut Value)->i32,{
 unsafe{let mut buf=[0u8;65];let name=if (*args).kind!=UNKNOWN{let p=crate::value::reovim_tv_get_string_buf_chk(values(h),args,buf.as_mut_ptr());if p.is_null(){return 0;}p}else{let p=crate::value::reovim_tv_get_string_buf_chk(values(h),ptr::addr_of_mut!((*(*h.evaluator).variable_slot(h.vim_register)).value),buf.as_mut_ptr());if p.is_null(){values(h).empty}else{p}};if *name==0{i32::from(b'"')}else{i32::from(*name)}}
});
register!(f_getreg,reovim_f_getreg,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let mut expression=0;let mut as_list=false;let name=getreg_get_regname(h,args);if name==0{return;}
  if (*args).kind!=UNKNOWN && (*args.add(1)).kind!=UNKNOWN{let mut error=false;expression=crate::value::reovim_tv_get_number_chk(v,args.add(1),&mut error) as i32;if !error && (*args.add(2)).kind!=UNKNOWN{as_list=crate::value::reovim_tv_get_number_chk(v,args.add(2),&mut error)!=0;}
if error{return;}}
  let flags=if expression!=0{h.flags[0]}else{0};if as_list{(*ret).kind=LIST;let mut list=(h.contents)(name,flags|h.flags[1]).cast::<List>();if list.is_null(){list=crate::value::reovim_tv_list_alloc(v,0);}(*ret).data.list=list;(*list).refs+=1;}else{(*ret).kind=STRING;(*ret).data.string=(h.contents)(name,flags).cast();}
 }
});
register!(f_getregtype,reovim_f_getregtype,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let name=getreg_get_regname(h,args);if name==0{return;}let mut width=0;let mut buf=[0u8;67];let kind=(h.register_type)(name,&mut width);(h.format_type)(kind,width,buf.as_mut_ptr(),67);(*ret).data.string=duplicate(h,buf.as_ptr());}
});
register!(get_yank_type,reovim_get_yank_type,(h,cursor:*mut *mut u8,kind:*mut i32,width:*mut i32)->i32,{
 unsafe{let mut p=*cursor;match *p{b'v'|b'c'=>*kind=h.motions[0],b'V'|b'l'=>*kind=h.motions[1],b'b'|22=>{*kind=h.motions[2];if (*p.add(1)).is_ascii_digit(){p=p.add(1);*width=text::reovim_getdigits_int(h.text,&mut p,false,0)-1;p=p.sub(1);}},_=>return 0};*cursor=p;1}
});
register!(f_getreginfo,reovim_f_getreginfo,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let mut name=getreg_get_regname(h,args);if name==0{return;}
if name==i32::from(b'@'){name=i32::from(b'"');}crate::value::reovim_tv_dict_alloc_ret(v,ret);let dict=(*ret).data.dict;let list=(h.contents)(name,h.flags[0]|h.flags[1]).cast::<List>();if list.is_null(){return;}crate::value::reovim_tv_dict_add_list(v,dict,c"regcontents".as_ptr().cast(),11,list);
  let mut buf=[0u8;67];let mut width=0;let kind=(h.register_type)(name,&mut width);if kind==h.motions[1]{buf[0]=b'V';}else if kind==h.motions[0]{buf[0]=b'v';}else if kind==h.motions[2]{buf[0]=22;let number=width.wrapping_add(1);let mut digits=[0u8;11];let mut end=digits.len();let mut magnitude=number.unsigned_abs();loop{end-=1;digits[end]=b'0'+(magnitude%10) as u8;magnitude/=10;if magnitude==0{break;}}if number<0{end-=1;digits[end]=b'-';}buf[1..1+digits.len()-end].copy_from_slice(&digits[end..]);}else if kind==h.motions[3]{std::process::abort();}
  crate::value::reovim_tv_dict_add_str_len(v,dict,c"regtype".as_ptr().cast(),7,buf.as_ptr(),-1);buf[0]=(h.unnamed_name)() as u8;buf[1]=0;if name==i32::from(b'"'){crate::value::reovim_tv_dict_add_str_len(v,dict,c"points_to".as_ptr().cast(),9,buf.as_ptr(),-1);}else{crate::value::reovim_tv_dict_add_bool(v,dict,c"isunnamed".as_ptr().cast(),9,i32::from(name==i32::from(buf[0])));}
 }
});
register!(return_register,reovim_return_register,(h,name:i32,ret:*mut Value)->(),{
 unsafe{let buf=[name as u8,0];(*ret).kind=STRING;(*ret).data.string=duplicate(h,buf.as_ptr());}
});
register!(f_reg_executing,reovim_f_reg_executing,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;return_register(h,*h.executing,ret)}});
register!(f_reg_recording,reovim_f_reg_recording,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;return_register(h,*h.recording,ret)}});
register!(f_reg_recorded,reovim_f_reg_recorded,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;return_register(h,*h.recorded,ret)}});
register!(f_setreg,reovim_f_setreg,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let v=values(h);let mut append=false;let mut width=-1;let mut kind=h.motions[3];(*ret).data.number=1;let mut namebuf=[0u8;65];let nameptr=crate::value::reovim_tv_get_string_buf_chk(v,args,namebuf.as_mut_ptr());if nameptr.is_null(){return;}let mut name=*nameptr as i8;if name==0 || name==b'@' as i8{name=b'"' as i8;}
  let mut contents=ptr::null();let mut point=0i8;let mut typebuf=[0u8;65];let mut pointbuf=[0u8;65];
  if (*args.add(1)).kind==DICT{let d=(*args.add(1)).data.dict;if d.is_null() || (*d).table.used==0{let mut lines=[ptr::null_mut();2];(h.write_list)(i32::from(name),lines.as_mut_ptr(),false,h.motions[3],-1);return;}
   let item=crate::value::reovim_tv_dict_find(v,d,c"regcontents".as_ptr().cast(),-1);if !item.is_null(){contents=ptr::addr_of!((*item).value);}
   let mut option=dictionary_string(h,d,c"regtype".as_ptr().cast(),typebuf.as_mut_ptr());if !option.is_null(){let ok=get_yank_type(h,&mut option,&mut kind,&mut width);if ok==0 || *option.add(1)!=0{(v.string_error)(c"E475: Invalid value for argument %s".as_ptr().cast(),c"value".as_ptr().cast());return;}}
   if name==b'"' as i8{option=dictionary_string(h,d,c"points_to".as_ptr().cast(),pointbuf.as_mut_ptr());if !option.is_null(){point=*option as i8;name=point;}}else if crate::value::reovim_tv_dict_get_number_def(v,d,c"isunnamed".as_ptr().cast(),0)!=0{point=name;}
  }else{contents=args.add(1);}
  let mut set_unnamed=false;if (*args.add(2)).kind!=UNKNOWN{if kind!=h.motions[3]{(v.string_error)(c"E118: Too many arguments for function: %s".as_ptr().cast(),c"setreg".as_ptr().cast());return;}let mut optionbuf=[0u8;65];let mut option=crate::value::reovim_tv_get_string_buf_chk(v,args.add(2),optionbuf.as_mut_ptr()).cast_mut();if option.is_null(){return;}while *option!=0{match *option{b'a'|b'A'=>append=true,b'u'|b'"'=>set_unnamed=true,_=>{get_yank_type(h,&mut option,&mut kind,&mut width);}}option=option.add(1);}}
  if !contents.is_null() && (*contents).kind==LIST{let list=(*contents).data.list;let len=if list.is_null(){0}else{(*list).len} as usize;let lines=(v.malloc)(core::mem::size_of::<*mut u8>()*((len+1)*2)).cast::<*mut u8>();let mut output=lines;let allocated=lines.add(len+2);let mut next_allocated=allocated;let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};let mut failed=false;
   while !item.is_null(){let mut buf=[0u8;65];let text=crate::value::reovim_tv_get_string_buf_chk(v,ptr::addr_of!((*item).value),buf.as_mut_ptr());*output=text.cast_mut();if text.is_null(){failed=true;break;}
if text==buf.as_ptr(){*next_allocated=duplicate(h,text);*output= *next_allocated;next_allocated=next_allocated.add(1);}output=output.add(1);item=(*item).next;}
   if !failed{*output=ptr::null_mut();(h.write_list)(i32::from(name),lines,append,kind,width);}while next_allocated>allocated{next_allocated=next_allocated.sub(1);(v.free)((*next_allocated).cast());}(v.free)(lines.cast());
  }else if !contents.is_null(){let mut buf=[0u8;65];let text=crate::value::reovim_tv_get_string_buf_chk(v,contents,buf.as_mut_ptr());if text.is_null(){return;}(h.write_string)(i32::from(name),text,garray::string_len(text) as isize,append,kind,width);}
  if point!=0{(h.select_yank)(i32::from(point));}(*ret).data.number=0;if set_unnamed{(h.previous)(name);}
 }
});
crate::foundations::layout!(
    reovim_register_builtin_layout,
    RegisterHost {
        evaluator,
        text,
        vim_register,
        flags,
        motions,
        contents,
        register_type,
        format_type,
        unnamed_name,
        executing,
        recording,
        recorded,
        write_list,
        write_string,
        select_yank,
        previous
    }
);

#[path = "registers_funcs_retired.rs"]
pub(crate) mod registers_funcs_retired;

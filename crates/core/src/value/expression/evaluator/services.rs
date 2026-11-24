//! Dialog and library builtin argument control leaves platform calls at the host boundary.
use super::*;
const DIALOG_TYPES: [i32; 5] = [0, 1, 4, 3, 2];
macro_rules! service {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native values and platform services follow pinned builtin argument contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn values() -> &'static ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
service!(f_confirm,reovim_f_confirm,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values();let mut msgbuf=[0u8;65];let mut buttonbuf=[0u8;65];let mut typebuf=[0u8;65];let mut buttons=ptr::null();let mut default=1;let mut kind=DIALOG_TYPES[0];let mut error=false;let message=crate::value::reovim_tv_get_string_buf_chk(v,args,msgbuf.as_mut_ptr());if message.is_null(){error=true;}
  if (*args.add(1)).kind!=UNKNOWN{buttons=crate::value::reovim_tv_get_string_buf_chk(v,args.add(1),buttonbuf.as_mut_ptr());if buttons.is_null(){error=true;}
if (*args.add(2)).kind!=UNKNOWN{default=crate::value::reovim_tv_get_number_chk(v,args.add(2),&mut error) as i32;if (*args.add(3)).kind!=UNKNOWN{let type_string=crate::value::reovim_tv_get_string_buf_chk(v,args.add(3),typebuf.as_mut_ptr());if type_string.is_null(){error=true;}else{kind=match (*type_string).to_ascii_uppercase(){b'E'=>DIALOG_TYPES[1],b'Q'=>DIALOG_TYPES[2],b'I'=>DIALOG_TYPES[3],b'W'=>DIALOG_TYPES[4],b'G'=>DIALOG_TYPES[0],_=>kind};}}}}
  if buttons.is_null() || *buttons==0{buttons=crate::value::typval_retired::reovim_value_translate(c"&Ok".as_ptr().cast());}
if !error{(*ret).data.number=i64::from(services_funcs_retired::reovim_service_dialog(kind,message,buttons,default));}
 }
});
service!(libcall_common,reovim_libcall_common,(h,args:*mut Value,ret:*mut Value,output_kind:i32)->(),{
 unsafe{let _v=values();(*ret).kind=output_kind;if output_kind!=NUMBER{(*ret).data.string=ptr::null_mut();}
if vars::retired::reovim_evaluator_host.secure(){return;}
if (*args).kind!=STRING || (*args.add(1)).kind!=STRING{return;}
  let library=(*args).data.string;let function=(*args.add(1)).data.string;let string=if (*args.add(2)).kind==STRING{(*args.add(2)).data.string}else{ptr::null_mut()};let input=(*args.add(2)).data.number as i32;let output=if output_kind==STRING{ptr::addr_of_mut!((*ret).data.string)}else{ptr::null_mut()};let mut number=0;
  if !funcs_retired::native::os_libcall(library,function,string,input,output,&mut number){(crate::value::typval_retired::reovim_value_string_error)(c"E364: Library call failed for \"%s()\"".as_ptr().cast(),function);return;}
if output_kind==NUMBER{(*ret).data.number=i64::from(number);}
 }
});
service!(f_libcall,reovim_f_libcall,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{libcall_common(args,ret,STRING)}});
service!(f_libcallnr,reovim_f_libcallnr,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{libcall_common(args,ret,NUMBER)}});

#[path = "services_funcs_retired.rs"]
pub(crate) mod services_funcs_retired;

//! Dialog and library builtin argument control leaves platform calls at the host boundary.
use super::*;
#[repr(C)]
pub struct ServiceBuiltinHost {
    evaluator: *const EvaluatorHost,
    dialog_types: [i32; 5],
    dialog: unsafe extern "C" fn(i32, *const u8, *const u8, i32) -> i32,
    library:
        unsafe extern "C" fn(*const u8, *const u8, *const u8, i32, *mut *mut u8, *mut i32) -> bool,
}
macro_rules! service {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&ServiceBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native values and platform services follow pinned builtin argument contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const ServiceBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &ServiceBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
service!(f_confirm,reovim_f_confirm,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let mut msgbuf=[0u8;65];let mut buttonbuf=[0u8;65];let mut typebuf=[0u8;65];let mut buttons=ptr::null();let mut default=1;let mut kind=h.dialog_types[0];let mut error=false;let message=crate::value::reovim_tv_get_string_buf_chk(v,args,msgbuf.as_mut_ptr());if message.is_null(){error=true;}
  if (*args.add(1)).kind!=UNKNOWN{buttons=crate::value::reovim_tv_get_string_buf_chk(v,args.add(1),buttonbuf.as_mut_ptr());if buttons.is_null(){error=true;}
if (*args.add(2)).kind!=UNKNOWN{default=crate::value::reovim_tv_get_number_chk(v,args.add(2),&mut error) as i32;if (*args.add(3)).kind!=UNKNOWN{let type_string=crate::value::reovim_tv_get_string_buf_chk(v,args.add(3),typebuf.as_mut_ptr());if type_string.is_null(){error=true;}else{kind=match (*type_string).to_ascii_uppercase(){b'E'=>h.dialog_types[1],b'Q'=>h.dialog_types[2],b'I'=>h.dialog_types[3],b'W'=>h.dialog_types[4],b'G'=>h.dialog_types[0],_=>kind};}}}}
  if buttons.is_null() || *buttons==0{buttons=(v.translate_text)(c"&Ok".as_ptr().cast());}
if !error{(*ret).data.number=i64::from((h.dialog)(kind,message,buttons,default));}
 }
});
service!(libcall_common,reovim_libcall_common,(h,args:*mut Value,ret:*mut Value,output_kind:i32)->(),{
 unsafe{let v=values(h);(*ret).kind=output_kind;if output_kind!=NUMBER{(*ret).data.string=ptr::null_mut();}
if (*h.evaluator).secure(){return;}
if (*args).kind!=STRING || (*args.add(1)).kind!=STRING{return;}
  let library=(*args).data.string;let function=(*args.add(1)).data.string;let string=if (*args.add(2)).kind==STRING{(*args.add(2)).data.string}else{ptr::null_mut()};let input=(*args.add(2)).data.number as i32;let output=if output_kind==STRING{ptr::addr_of_mut!((*ret).data.string)}else{ptr::null_mut()};let mut number=0;
  if !(h.library)(library,function,string,input,output,&mut number){(v.string_error)(c"E364: Library call failed for \"%s()\"".as_ptr().cast(),function);return;}
if output_kind==NUMBER{(*ret).data.number=i64::from(number);}
 }
});
service!(f_libcall,reovim_f_libcall,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{libcall_common(h,args,ret,STRING)}});
service!(f_libcallnr,reovim_f_libcallnr,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{libcall_common(h,args,ret,NUMBER)}});
crate::foundations::layout!(
    reovim_service_builtin_layout,
    ServiceBuiltinHost {
        evaluator,
        dialog_types,
        dialog,
        library
    }
);

#[path = "services_funcs_retired.rs"]
pub(crate) mod services_funcs_retired;

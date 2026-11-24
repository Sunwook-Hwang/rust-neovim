//! Environment builtins preserve duplicate precedence and OS allocation ownership.
use super::*;
#[repr(C)]
pub struct EnvironmentHost {
    evaluator: *const EvaluatorHost,
    microsoft: bool,
    xdg_types: [i32; 7],
    separator: i8,
}
macro_rules! environment {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  #[allow(unused_variables)]
  unsafe fn $name($h:&EnvironmentHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native values, OS environment services and allocations obey builtin contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const EnvironmentHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &EnvironmentHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn duplicate(h: &EnvironmentHost, text: *const u8, len: usize) -> *mut u8 {
    unsafe {
        let p = (values(h).malloc)(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, len);
        *p.add(len) = 0;
        p
    }
}
unsafe fn string(h: &EnvironmentHost, tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(h), tv, buf);
        if p.is_null() { values(h).empty } else { p }
    }
}
environment!(f_environ,reovim_f_environ,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let _=args;let v=values(h);crate::value::reovim_tv_dict_alloc_ret(v,ret);let size=funcs_retired::native::os_get_fullenv_size();let env=(v.malloc)(core::mem::size_of::<*mut u8>()*(size+1)).cast::<*mut u8>();*env.add(size)=ptr::null_mut();funcs_retired::native::os_copy_fullenv(env,size);
  for i in (0..size).rev(){let text=*env.add(i);let mut end=text.add(usize::from(*text==b'='));while *end!=0 && *end!=b'='{end=end.add(1);}assert_eq!(*end,b'=');let len=end.offset_from(text);assert!(len>0);let value=end.add(1);let saved=*end;*end=0;
   let key=if h.microsoft{environment_funcs_retired::reovim_environment_uppercase(text)}else{duplicate(h,text,len as usize)};*end=saved;
   if !crate::value::reovim_tv_dict_find(v,(*ret).data.dict,key,len).is_null(){(v.free)(key.cast());continue;}
   crate::value::reovim_tv_dict_add_str_len(v,(*ret).data.dict,key,len as usize,value,-1);(v.free)(key.cast());
  }funcs_retired::native::os_free_fullenv(env);
 }
});
environment!(f_getenv,reovim_f_getenv,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut buf=[0u8;65];let p=(*h.evaluator).getenv(string(h,args,buf.as_mut_ptr()));if p.is_null(){(*ret).kind=SPECIAL;(*ret).data.small=0;}else{(*ret).data.string=p;(*ret).kind=STRING;}}
});
environment!(f_setenv,reovim_f_setenv,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;let mut namebuf=[0u8;65];let mut valuebuf=[0u8;65];let name=string(h,args,namebuf.as_mut_ptr());if (*h.evaluator).secure(){return;}
if (*args.add(1)).kind==SPECIAL && (*args.add(1)).data.small==0{funcs_retired::native::vim_unsetenv_ext(name);}else{funcs_retired::native::vim_setenv_ext(name,string(h,args.add(1),valuebuf.as_mut_ptr()));}}
});
environment!(get_xdg_var_list,reovim_xdg_var_list,(h,kind:i32,ret:*mut Value)->(),{
 unsafe{let v=values(h);let list=crate::value::reovim_tv_list_alloc(v,-2);(*ret).kind=LIST;(*ret).data.list=list;(*list).refs+=1;let dirs=environment_funcs_retired::reovim_environment_xdg(kind);if dirs.is_null(){return;}let mut cursor=ptr::null();let app=environment_funcs_retired::reovim_environment_app(false);
  loop{let mut len=0;let mut dir=ptr::null();cursor=funcs_retired::native::vim_env_iter(h.separator,dirs,cursor,&mut dir,&mut len);if !dir.is_null() && len>0{let entry=funcs_retired::native::concat_fnames_realloc(duplicate(h,dir,len),app,true);crate::value::reovim_tv_list_append_allocated_string(v,list,entry);}
if cursor.is_null(){break;}}(v.free)(dirs.cast());
 }
});
environment!(f_stdpath,reovim_f_stdpath,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let mut buf=[0u8;65];let key=crate::value::reovim_tv_get_string_buf_chk(values(h),args,buf.as_mut_ptr());if key.is_null(){return;}
  match std::ffi::CStr::from_ptr(key.cast()).to_bytes(){
   b"config"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(h.xdg_types[0]),b"data"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(h.xdg_types[1]),b"cache"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(h.xdg_types[2]),b"state"|b"log"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(h.xdg_types[3]),b"run"=>(*ret).data.string=environment_funcs_retired::reovim_environment_xdg(h.xdg_types[4]),b"config_dirs"=>get_xdg_var_list(h,h.xdg_types[5],ret),b"data_dirs"=>get_xdg_var_list(h,h.xdg_types[6],ret),_=>(values(h).string_error)(c"E6100: \"%s\" is not a valid stdpath".as_ptr().cast(),key),
  }
 }
});
environment!(f_hostname,reovim_f_hostname,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=args;let mut buf=[0u8;256];funcs_retired::native::os_get_hostname(buf.as_mut_ptr(),256);(*ret).kind=STRING;(*ret).data.string=duplicate(h,buf.as_ptr(),garray::string_len(buf.as_ptr()));}
});
environment!(f_getpid,reovim_f_getpid,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=funcs_retired::native::os_get_pid();}});
environment!(f_localtime,reovim_f_localtime,(h,args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=environment_funcs_retired::reovim_environment_time();}});
crate::foundations::layout!(
    reovim_environment_layout,
    EnvironmentHost {
        evaluator,
        microsoft,
        xdg_types,
        separator
    }
);

environment!(list2proftime,reovim_list2proftime,(h,arg:*mut Value,time:*mut u64)->i32,{
 unsafe{if (*arg).kind!=LIST{return 0;}let list=(*arg).data.list;if list.is_null() || (*list).len!=2{return 0;}let mut error=false;let high=crate::value::reovim_tv_list_find_nr(values(h),list,0,&mut error) as i32;let low=crate::value::reovim_tv_list_find_nr(values(h),list,1,&mut error) as i32;if error{return 0;}
  let mut bytes=[0u8;8];bytes[..4].copy_from_slice(&low.to_ne_bytes());bytes[4..].copy_from_slice(&high.to_ne_bytes());*time=u64::from_ne_bytes(bytes);1
 }
});
environment!(f_reltime,reovim_f_reltime,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let mut result=0;if (*args).kind==UNKNOWN{result=funcs_retired::native::profile_start();}else if (*args.add(1)).kind==UNKNOWN{if list2proftime(h,args,&mut result)==0{return;}result=funcs_retired::native::profile_end(result);}else{let mut start=0;if list2proftime(h,args,&mut start)==0 || list2proftime(h,args.add(1),&mut result)==0{return;}result=result.wrapping_sub(start);}
  let bytes=result.to_ne_bytes();let low=i32::from_ne_bytes(bytes[..4].try_into().unwrap());let high=i32::from_ne_bytes(bytes[4..].try_into().unwrap());crate::value::reovim_tv_list_alloc_ret(values(h),ret,2);crate::value::reovim_tv_list_append_number(values(h),(*ret).data.list,i64::from(high));crate::value::reovim_tv_list_append_number(values(h),(*ret).data.list,i64::from(low));
 }
});
environment!(f_reltimestr,reovim_f_reltimestr,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let mut time=0;if list2proftime(h,args,&mut time)==1{let text=funcs_retired::native::profile_msg(time);(*ret).data.string=duplicate(h,text,garray::string_len(text));}}
});
environment!(f_reltimefloat,reovim_f_reltimefloat,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).kind=FLOAT;(*ret).data.float=0.0;let mut time=0;if list2proftime(h,args,&mut time)==1{(*ret).data.float=(time as i64) as f64/1_000_000_000.0;}}
});

#[path = "environment_funcs_retired.rs"]
pub(crate) mod environment_funcs_retired;

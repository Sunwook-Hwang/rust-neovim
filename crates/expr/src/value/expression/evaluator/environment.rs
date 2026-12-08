//! Environment builtins preserve duplicate precedence and OS allocation ownership.
#[allow(unused_imports)]
use self::environment_funcs_retired::*;
use super::*;
const MICROSOFT: bool = cfg!(windows);
const XDG_TYPES: [i32; 7] = [0, 1, 2, 3, 4, 5, 6];
const SEPARATOR: i8 = if cfg!(windows) {
    b';' as i8
} else {
    b':' as i8
};
macro_rules! environment {
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  #[allow(unused_variables)]
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native values, OS environment services and allocations obey builtin contracts.
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn duplicate(text: *const u8, len: usize) -> *mut u8 {
    unsafe {
        let p = crate::allocation::xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, len);
        *p.add(len) = 0;
        p
    }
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
/// Pure Safe Rust split of a `KEY=VALUE` environment string into `(key, value)` slices.
/// Preserves leading `=` on Windows drive-current-directory entries (e.g. `=C:=C:\`).
pub fn split_env_entry_bytes(entry: &[u8]) -> Option<(&[u8], &[u8])> {
    let search_start = usize::from(entry.first() == Some(&b'='));
    let rel = entry.get(search_start..)?.iter().position(|&b| b == b'=')?;
    let eq = search_start + rel;
    if eq == 0 {
        return None;
    }
    Some((&entry[..eq], &entry[eq + 1..]))
}

environment!(f_environ, reovim_f_environ, (args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: Caller passes valid `ret`; `os_copy_fullenv` populates `size` NUL-terminated entries.
    unsafe {
        let _ = args;
        crate::value::reovim_tv_dict_alloc_ret(ret);
        let size = funcs_retired::native::os_get_fullenv_size();
        let env = crate::allocation::xmalloc(core::mem::size_of::<*mut u8>() * (size + 1))
            .cast::<*mut u8>();
        *env.add(size) = ptr::null_mut();
        funcs_retired::native::os_copy_fullenv(env, size);
        for i in (0..size).rev() {
            let text = *env.add(i);
            let entry = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
            let Some((key_bytes, val_bytes)) = split_env_entry_bytes(entry) else {
                continue;
            };
            let len = key_bytes.len();
            let value = text.add(len + 1);
            let saved = *text.add(len);
            *text.add(len) = 0;
            let key = if MICROSOFT {
                environment_funcs_retired::reovim_environment_uppercase(text)
            } else {
                duplicate(text, len)
            };
            *text.add(len) = saved;
            if !crate::value::reovim_tv_dict_find((*ret).data.dict, key, len as isize).is_null() {
                crate::allocation::xfree(key.cast());
                continue;
            }
            let _ = val_bytes;
            crate::value::reovim_tv_dict_add_str_len((*ret).data.dict, key, len, value, -1);
            crate::allocation::xfree(key.cast());
        }
        funcs_retired::native::os_free_fullenv(env);
    }
});
environment!(f_getenv,reovim_f_getenv,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let mut buf=[0u8;65];let p=crate::value::expression::evaluator::eval_host::getenv(string(args,buf.as_mut_ptr()));if p.is_null(){(*ret).kind=SPECIAL;(*ret).data.small=0;}else{(*ret).data.string=p;(*ret).kind=STRING;}}
});
environment!(f_setenv,reovim_f_setenv,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let _=ret;let mut namebuf=[0u8;65];let mut valuebuf=[0u8;65];let name=string(args,namebuf.as_mut_ptr());if crate::value::expression::evaluator::eval_host::secure(){return;}
if (*args.add(1)).kind==SPECIAL && (*args.add(1)).data.small==0{funcs_retired::native::vim_unsetenv_ext(name);}else{funcs_retired::native::vim_setenv_ext(name,string(args.add(1),valuebuf.as_mut_ptr()));}}
});
environment!(get_xdg_var_list,reovim_xdg_var_list,(kind:i32,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{let list=crate::value::reovim_tv_list_alloc(-2);(*ret).kind=LIST;(*ret).data.list=list;(*list).refs+=1;let dirs=environment_funcs_retired::reovim_environment_xdg(kind);if dirs.is_null(){return;}let mut cursor=ptr::null();let app=environment_funcs_retired::reovim_environment_app(false);
  loop{let mut len=0;let mut dir=ptr::null();cursor=funcs_retired::native::vim_env_iter(SEPARATOR,dirs,cursor,&mut dir,&mut len);if !dir.is_null() && len>0{let entry=funcs_retired::native::concat_fnames_realloc(duplicate(dir,len),app,true);crate::value::reovim_tv_list_append_allocated_string(list,entry);}
if cursor.is_null(){break;}}crate::allocation::xfree(dirs.cast());
 }
});
environment!(f_stdpath,reovim_f_stdpath,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let mut buf=[0u8;65];let key=crate::value::reovim_tv_get_string_buf_chk(args,buf.as_mut_ptr());if key.is_null(){return;}
  match std::ffi::CStr::from_ptr(key.cast()).to_bytes(){
   b"config"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(XDG_TYPES[0]),b"data"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(XDG_TYPES[1]),b"cache"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(XDG_TYPES[2]),b"state"|b"log"=>(*ret).data.string=environment_funcs_retired::reovim_environment_home(XDG_TYPES[3]),b"run"=>(*ret).data.string=environment_funcs_retired::reovim_environment_xdg(XDG_TYPES[4]),b"config_dirs"=>get_xdg_var_list(XDG_TYPES[5],ret),b"data_dirs"=>get_xdg_var_list(XDG_TYPES[6],ret),_=>(crate::value::typval_retired::reovim_value_string_error)(c"E6100: \"%s\" is not a valid stdpath".as_ptr().cast(),key),
  }
 }
});
environment!(f_hostname,reovim_f_hostname,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=args;let mut buf=[0u8;256];funcs_retired::native::os_get_hostname(buf.as_mut_ptr(),256);(*ret).kind=STRING;(*ret).data.string=duplicate(buf.as_ptr(),garray::string_len(buf.as_ptr()));}
});
environment!(f_getpid,reovim_f_getpid,(args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=funcs_retired::native::os_get_pid();}});
environment!(f_localtime,reovim_f_localtime,(args:*mut Value,ret:*mut Value)->(),{unsafe{let _=args;(*ret).data.number=environment_funcs_retired::reovim_environment_time();}});

/// Pure Safe Rust conversion between Vimscript's `[high, low]` reltime pair and `u64` nanoseconds.
#[inline]
pub fn proftime_from_words(high: i32, low: i32) -> u64 {
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&low.to_ne_bytes());
    bytes[4..].copy_from_slice(&high.to_ne_bytes());
    u64::from_ne_bytes(bytes)
}

/// Pure Safe Rust inverse of [`proftime_from_words`]: returns `(high, low)`.
#[inline]
pub fn proftime_to_words(time: u64) -> (i32, i32) {
    let bytes = time.to_ne_bytes();
    let low = i32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let high = i32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    (high, low)
}

/// Pure Safe Rust conversion from `proftime_T` nanoseconds to floating-point seconds.
#[inline]
pub fn proftime_to_seconds(time: u64) -> f64 {
    (time as i64) as f64 / 1_000_000_000.0
}

environment!(list2proftime,reovim_list2proftime,(arg:*mut Value,time:*mut u64)->i32,{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if (*arg).kind!=LIST{return 0;}let list=(*arg).data.list;if list.is_null() || (*list).len!=2{return 0;}let mut error=false;let high=crate::value::reovim_tv_list_find_nr(list,0,&mut error) as i32;let low=crate::value::reovim_tv_list_find_nr(list,1,&mut error) as i32;if error{return 0;}
  *time=proftime_from_words(high,low);1
 }
});
environment!(f_reltime,reovim_f_reltime,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
 unsafe{let mut result=0;if (*args).kind==UNKNOWN{result=funcs_retired::native::profile_start();}else if (*args.add(1)).kind==UNKNOWN{if list2proftime(args,&mut result)==0{return;}result=funcs_retired::native::profile_end(result);}else{let mut start=0;if list2proftime(args,&mut start)==0 || list2proftime(args.add(1),&mut result)==0{return;}result=result.wrapping_sub(start);}
  let (high,low)=proftime_to_words(result);crate::value::reovim_tv_list_alloc_ret(ret,2);crate::value::reovim_tv_list_append_number((*ret).data.list,i64::from(high));crate::value::reovim_tv_list_append_number((*ret).data.list,i64::from(low));
 }
});
environment!(f_reltimestr,reovim_f_reltimestr,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
 unsafe{(*ret).kind=STRING;(*ret).data.string=ptr::null_mut();let mut time=0;if list2proftime(args,&mut time)==1{let text=funcs_retired::native::profile_msg(time);(*ret).data.string=duplicate(text,garray::string_len(text));}}
});
environment!(f_reltimefloat,reovim_f_reltimefloat,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
 unsafe{(*ret).kind=FLOAT;(*ret).data.float=0.0;let mut time=0;if list2proftime(args,&mut time)==1{(*ret).data.float=proftime_to_seconds(time);}}
});

#[path = "environment_funcs_retired.rs"]
pub(crate) mod environment_funcs_retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_env_entry_handles_plain_and_windows_drive_keys() {
        assert_eq!(
            split_env_entry_bytes(b"HOME=/Users/dev"),
            Some((b"HOME".as_slice(), b"/Users/dev".as_slice()))
        );
        assert_eq!(
            split_env_entry_bytes(b"EMPTY="),
            Some((b"EMPTY".as_slice(), b"".as_slice()))
        );
        assert_eq!(
            split_env_entry_bytes(b"=C:=C:\\work"),
            Some((b"=C:".as_slice(), b"C:\\work".as_slice()))
        );
        assert_eq!(split_env_entry_bytes(b"NOEQUALS"), None);
        assert_eq!(split_env_entry_bytes(b"="), None);
    }
}

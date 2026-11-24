//! Environment-derived option defaults retain Native allocation ownership.
use super::*;
#[repr(C)]
pub struct InitialHost {
    pub base: *const OptionHost,
    pub shell: *mut *mut u8,
    pub help_language: *mut *mut u8,
    pub file_encoding: *mut *mut u8,
    pub help_index: i32,
    pub shell_index: i32,
    pub backup_index: i32,
    pub cdpath_index: i32,
    pub os_environment: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub locale_encoding: unsafe extern "C" fn() -> *mut u8,
    pub prefix_compare: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    pub separator: *const u8,
    pub temporary: *const u8,
    pub path_flags: u32,
    pub slash: *const i32,
    pub separator_normal: *mut u8,
    pub separator_other: *mut u8,
    pub separator_string: *mut u8,
    pub buffer_adjust: Option<unsafe extern "C" fn()>,
    pub argument_adjust: Option<unsafe extern "C" fn()>,
    pub scripts_adjust: Option<unsafe extern "C" fn()>,
}
macro_rules! initial {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$s:ident,$h:ident,$body:block)=>{
        /// # Safety
        /// Native storage, returned environment ownership and platform services obey the original contracts.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const InitialHost)->$ret {
            unsafe {let $s=&*host;let $h=&*$s.base;$body}
        }
    };
}
unsafe fn shell_contains(s: &InitialHost, needle: &[u8]) -> bool {
    unsafe {
        let name = crate::paths::retired::entry_path_tail(*s.shell);
        bytes(name).windows(needle.len()).any(|part| part == needle)
    }
}
initial!(reovim_csh_like_shell,()->i32,s,h,{let _=h;i32::from(shell_contains(s,b"csh"))});
initial!(reovim_fish_like_shell,()->bool,s,h,{let _=h;shell_contains(s,b"fish")});
initial!(reovim_is_tty_option,(name:*const u8)->bool,s,h,{let _=s;!reovim_find_tty_option_end(name,h).is_null()});
initial!(reovim_did_set_shellslash,()->*const u8,s,h,{
    let _=h;let slash=*s.slash!=0;
    *s.separator_normal=if slash {b'/'}else{b'\\'};
    *s.separator_other=if slash {b'\\'}else{b'/'};
    *s.separator_string= *s.separator_normal;
    s.buffer_adjust.unwrap_unchecked()();s.argument_adjust.unwrap_unchecked()();s.scripts_adjust.unwrap_unchecked()();ptr::null()
});
initial!(reovim_set_helplang_default,(language:*const u8)->(),s,h,{
    if language.is_null() {return;}
    let length=bytes(language).len();
    if length<2 || lifecycle::reovim_option_was_set(s.help_index,h.table) {return;}
    free_option(h,*s.help_language);
    let text=duplicate_option_text(h,core::slice::from_raw_parts(language,length));*s.help_language=text;
    if (s.prefix_compare)(text,c"zh_".as_ptr().cast(),3)==0 && length>=5 {
        *text=(*text.add(3)).to_ascii_lowercase();*text.add(1)=(*text.add(4)).to_ascii_lowercase();
    }else if *text==b'C' {*text=b'e';*text.add(1)=b'n';}
    *text.add(2)=0;
});
initial!(reovim_set_init_default_shell,()->(),s,h,{
    let shell=(s.os_environment)(c"SHELL".as_ptr().cast());
    if !shell.is_null() {
        let source=bytes(shell);
        if source.contains(&b' ') {
            let text=((*(*h.windows).values).malloc)(source.len()+3).cast::<u8>();
            *text=b'"';ptr::copy_nonoverlapping(source.as_ptr(),text.add(1),source.len());*text.add(source.len()+1)=b'"';*text.add(source.len()+2)=0;
            lifecycle::reovim_set_string_default(s.shell_index,text,true,h.table);
        }else {lifecycle::reovim_set_string_default(s.shell_index,shell,false,h.table);}
        ((*(*h.windows).values).free)(shell.cast());
    }
});
initial!(reovim_set_init_default_cdpath,()->(),s,h,{
    let value=crate::options::retired::vim_getenv(c"CDPATH".as_ptr().cast());
    if value.is_null() {return;}
    let source=bytes(value);let text=((*(*h.windows).values).malloc)(source.len()*2+2).cast::<u8>();*text=b',';let mut length=1;
    for &character in source {
        if crate::paths::reovim_path_list_separator(character as i32,s.path_flags) {*text.add(length)=b',';length+=1;}
        else {if matches!(character,b' '|b',') {*text.add(length)=b'\\';length+=1;}*text.add(length)=character;length+=1;}
    }
    *text.add(length)=0;
    lifecycle::reovim_change_option_default(s.cdpath_index,OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:length}}},h.table);
    ((*(*h.windows).values).free)(value.cast());
});
initial!(reovim_set_init_default_backupskip,()->(),s,h,{
    let mut output=vec![0u8];let mut item=Vec::new();
    for index in 0..4 {
        let temporary=index==0;
        let value=if temporary {s.temporary.cast_mut()} else {crate::options::retired::vim_getenv([c"TMPDIR",c"TEMP",c"TMP"][index-1].as_ptr().cast())};
        if !value.is_null() && *value!=0 {
            let source=bytes(value);
            let trailing=!temporary && crate::paths::reovim_path_after_separator(value,value.add(source.len()),s.path_flags)!=0;
            item.clear();item.reserve(source.len()+3);item.extend_from_slice(source);
            if !trailing {item.extend_from_slice(bytes(s.separator));}
            item.push(b'*');let length=item.len();item.push(0);
            let flags=load::<u32>(option_ptr(h,s.backup_index),super::OPTION_FLAGS);
            if reovim_find_dup_item(output.as_ptr(),item.as_ptr(),length,flags,h).is_null() {
                output.pop();if !output.is_empty() {output.push(b',');}output.extend_from_slice(&item);
            }
        }
        if !temporary {((*(*h.windows).values).free)(value.cast());}
    }
    drop(item);
    if output.len()>1 {
        let text=duplicate_option_text(h,&output[..output.len()-1]);lifecycle::reovim_set_string_default(s.backup_index,text,true,h.table);
    }
});
initial!(reovim_set_init_expand_env,()->(),s,h,{
    let _=s;
    for index in 0..super::OPTION_COUNT as i32 {
        let option=option_ptr(h,index);let flags=load::<u32>(option,super::OPTION_FLAGS);
        if flags&2!=0 {continue;}
        let variable=load::<*mut c_void>(option,h.option_var);
        let text=if flags&(1<<15)!=0 && !variable.is_null() {crate::options::retired::translate(*variable.cast::<*const u8>()).cast_mut()}else{reovim_option_expand(index,ptr::null(),h)};
        if !text.is_null() {
            let copied=duplicate_option_text(h,bytes(text));let size=bytes(copied).len();reovim_set_option_varp(index,variable,OptionValue{kind:2,data:OptionData{string:OptionString{data:copied,size}}},true,h);
            let copied=duplicate_option_text(h,bytes(text));let size=bytes(copied).len();lifecycle::reovim_change_option_default(index,OptionValue{kind:2,data:OptionData{string:OptionString{data:copied,size}}},h.table);
        }
    }
});
initial!(reovim_set_init_fenc_default,()->(),s,h,{
    let encoding=(s.locale_encoding)();*s.file_encoding=if encoding.is_null() {duplicate_option_text(h,b"utf-8")}else{encoding};
});
crate::foundations::layout!(
    reovim_option_initial_layout,
    InitialHost {
        base,
        shell,
        help_language,
        file_encoding,
        help_index,
        shell_index,
        backup_index,
        cdpath_index,
        os_environment,
        locale_encoding,
        prefix_compare,
        separator,
        temporary,
        path_flags,
        slash,
        separator_normal,
        separator_other,
        separator_string,
        buffer_adjust,
        argument_adjust,
        scripts_adjust
    }
);

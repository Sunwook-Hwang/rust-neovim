//! Environment-derived option defaults retain Native allocation ownership.
use super::*;

// Batch 24 z2: former `InitialHost` scalar fields, initialized in `option_retired.rs`.
/// `kOptHelplang`
pub(crate) const HELP_INDEX: i32 = ids::K_OPT_HELPLANG;
/// `kOptShell`
pub(crate) const SHELL_INDEX: i32 = ids::K_OPT_SHELL;
/// `kOptBackupskip`
pub(crate) const BACKUP_INDEX: i32 = ids::K_OPT_BACKUPSKIP;
/// `kOptCdpath`
pub(crate) const CDPATH_INDEX: i32 = ids::K_OPT_CDPATH;
/// 1: UNIX, 2: BACKSLASH_IN_FILENAME, 4: MSWIN.
pub(crate) const PATH_FLAGS: u32 = reovim_base::paths::HOST_PATH_FLAGS;
const SEPARATOR: *const u8 = if cfg!(windows) {
    c"\\".as_ptr().cast()
} else {
    c"/".as_ptr().cast()
};
const TEMPORARY: *const u8 = if cfg!(target_os = "macos") {
    c"/private/tmp".as_ptr().cast()
} else if cfg!(unix) {
    c"/tmp".as_ptr().cast()
} else {
    ptr::null()
};
fn shell_contains(needle: &[u8]) -> bool {
    // SAFETY: Main-thread read of the initialized NUL-terminated `'shell'` global `p_sh`.
    unsafe {
        let name = crate::paths::retired::entry_path_tail(
            *crate::startup::globals_retired::p_sh
                .get()
                .cast::<*mut u8>(),
        );
        bytes(name).windows(needle.len()).any(|part| part == needle)
    }
}
pub extern "C" fn reovim_csh_like_shell() -> i32 {
    i32::from(shell_contains(b"csh"))
}
pub extern "C" fn reovim_fish_like_shell() -> bool {
    shell_contains(b"fish")
}
option_cb!(reovim_is_tty_option,(name:*const u8)->bool,{!reovim_find_tty_option_end(name).is_null()});
option_cb!(reovim_did_set_shellslash,()->*const u8,{
    // buf_adjust / alist_adjust / scripts_adjust (BACKSLASH_IN_FILENAME) were `NULL` host
    // entries: Windows is not built, so this is never reached (as before).
    core::hint::unreachable_unchecked()
});
option_cb!(reovim_set_helplang_default,(language:*const u8)->(),{
    if language.is_null() || lifecycle::reovim_option_was_set(HELP_INDEX) { return; }
    let Some(code) = parse::normalize_helplang(bytes(language)) else { return; };
    let help_language = crate::startup::globals_retired::p_hlg.get().cast::<*mut u8>();
    free_option(*help_language);
    *help_language = duplicate_option_text(&code);
});
option_cb!(reovim_set_init_default_shell,()->(),{
    let shell=crate::environment::access::reovim_os_getenv(c"SHELL".as_ptr().cast());
    if !shell.is_null() {
        let source=bytes(shell);
        if source.contains(&b' ') {
            let text=crate::allocation::xmalloc(source.len()+3).cast::<u8>();
            *text=b'"';ptr::copy_nonoverlapping(source.as_ptr(),text.add(1),source.len());*text.add(source.len()+1)=b'"';*text.add(source.len()+2)=0;
            lifecycle::reovim_set_string_default(SHELL_INDEX,text,true);
        }else {lifecycle::reovim_set_string_default(SHELL_INDEX,shell,false);}
        crate::allocation::xfree(shell.cast());
    }
});
option_cb!(reovim_set_init_default_cdpath,()->(),{
    let value=crate::options::retired::vim_getenv(c"CDPATH".as_ptr().cast());
    if value.is_null() {return;}
    let source=bytes(value);let text=crate::allocation::xmalloc(source.len()*2+2).cast::<u8>();*text=b',';let mut length=1;
    for &character in source {
        if crate::paths::reovim_path_list_separator(character as i32,PATH_FLAGS) {*text.add(length)=b',';length+=1;}
        else {if matches!(character,b' '|b',') {*text.add(length)=b'\\';length+=1;}*text.add(length)=character;length+=1;}
    }
    *text.add(length)=0;
    lifecycle::reovim_change_option_default(CDPATH_INDEX,OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:length}}});
    crate::allocation::xfree(value.cast());
});
option_cb!(reovim_set_init_default_backupskip,()->(),{
    let mut output=vec![0u8];let mut item=Vec::new();
    for index in 0..4 {
        let temporary=index==0;
        let value=if temporary {TEMPORARY.cast_mut()} else {crate::options::retired::vim_getenv([c"TMPDIR",c"TEMP",c"TMP"][index-1].as_ptr().cast())};
        if !value.is_null() && *value!=0 {
            let source=bytes(value);
            let trailing=!temporary && crate::paths::reovim_path_after_separator(value,value.add(source.len()),PATH_FLAGS)!=0;
            item.clear();item.reserve(source.len()+3);item.extend_from_slice(source);
            if !trailing {item.extend_from_slice(bytes(SEPARATOR));}
            item.push(b'*');let length=item.len();item.push(0);
            let flags=load::<u32>(lifecycle::reovim_get_option(BACKUP_INDEX),super::OPTION_FLAGS);
            if reovim_find_dup_item(output.as_ptr(),item.as_ptr(),length,flags).is_null() {
                output.pop();if !output.is_empty() {output.push(b',');}output.extend_from_slice(&item);
            }
        }
        if !temporary {crate::allocation::xfree(value.cast());}
    }
    drop(item);
    if output.len()>1 {
        let text=duplicate_option_text(&output[..output.len()-1]);lifecycle::reovim_set_string_default(BACKUP_INDEX,text,true);
    }
});
option_cb!(reovim_set_init_expand_env,()->(),{
    for index in 0..super::OPTION_COUNT as i32 {
        let option=lifecycle::reovim_get_option(index);let flags=load::<u32>(option,super::OPTION_FLAGS);
        if flags&2!=0 {continue;}
        let variable=load::<*mut c_void>(option,super::OPTION_VAR);
        let text=if flags&(1<<15)!=0 && !variable.is_null() {crate::options::retired::translate(*variable.cast::<*const u8>()).cast_mut()}else{reovim_option_expand(index,ptr::null())};
        if !text.is_null() {
            let copied=duplicate_option_text(bytes(text));let size=bytes(copied).len();reovim_set_option_varp(index,variable,OptionValue{kind:2,data:OptionData{string:OptionString{data:copied,size}}},true);
            let copied=duplicate_option_text(bytes(text));let size=bytes(copied).len();lifecycle::reovim_change_option_default(index,OptionValue{kind:2,data:OptionData{string:OptionString{data:copied,size}}});
        }
    }
});
/// Sets `fenc_default` from the locale's encoding, `"utf-8"` when it names none.
pub fn set_init_fenc_default() {
    let encoding = crate::value::mbyte::enc_locale_bytes().unwrap_or_else(|| b"utf-8".to_vec());
    reovim_base::editor_globals::FENC_DEFAULT.replace(std::ffi::CString::new(encoding).ok());
}

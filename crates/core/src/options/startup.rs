//! Startup and teardown controllers preserve Native service and ownership order.
use super::*;
#[repr(C)]
pub struct StartupHost {
    pub initial: *const initial::InitialHost,
    pub indices: *const i32,
    pub buffer_initialized: usize,
    pub buffer_sentinels: *const usize,
    pub window_value: *mut i64,
    pub language_map: unsafe extern "C" fn(),
    pub state_path: unsafe extern "C" fn(*const u8, usize, bool) -> *mut u8,
    pub runtime_path: unsafe extern "C" fn(bool) -> *mut u8,
    pub reallocate: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    pub spell_chartab: unsafe extern "C" fn(),
    pub environment_exists: unsafe extern "C" fn(*const u8, bool) -> bool,
    pub save_file_format: unsafe extern "C" fn(*mut c_void),
    pub language_init: unsafe extern "C" fn(),
    pub message_language: unsafe extern "C" fn() -> *mut u8,
    pub gettext_codeset: Option<unsafe extern "C" fn()>,
    pub runtime_log: unsafe extern "C" fn(),

    pub invocation_tail: unsafe extern "C" fn(*const u8, *mut usize) -> *const u8,
    pub filename_compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub free_operator: Option<unsafe extern "C" fn()>,
    pub free_tag: Option<unsafe extern "C" fn()>,
    pub free_find: Option<unsafe extern "C" fn()>,
    pub clear_strings: *const *mut *mut u8,
}
macro_rules! startup {
    ($name:ident,($($arg:ident:$typ:ty),*),$s:ident,$a:ident,$h:ident,$body:block)=>{
        /// # Safety
        /// Native host storage and services obey the original startup/teardown contracts.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const StartupHost) {
            unsafe {let $s=&*host;let $a=&*$s.initial;let $h=&*$a.base;$body}
        }
    };
}
startup!(reovim_set_init_1,(clean:bool),s,a,h,{
    (s.language_map)();
    lifecycle::reovim_alloc_options_default(h.table);
    initial::reovim_set_init_default_shell(s.initial);
    initial::reovim_set_init_default_backupskip(s.initial);
    initial::reovim_set_init_default_cdpath(s.initial);
    let backup=(s.state_path)(c"backup".as_ptr().cast(),2,true);let length=bytes(backup).len();
    let backup=(s.reallocate)(backup.cast(),length+3).cast::<u8>();
    ptr::copy(backup,backup.add(2),length+1);ptr::copy_nonoverlapping(b".,".as_ptr(),backup,2);
    lifecycle::reovim_set_string_default(*s.indices,backup,true,h.table);
    for (slot,name) in [(1,c"view"),(2,c"swap"),(3,c"undo")] {
        let value=(s.state_path)(name.as_ptr().cast(),2,true);
        lifecycle::reovim_set_string_default(*s.indices.add(slot),value,true,h.table);
    }
    let runtime=(s.runtime_path)(clean);
    if !runtime.is_null() {
        lifecycle::reovim_set_string_default(*s.indices.add(4),runtime,true,h.table);
        lifecycle::reovim_set_string_default(*s.indices.add(5),runtime,false,h.table);
    }
    reovim_set_options_default(0,h);
    let w=&*h.windows;
    *field::<bool>(*w.current_buf,s.buffer_initialized)=true;
    for index in 0..3 {*field::<i32>(*w.current_buf,*s.buffer_sentinels.add(index)) = -1;}
    *field::<i64>(*w.current_buf,super::BUFFER_UNDOLEVELS) = -123456;
    reovim_check_buf_options(*w.current_buf,h);
    lifecycle::reovim_check_win_options(*w.current_win,h.table);
    reovim_check_options(h);
    crate::value::window::reovim_last_status(false,h.windows);
    reovim_didset_options(h);
    (s.spell_chartab)();
    initial::reovim_set_init_expand_env(s.initial);
    if (s.environment_exists)(c"NVIM_NOTTYFAST".as_ptr().cast(),false) {
        reovim_set_option_value_give_err(*s.indices.add(6),OptionValue{kind:0,data:OptionData{boolean:0}},0,h);
    }
    (s.save_file_format)(*w.current_buf);
    if (s.environment_exists)(c"MLTERM".as_ptr().cast(),false) {
        reovim_set_option_value_give_err(*s.indices.add(7),OptionValue{kind:0,data:OptionData{boolean:1}},0,h);
    }
    reovim_didset_options2(h);
    (s.language_init)();
    initial::reovim_set_init_fenc_default(s.initial);
    if let Some(bind)=s.gettext_codeset {bind();}
    initial::reovim_set_helplang_default((s.message_language)(),s.initial);
    let _=a;
});
startup!(reovim_set_init_2,(headless:bool),s,a,h,{
    let _=(headless,a);
    (s.runtime_log)();
    if !lifecycle::reovim_option_was_set(super::SCROLL_INDEX,h.table) {reovim_set_option_default(super::SCROLL_INDEX,2,h);}
    h.compute_columns();
    let index=*s.indices.add(8);
    if !lifecycle::reovim_option_was_set(index,h.table) {*s.window_value= *(*h.windows).rows as i64-1;}
    lifecycle::reovim_change_option_default(index,OptionValue{kind:1,data:OptionData{number: *(*h.windows).rows as i64-1}},h.table);
});
startup!(reovim_set_init_3, (), s, a, h, {
    s.parse_shape(2);
    let redir = *s.indices.add(10);
    let pipe = *s.indices.add(9);
    let do_redir = !lifecycle::reovim_option_was_set(redir, h.table);
    let do_pipe = !lifecycle::reovim_option_was_set(pipe, h.table);
    let mut length = 0;
    let tail = (s.invocation_tail)(*a.shell, &mut length);
    let shell = duplicate_option_text(h, core::slice::from_raw_parts(tail, length));
    let csh = (s.filename_compare)(shell, c"csh".as_ptr().cast()) == 0
        || (s.filename_compare)(shell, c"tcsh".as_ptr().cast()) == 0;
    let known = !csh
        && [
            c"sh",
            c"ksh",
            c"mksh",
            c"pdksh",
            c"zsh",
            c"zsh-beta",
            c"bash",
            c"fish",
            c"ash",
            c"dash",
        ]
        .iter()
        .any(|name| (s.filename_compare)(shell, name.as_ptr().cast()) == 0);
    if csh || known {
        for (index, enabled, text) in [
            (pipe, do_pipe, if csh { c"|& tee" } else { c"2>&1| tee" }),
            (redir, do_redir, if csh { c">&" } else { c">%s 2>&1" }),
        ] {
            if enabled {
                let value = OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: OptionString {
                            data: text.as_ptr().cast_mut().cast(),
                            size: text.to_bytes().len(),
                        },
                    },
                };
                reovim_set_option_direct(index, value, 0, h.no_script_id, h);
                lifecycle::reovim_change_option_default(
                    index,
                    reovim_optval_copy(value, h),
                    h.table,
                );
            }
        }
    }
    ((*(*h.windows).values).free)(shell.cast());
    if (*h.windows).buffer_empty(*(*h.windows).current_buf)
        && lifecycle::reovim_option_was_set(super::FILEFORMATS_INDEX, h.table)
    {
        reovim_set_fileformat(reovim_default_fileformat(h), 2, h);
    }
    lifecycle::reovim_set_title_defaults(h.table);
});
startup!(reovim_free_all_options, (), s, a, h, {
    let _ = a;
    for index in 0..super::OPTION_COUNT as i32 {
        let hidden = lifecycle::reovim_is_option_hidden(index, h.table);
        if if reovim_option_is_global_only(index, h) || hidden {
            !hidden
        } else {
            !reovim_option_is_window_local(index, h)
        } {
            let variable = load::<*mut c_void>(option_ptr(h, index), h.option_var);
            reovim_optval_free(reovim_optval_from_varp(index, variable, h), h);
        }
        reovim_optval_free(load(option_ptr(h, index), super::OPTION_DEFAULT), h);
    }
    s.free_operator.unwrap_unchecked()();
    s.free_tag.unwrap_unchecked()();
    s.free_find.unwrap_unchecked()();
    for index in 0..3 {
        let slot = *s.clear_strings.add(index);
        ((*(*h.windows).values).free)((*slot).cast());
        *slot = ptr::null_mut();
    }
});
crate::foundations::layout!(
    reovim_option_startup_layout,
    StartupHost {
        initial,
        indices,
        buffer_initialized,
        buffer_sentinels,
        window_value,
        language_map,
        state_path,
        runtime_path,
        reallocate,
        spell_chartab,
        environment_exists,
        save_file_format,
        language_init,
        message_language,
        gettext_codeset,
        runtime_log,
        invocation_tail,
        filename_compare,
        free_operator,
        free_tag,
        free_find,
        clear_strings
    }
);

impl StartupHost {
    #[inline]
    pub(crate) unsafe fn parse_shape(&self, a0: i32) -> *const u8 {
        unsafe { (*(*self.initial).base).parse_cursor_shape(a0) }
    }
}

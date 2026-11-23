//! Evaluator entrypoints and EXITFREE cleanup preserve native service order.
use super::*;
#[repr(C)]
pub struct CleanupHost {
    #[allow(dead_code)]
    clear_variables: unsafe extern "C" fn(),
    #[allow(dead_code)]
    free_scripts: unsafe extern "C" fn(),
    free_locales: Option<unsafe extern "C" fn()>,
    #[allow(dead_code)]
    free_autoload: unsafe extern "C" fn(),
}
unsafe extern "C" {
    static reovim_var_runtime_host: vars::VarRuntimeHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_message_core_host: crate::message::Host;
    static reovim_regex_host: crate::regex::RegexHost;
    static reovim_regex_boundary_host: crate::regex::boundaries::BoundaryHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_option_string_host: crate::options::strings::StringHost;
    static reovim_value_control_host: crate::value::control::ControlHost;
    static reovim_write_host: crate::command::write_commands::WriteHost;
    static reovim_autocmd_context_host: crate::autocmd::context::ContextHost;
    static reovim_packer_host: crate::event::packer::Host;
    static reovim_memline_host: crate::storage::memline::Host;
    static reovim_profile_host: crate::profile::ProfileHost;
    static reovim_ex_cleanup_host: crate::ex_eval::cleanup::CleanupHost;
    static reovim_os_input_host: crate::input::os::OsHost;
    static reovim_server_host: crate::event::server::Host;
    static reovim_normal_mode_host: crate::value::normal_mode::NormalHost;
    static reovim_window_host: crate::value::window::WindowHost;
    static reovim_mark_host: crate::value::marks::MarkHost;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static reovim_input_buffer_host: crate::input::buffer::BufferHost;
    static reovim_text_host: crate::value::expression::text::TextHost;
}
#[inline]
pub(crate) fn var_runtime_host() -> *const vars::VarRuntimeHost {
    &raw const reovim_var_runtime_host
}
#[inline]
pub(crate) fn evaluator_host() -> *const EvaluatorHost {
    &raw const reovim_evaluator_host
}
#[inline]
pub(crate) fn message_host() -> *const crate::message::Host {
    &raw const reovim_message_core_host
}
#[inline]
pub(crate) fn regex_host() -> *const crate::regex::RegexHost {
    &raw const reovim_regex_host
}
#[inline]
pub(crate) fn regex_boundary_host() -> *const crate::regex::boundaries::BoundaryHost {
    &raw const reovim_regex_boundary_host
}
#[inline]
pub(crate) fn option_host() -> *const crate::options::OptionHost {
    &raw const reovim_option_host
}
#[inline]
pub(crate) fn option_string_host() -> *const crate::options::strings::StringHost {
    &raw const reovim_option_string_host
}
#[inline]
pub(crate) fn value_control_host() -> *const crate::value::control::ControlHost {
    &raw const reovim_value_control_host
}
#[inline]
pub(crate) fn write_host() -> *const crate::command::write_commands::WriteHost {
    &raw const reovim_write_host
}
#[inline]
pub(crate) fn autocmd_context_host() -> *const crate::autocmd::context::ContextHost {
    &raw const reovim_autocmd_context_host
}
#[inline]
pub(crate) fn packer_host() -> *const crate::event::packer::Host {
    &raw const reovim_packer_host
}
#[inline]
pub(crate) fn memline_host() -> *const crate::storage::memline::Host {
    &raw const reovim_memline_host
}
#[inline]
pub(crate) fn profile_host() -> *const crate::profile::ProfileHost {
    &raw const reovim_profile_host
}
#[inline]
pub(crate) fn ex_cleanup_host() -> *const crate::ex_eval::cleanup::CleanupHost {
    &raw const reovim_ex_cleanup_host
}
#[inline]
pub(crate) fn os_input_host() -> *const crate::input::os::OsHost {
    &raw const reovim_os_input_host
}
#[inline]
pub(crate) fn server_host() -> *const crate::event::server::Host {
    &raw const reovim_server_host
}
#[inline]
pub(crate) fn normal_mode_host() -> *const crate::value::normal_mode::NormalHost {
    &raw const reovim_normal_mode_host
}
#[inline]
pub(crate) fn window_host() -> *const crate::value::window::WindowHost {
    &raw const reovim_window_host
}
#[inline]
pub(crate) fn mark_host() -> *const crate::value::marks::MarkHost {
    &raw const reovim_mark_host
}
#[inline]
pub(crate) fn mbyte_host() -> *const crate::value::mbyte::MbyteHost {
    &raw const reovim_mbyte_host
}
#[inline]
pub(crate) fn input_buffer_host() -> *const crate::input::buffer::BufferHost {
    &raw const reovim_input_buffer_host
}
#[inline]
pub(crate) fn text_host() -> *const crate::value::expression::text::TextHost {
    &raw const reovim_text_host
}
#[repr(C)]
pub struct LifecycleHost {
    evaluator: *const EvaluatorHost,
    user: *const userfunc::UserFunctionHost,
    #[allow(dead_code)]
    initialize_variables: unsafe extern "C" fn(),
    cleanup: *const CleanupHost,
    argv_index: i32,
    stack: *const GArray,
}
macro_rules! lifecycle {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&LifecycleHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native evaluator arguments and build-specific cleanup services are valid.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const LifecycleHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &LifecycleHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
lifecycle!(eval_init,reovim_lifecycle_init,(h)->(),{
 unsafe{vars::reovim_vars_init(&raw const reovim_var_runtime_host);userfunc::reovim_user_func_init(h.user);}
});
lifecycle!(eval_clear,reovim_lifecycle_clear,(h)->(),{
 unsafe{
  // Native eval_clear is compiled only for EXITFREE, which supplies this table.
  let cleanup=&*h.cleanup;
  vars::reovim_vars_clear_all(&raw const reovim_var_runtime_host);
  crate::runtime::reovim_free_scriptnames();
  if cleanup.free_locales.is_some(){crate::environment::reovim_free_locales();}
  crate::runtime::reovim_free_autoload_scriptnames();
  gc::reovim_gc_collect((*h.evaluator).gc,false);userfunc::reovim_user_free_all_functions(h.user);
 }
});
lifecycle!(eval_to_string,reovim_lifecycle_string,(h,source:*mut u8,join:bool,simple:bool)->*mut u8,{
 unsafe{reovim_eval_to_string_eap(h.evaluator,source,join,ptr::null_mut(),simple)}
});
lifecycle!(eval_expr,reovim_lifecycle_expression,(h,source:*mut u8,command:*mut c_void)->*mut Value,{
 unsafe{parser::reovim_eval_expr_ext(h.evaluator,source,command,false)}
});
lifecycle!(set_argv_var,reovim_lifecycle_argv,(h,argv:*mut *mut u8,count:i32)->(),{
 unsafe{
  let v=values(h);let list=crate::value::reovim_tv_list_alloc(v,count as isize);(*list).lock=2;
  for i in 0..count{crate::value::reovim_tv_list_append_string(v,list,*argv.add(i as usize),-1);(*(*list).last).value.lock=2;}
  reovim_set_vim_var_list(h.evaluator,h.argv_index,list);
 }
});
lifecycle!(get_callback_depth,reovim_lifecycle_callback_depth,(h)->i32,{
 unsafe{*(*h.evaluator).callback_depth}
});
lifecycle!(is_luafunc,reovim_lifecycle_luafunc,(h,partial:*mut Partial)->bool,{
 unsafe{partial==(*h.evaluator).lua_partial()}
});
lifecycle!(tv_is_luafunc,reovim_lifecycle_lua_value,(h,tv:*mut Value)->bool,{
 unsafe{(*tv).kind==PARTIAL && is_luafunc(h,(*tv).data.pointer.cast())}
});
crate::foundations::layout!(
    reovim_lifecycle_layout,
    LifecycleHost {
        evaluator,
        user,
        initialize_variables,
        cleanup,
        argv_index,
        stack
    },
    CleanupHost {
        clear_variables,
        free_scripts,
        free_locales,
        free_autoload
    }
);

lifecycle!(eval_fmt_source_name_line,reovim_lifecycle_source_name,(h,buffer:*mut u8,capacity:usize)->(),{
 unsafe{
  let entry=(*h.stack).data.cast::<provider::StackEntry>().add(((*h.stack).len-1) as usize);let source=(*entry).name;
  if capacity==0{return;}let mut offset=0;
  let mut emit=|byte:u8|{if offset<capacity-1{*buffer.add(offset)=byte;offset+=1;}};
  if source.is_null(){emit(b'?');}
  else{let mut text=source;while *text!=0{emit(*text);text=text.add(1);}emit(b':');let line=(*entry).line;if line<0{emit(b'-');}let mut magnitude=line.unsigned_abs();let mut digits=[0u8;10];let mut n=0;loop{digits[n]=b'0'+(magnitude%10) as u8;n+=1;magnitude/=10;if magnitude==0{break;}}while n>0{n-=1;emit(digits[n]);}}
  *buffer.add(offset)=0;
 }
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_layout_reports_expected_field_counts() {
        let count = unsafe { reovim_lifecycle_layout(ptr::null_mut(), 0) };
        let mut buf = [0usize; 32];
        assert!(count <= buf.len());
        assert_eq!(
            unsafe { reovim_lifecycle_layout(buf.as_mut_ptr(), buf.len()) },
            count
        );
        // LifecycleHost: size + align + 6 fields = 8; CleanupHost: size + align + 4 fields = 6.
        assert_eq!(count, 14);
        assert_eq!(buf[0], core::mem::size_of::<LifecycleHost>());
        assert_eq!(buf[8], core::mem::size_of::<CleanupHost>());
    }
}

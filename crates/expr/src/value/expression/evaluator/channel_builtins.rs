//! Channel builtin argument control uses Rust value serialization and job lookup.
#[allow(unused_imports)]
use self::channel_builtins_funcs_retired::*;
use super::*;
const SYSTEM: *const system::SystemHost = &raw const reovim_system_host;
const UNIX: bool = cfg!(unix);
const OFFSETS: [usize; 7] = [1848, 0, 1752, 32, 32, 0, 24];
const PARTS: [i32; 5] = [4, 0, 1, 2, 3];
const PTY_TYPE: i32 = 1;
const PRINT_CALLBACK: *mut Callback = on_print.get().cast();
macro_rules! channel_builtin{
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native channel services, offsets and transferred input/callback values follow builtin contracts.
  pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
use reovim_features::safe_facade::{DictRef, ListRef, TypvalRef, tv_string_or_empty as string};

/// Typed channel stream selector for `chanclose()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChannelStream {
    Stdin = 1,
    Stdout = 2,
    Stderr = 3,
    Rpc = 4,
}

impl ChannelStream {
    #[inline]
    pub(crate) fn parse(name: &[u8]) -> Option<Self> {
        match name {
            b"stdin" => Some(Self::Stdin),
            b"stdout" => Some(Self::Stdout),
            b"stderr" => Some(Self::Stderr),
            b"rpc" => Some(Self::Rpc),
            _ => None,
        }
    }

    #[inline]
    pub(crate) const fn part_id(self) -> i32 {
        PARTS[self as usize]
    }
}

/// Typed transport mode for `sockconnect()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SocketMode {
    Tcp,
    Pipe,
}

impl SocketMode {
    #[inline]
    pub(crate) fn parse(mode: &[u8]) -> Option<Self> {
        match mode {
            b"tcp" => Some(Self::Tcp),
            b"pipe" => Some(Self::Pipe),
            _ => None,
        }
    }

    #[inline]
    pub(crate) const fn is_tcp(self) -> bool {
        matches!(self, Self::Tcp)
    }
}

unsafe fn find(id: u64) -> *mut u8 {
    unsafe {
        let empty = ptr::null_mut::<u8>();
        let slot = crate::maps::reovim_map_get(
            super::retired::hosts::channels.get().cast(),
            ptr::addr_of!(id).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            ptr::addr_of!(empty).cast(),
        );
        *slot.cast::<*mut u8>()
    }
}
#[inline]
fn init_num_ret(ret: &mut Value, is_secure: bool) -> bool {
    ret.kind = NUMBER;
    ret.data.number = 0;
    !is_secure
}
unsafe fn invalid() {
    unsafe {
        (crate::value::typval_retired::reovim_value_message)(
            c"E474: Invalid argument".as_ptr().cast(),
        );
    }
}
channel_builtin!(f_chanclose,reovim_f_chanclose,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if !init_num_ret(&mut *ret, eval_host::secure()){return;}
let arg0 = TypvalRef::from_ref(&*args);
let arg1 = TypvalRef::from_ref(&*args.add(1));
let Some(chan_id) = arg0.as_number() else { invalid(); return; };
if !matches!((*args.add(1)).kind,STRING|UNKNOWN){invalid();return;}
let mut part=PARTS[0];
if (*args.add(1)).kind==STRING{
 let mut buf=[0u8;65];
 let stream=arg1.to_cstr_or_empty(&mut buf);
 let Some(parsed)=ChannelStream::parse(std::ffi::CStr::from_ptr(stream.cast()).to_bytes()) else {
  (crate::value::typval_retired::reovim_value_string_error)(c"Invalid channel stream \"%s\"".as_ptr().cast(),stream);
  return;
 };
 part=parsed.part_id();
}
let mut error=ptr::null();
(*ret).data.number=i64::from(funcs_retired::native::reovim_channel_close_native(chan_id as u64,part,&mut error));
if (*ret).data.number==0{(crate::value::typval_retired::reovim_value_message)(error);}}
});
channel_builtin!(f_chansend,reovim_f_chansend,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if !init_num_ret(&mut *ret, eval_host::secure()){return;}
if (*args).kind!=NUMBER || (*args.add(1)).kind==UNKNOWN{invalid();return;}let id=(*args).data.number as u64;let crlf=if UNIX{false}else{let channel=find(id);!channel.is_null() && !(*channel.add(OFFSETS[0]).cast::<*mut c_void>()).is_null()};let mut len=0isize;
  let input=if (*args.add(1)).kind==BLOB{let blob=(*args.add(1)).data.blob;len=if blob.is_null(){0}else{(*blob).array.len as isize};if len>0{let p=crate::allocation::xmalloc(len as usize).cast::<u8>();ptr::copy_nonoverlapping((*blob).array.data,p,len as usize);p}else{ptr::null_mut()}}else{system::reovim_system_save_string(SYSTEM,args.add(1),&mut len,false,crlf)};if input.is_null(){return;}let mut error=ptr::null();(*ret).data.number=funcs_retired::native::reovim_channel_send_native(id,input,len as usize,true,&mut error) as i64;if !error.is_null(){(crate::value::typval_retired::reovim_value_message)(error);}
 }
});
channel_builtin!(f_jobpid,reovim_f_jobpid,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if !init_num_ret(&mut *ret, eval_host::secure()){return;}
if (*args).kind!=NUMBER{invalid();return;}let channel=system::reovim_system_find_job(SYSTEM,(*args).data.number as u64,true);if channel.is_null(){return;}(*ret).data.number=i64::from(*channel.add(OFFSETS[3]+OFFSETS[6]).cast::<i32>());}
});
channel_builtin!(f_jobresize,reovim_f_jobresize,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if !init_num_ret(&mut *ret, eval_host::secure()){return;}
if (*args).kind!=NUMBER || (*args.add(1)).kind!=NUMBER || (*args.add(2)).kind!=NUMBER{invalid();return;}let channel=system::reovim_system_find_job(SYSTEM,(*args).data.number as u64,true);if channel.is_null(){return;}
if *channel.add(OFFSETS[3]+OFFSETS[5]).cast::<i32>()!=PTY_TYPE{(crate::value::typval_retired::reovim_value_message)(c"E904: channel is not a pty".as_ptr().cast());return;}funcs_retired::native::pty_proc_resize(channel.add(OFFSETS[4]).cast(),(*args.add(1)).data.number as u16,(*args.add(2)).data.number as u16);(*ret).data.number=1;}
});
channel_builtin!(f_jobstop,reovim_f_jobstop,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if !init_num_ret(&mut *ret, eval_host::secure()){return;}
if (*args).kind!=NUMBER{invalid();return;}let channel=system::reovim_system_find_job(SYSTEM,(*args).data.number as u64,false);if channel.is_null(){return;}let mut error=ptr::null();if *channel.add(OFFSETS[2]).cast::<bool>(){funcs_retired::native::reovim_channel_close_native(*channel.add(OFFSETS[1]).cast::<u64>(),PARTS[4],&mut error);}funcs_retired::native::proc_stop(channel.add(OFFSETS[3]).cast());(*ret).data.number=1;if !error.is_null(){(crate::value::typval_retired::reovim_value_message)(error);}}
});
channel_builtin!(f_sockconnect,reovim_f_sockconnect,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if (*args).kind!=STRING || (*args.add(1)).kind!=STRING{invalid();return;}
if !matches!((*args.add(2)).kind,DICT|UNKNOWN){(crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected dictionary".as_ptr().cast());return;}
  let mut modebuf=[0u8;65];let mut addressbuf=[0u8;65];let mode=string(args,modebuf.as_mut_ptr());let address=string(args.add(1),addressbuf.as_mut_ptr());
  let Some(sock_mode)=SocketMode::parse(std::ffi::CStr::from_ptr(mode.cast()).to_bytes()) else {
   (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"invalid mode".as_ptr().cast());
   return;
  };
  let mut rpc=false;let mut reader=core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();
  if let Some(opts)=TypvalRef::from_ref(&*args.add(2)).as_dict_ptr(){
   let dref=DictRef::from_ref(&*opts);
   rpc=dref.get_number_def(c"rpc",0)!=0;
   if !crate::value::reovim_tv_dict_get_callback(opts,c"on_data".as_ptr().cast(),7,ptr::addr_of_mut!(reader.callback)){return;}
   reader.buffered=dref.get_number_def(c"data_buffered",0)!=0;
   if reader.buffered && reader.callback.kind==0{reader.dict=opts;}
  }
  let mut error=ptr::null();let id=funcs_retired::native::channel_connect(sock_mode.is_tcp(),address,rpc,reader,50,&mut error);if !error.is_null(){(crate::value::typval_retired::reovim_value_string_error)(c"connection failed: %s".as_ptr().cast(),error);}(*ret).data.number=id as i64;(*ret).kind=NUMBER;
 }
});
channel_builtin!(f_stdioopen,reovim_f_stdioopen,(args:*mut Value,ret:*mut Value)->(),{
 // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
 unsafe{if (*args).kind!=DICT{invalid();return;}let mut reader=core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();let opts=(*args).data.dict;
  let dref=DictRef::from_ptr(opts);
  let rpc=dref.is_some_and(|d| d.get_number_def(c"rpc",0)!=0);
  if !crate::value::reovim_tv_dict_get_callback(opts,c"on_stdin".as_ptr().cast(),8,ptr::addr_of_mut!(reader.callback)){return;}
  if !crate::value::reovim_tv_dict_get_callback(opts,c"on_print".as_ptr().cast(),8,PRINT_CALLBACK){return;}
  reader.buffered=dref.is_some_and(|d| d.get_number_def(c"stdin_buffered",0)!=0);
  if reader.buffered && reader.callback.kind==0{reader.dict=opts;}
  let mut error=ptr::null();let id=funcs_retired::native::reovim_channel_from_stdio_native(rpc,reader,&mut error);if id==0{(crate::value::typval_retired::reovim_value_string_error)(c"E905: Couldn't open stdio channel: %s".as_ptr().cast(),error);}(*ret).data.number=id as i64;(*ret).kind=NUMBER;
 }
});

/// offsetof(Channel, streamtype / stream.proc / stream.proc.status / events)
const JOBWAIT_OFFSETS: [usize; 4] = [24, 32, 60, 16];
/// kChannelStreamProc
const STREAM_PROC: i32 = 0;
unsafe fn job_field<T>(channel: *mut u8, index: usize) -> *mut T {
    unsafe { channel.add(JOBWAIT_OFFSETS[index]).cast() }
}
/// # Safety
/// Arguments hold the Native list while process callbacks may mutate it. Prepared
/// channels acquire explicit references until their event queue and status are collected.
pub unsafe extern "C" fn reovim_jobwait(args: *mut Value, result: *mut Value) {
    // SAFETY: Caller upholds Neovim `jobwait()` ABI contracts on the main thread.
    unsafe {
        if !init_num_ret(&mut *result, eval_host::secure()) {
            return;
        }
        if (*args).kind != LIST || !matches!((*args.add(1)).kind, NUMBER | UNKNOWN) {
            channel_builtins_funcs_retired::reovim_jobwait_invalid();
            return;
        }
        let list = (*args).data.list;
        let initial_len = ListRef::from_ptr(list).map_or(0, |l| l.len().max(0) as usize);
        let mut jobs: Vec<*mut u8> = Vec::with_capacity(initial_len);
        let queue = channel_builtins_funcs_retired::reovim_jobwait_queue();
        let mut item = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !item.is_null() {
            let value = TypvalRef::from_ref(&(*item).value);
            let channel = value.as_number().map_or(ptr::null_mut(), |n| {
                funcs_retired::native::reovim_channel_find_native(n as u64).cast::<u8>()
            });
            if channel.is_null() || *job_field::<i32>(channel, 0) != STREAM_PROC {
                jobs.push(ptr::null_mut());
            } else if channel_builtins_funcs_retired::reovim_jobwait_stopped(job_field::<c_void>(
                channel, 1,
            )) {
                funcs_retired::native::proc_wait(
                    job_field::<c_void>(channel, 1),
                    -1,
                    ptr::null_mut(),
                );
                jobs.push(ptr::null_mut());
            } else {
                jobs.push(channel);
                funcs_retired::native::reovim_channel_incref_native(channel.cast());
                if *job_field::<i32>(channel, 2) < 0 {
                    funcs_retired::native::multiqueue_process_events(
                        (*job_field::<*mut c_void>(channel, 3)).cast(),
                    );
                    funcs_retired::native::multiqueue_replace_parent(
                        (*job_field::<*mut c_void>(channel, 3)).cast(),
                        queue.cast(),
                    );
                }
            }
            item = (*item).next;
        }
        let mut remaining = -1i32;
        let mut before = 0;
        if let Some(ms) = TypvalRef::from_ref(&*args.add(1)).as_number()
            && ms >= 0
        {
            remaining = ms as i32;
            before = funcs_retired::native::os_hrtime();
        }
        let busy = remaining != 0;
        if busy {
            funcs_retired::native::ui_busy_start();
            funcs_retired::native::ui_flush();
        }
        let mut i = 0usize;
        while i < ListRef::from_ptr(list).map_or(0, |l| l.len().max(0) as usize) {
            if remaining == 0 {
                break;
            }
            let channel = jobs.get(i).copied().unwrap_or(ptr::null_mut());
            if !channel.is_null() {
                if funcs_retired::native::proc_wait(
                    job_field::<c_void>(channel, 1),
                    remaining,
                    queue.cast(),
                ) < 0
                {
                    break;
                }
                if remaining > 0 {
                    let now = funcs_retired::native::os_hrtime();
                    remaining = 0
                        .min(remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i32));
                    before = now;
                }
            }
            i += 1;
        }
        let final_len = ListRef::from_ptr(list).map_or(0, |l| l.len().max(0) as usize);
        let returned = crate::value::reovim_tv_list_alloc(final_len as isize);
        for i in 0..final_len {
            let channel = jobs.get(i).copied().unwrap_or(ptr::null_mut());
            if channel.is_null() {
                crate::value::reovim_tv_list_append_number(returned, -3);
            } else {
                funcs_retired::native::multiqueue_process_events(
                    (*job_field::<*mut c_void>(channel, 3)).cast(),
                );
                funcs_retired::native::multiqueue_replace_parent(
                    (*job_field::<*mut c_void>(channel, 3)).cast(),
                    (*channel_builtins_funcs_retired::main_events()).cast(),
                );
                crate::value::reovim_tv_list_append_number(
                    returned,
                    i64::from(*job_field::<i32>(channel, 2)),
                );
                funcs_retired::native::reovim_channel_decref_native(channel.cast());
            }
        }
        funcs_retired::native::multiqueue_free(queue.cast());
        if busy {
            funcs_retired::native::ui_busy_stop();
        }
        (*returned).refs += 1;
        (*result).kind = LIST;
        (*result).data.list = returned;
    }
}

#[path = "channel_builtins_funcs_retired.rs"]
pub mod channel_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{ChannelStream, SocketMode};

    #[test]
    fn channel_stream_and_socket_mode_parsers_match_vim_names() {
        assert_eq!(ChannelStream::parse(b"stdin"), Some(ChannelStream::Stdin));
        assert_eq!(ChannelStream::parse(b"stdout"), Some(ChannelStream::Stdout));
        assert_eq!(ChannelStream::parse(b"stderr"), Some(ChannelStream::Stderr));
        assert_eq!(ChannelStream::parse(b"rpc"), Some(ChannelStream::Rpc));
        assert_eq!(ChannelStream::parse(b"other"), None);
        assert_eq!(ChannelStream::Rpc.part_id(), 3);

        assert_eq!(SocketMode::parse(b"tcp"), Some(SocketMode::Tcp));
        assert_eq!(SocketMode::parse(b"pipe"), Some(SocketMode::Pipe));
        assert_eq!(SocketMode::parse(b"udp"), None);
        assert!(SocketMode::Tcp.is_tcp());
        assert!(!SocketMode::Pipe.is_tcp());
    }
}

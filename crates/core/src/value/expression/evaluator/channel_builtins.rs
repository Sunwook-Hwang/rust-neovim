//! Channel builtin argument control uses Rust value serialization and job lookup.
use super::*;
#[repr(C)]
pub struct ChannelBuiltinHost {
    evaluator: *const EvaluatorHost,
    system: *const system::SystemHost,
    unix: bool,
    offsets: [usize; 7],
    parts: [i32; 5],
    pty_type: i32,
    print_callback: *mut Callback,
    close: unsafe extern "C" fn(u64, i32, *mut *const u8) -> bool,
    send: unsafe extern "C" fn(u64, *mut u8, usize, bool, *mut *const u8) -> usize,
    resize: unsafe extern "C" fn(*mut c_void, u16, u16),
    stop: unsafe extern "C" fn(*mut c_void),
    connect:
        unsafe extern "C" fn(bool, *const u8, bool, CallbackReader, i32, *mut *const u8) -> u64,
    stdio: unsafe extern "C" fn(bool, CallbackReader, *mut *const u8) -> u64,
}
macro_rules! channel_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&ChannelBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Native channel services, offsets and transferred input/callback values follow builtin contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const ChannelBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &ChannelBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn string(h: &ChannelBuiltinHost, tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(h), tv, buf);
        if p.is_null() { values(h).empty } else { p }
    }
}
unsafe fn find(h: &ChannelBuiltinHost, id: u64) -> *mut u8 {
    unsafe {
        let empty = ptr::null_mut::<u8>();
        let slot = crate::maps::reovim_map_get(
            (*h.system).channels,
            ptr::addr_of!(id).cast(),
            8,
            1,
            core::mem::size_of::<*mut u8>(),
            ptr::addr_of!(empty).cast(),
            values(h).array,
        );
        *slot.cast::<*mut u8>()
    }
}
unsafe fn initialize(h: &ChannelBuiltinHost, ret: *mut Value) -> bool {
    unsafe {
        (*ret).kind = NUMBER;
        (*ret).data.number = 0;
        !(*h.evaluator).secure()
    }
}
unsafe fn invalid(h: &ChannelBuiltinHost) {
    unsafe {
        (values(h).message)(c"E474: Invalid argument".as_ptr().cast());
    }
}
channel_builtin!(f_chanclose,reovim_f_chanclose,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{if !initialize(h,ret){return;}
if (*args).kind!=NUMBER || !matches!((*args.add(1)).kind,STRING|UNKNOWN){invalid(h);return;}let mut part=h.parts[0];if (*args.add(1)).kind==STRING{let mut buf=[0u8;65];let stream=string(h,args.add(1),buf.as_mut_ptr());let which=match std::ffi::CStr::from_ptr(stream.cast()).to_bytes(){b"stdin"=>1,b"stdout"=>2,b"stderr"=>3,b"rpc"=>4,_=>{(values(h).string_error)(c"Invalid channel stream \"%s\"".as_ptr().cast(),stream);return;}};part=h.parts[which];}let mut error=ptr::null();(*ret).data.number=i64::from((h.close)((*args).data.number as u64,part,&mut error));if (*ret).data.number==0{(values(h).message)(error);}}
});
channel_builtin!(f_chansend,reovim_f_chansend,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);if !initialize(h,ret){return;}
if (*args).kind!=NUMBER || (*args.add(1)).kind==UNKNOWN{invalid(h);return;}let id=(*args).data.number as u64;let crlf=if h.unix{false}else{let channel=find(h,id);!channel.is_null() && !(*channel.add(h.offsets[0]).cast::<*mut c_void>()).is_null()};let mut len=0isize;
  let input=if (*args.add(1)).kind==BLOB{let blob=(*args.add(1)).data.blob;len=if blob.is_null(){0}else{(*blob).array.len as isize};if len>0{let p=(v.malloc)(len as usize).cast::<u8>();ptr::copy_nonoverlapping((*blob).array.data,p,len as usize);p}else{ptr::null_mut()}}else{system::reovim_system_save_string(h.system,args.add(1),&mut len,false,crlf)};if input.is_null(){return;}let mut error=ptr::null();(*ret).data.number=(h.send)(id,input,len as usize,true,&mut error) as i64;if !error.is_null(){(v.message)(error);}
 }
});
channel_builtin!(f_jobpid,reovim_f_jobpid,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{if !initialize(h,ret){return;}
if (*args).kind!=NUMBER{invalid(h);return;}let channel=system::reovim_system_find_job(h.system,(*args).data.number as u64,true);if channel.is_null(){return;}(*ret).data.number=i64::from(*channel.add(h.offsets[3]+h.offsets[6]).cast::<i32>());}
});
channel_builtin!(f_jobresize,reovim_f_jobresize,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{if !initialize(h,ret){return;}
if (*args).kind!=NUMBER || (*args.add(1)).kind!=NUMBER || (*args.add(2)).kind!=NUMBER{invalid(h);return;}let channel=system::reovim_system_find_job(h.system,(*args).data.number as u64,true);if channel.is_null(){return;}
if *channel.add(h.offsets[3]+h.offsets[5]).cast::<i32>()!=h.pty_type{(values(h).message)(c"E904: channel is not a pty".as_ptr().cast());return;}(h.resize)(channel.add(h.offsets[4]).cast(),(*args.add(1)).data.number as u16,(*args.add(2)).data.number as u16);(*ret).data.number=1;}
});
channel_builtin!(f_jobstop,reovim_f_jobstop,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{if !initialize(h,ret){return;}
if (*args).kind!=NUMBER{invalid(h);return;}let channel=system::reovim_system_find_job(h.system,(*args).data.number as u64,false);if channel.is_null(){return;}let mut error=ptr::null();if *channel.add(h.offsets[2]).cast::<bool>(){(h.close)(*channel.add(h.offsets[1]).cast::<u64>(),h.parts[4],&mut error);}(h.stop)(channel.add(h.offsets[3]).cast());(*ret).data.number=1;if !error.is_null(){(values(h).message)(error);}}
});
channel_builtin!(f_sockconnect,reovim_f_sockconnect,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);if (*args).kind!=STRING || (*args.add(1)).kind!=STRING{invalid(h);return;}
if !matches!((*args.add(2)).kind,DICT|UNKNOWN){(v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"expected dictionary".as_ptr().cast());return;}
  let mut modebuf=[0u8;65];let mut addressbuf=[0u8;65];let mode=string(h,args,modebuf.as_mut_ptr());let address=string(h,args.add(1),addressbuf.as_mut_ptr());let tcp=match std::ffi::CStr::from_ptr(mode.cast()).to_bytes(){b"tcp"=>true,b"pipe"=>false,_=>{(v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),c"invalid mode".as_ptr().cast());return;}};
  let mut rpc=false;let mut reader=core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();if (*args.add(2)).kind==DICT{let opts=(*args.add(2)).data.dict;rpc=crate::value::reovim_tv_dict_get_number_def(v,opts,c"rpc".as_ptr().cast(),0)!=0;if !crate::value::reovim_tv_dict_get_callback(v,opts,c"on_data".as_ptr().cast(),7,ptr::addr_of_mut!(reader.callback)){return;}reader.buffered=crate::value::reovim_tv_dict_get_number_def(v,opts,c"data_buffered".as_ptr().cast(),0)!=0;if reader.buffered && reader.callback.kind==0{reader.dict=opts;}}
  let mut error=ptr::null();let id=(h.connect)(tcp,address,rpc,reader,50,&mut error);if !error.is_null(){(v.string_error)(c"connection failed: %s".as_ptr().cast(),error);}(*ret).data.number=id as i64;(*ret).kind=NUMBER;
 }
});
channel_builtin!(f_stdioopen,reovim_f_stdioopen,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);if (*args).kind!=DICT{invalid(h);return;}let mut reader=core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();let opts=(*args).data.dict;let rpc=crate::value::reovim_tv_dict_get_number_def(v,opts,c"rpc".as_ptr().cast(),0)!=0;
  if !crate::value::reovim_tv_dict_get_callback(v,opts,c"on_stdin".as_ptr().cast(),8,ptr::addr_of_mut!(reader.callback)){return;}
if !crate::value::reovim_tv_dict_get_callback(v,opts,c"on_print".as_ptr().cast(),8,h.print_callback){return;}reader.buffered=crate::value::reovim_tv_dict_get_number_def(v,opts,c"stdin_buffered".as_ptr().cast(),0)!=0;if reader.buffered && reader.callback.kind==0{reader.dict=opts;}let mut error=ptr::null();let id=(h.stdio)(rpc,reader,&mut error);if id==0{(v.string_error)(c"E905: Couldn't open stdio channel: %s".as_ptr().cast(),error);}(*ret).data.number=id as i64;(*ret).kind=NUMBER;
 }
});
crate::foundations::layout!(
    reovim_channel_builtin_layout,
    ChannelBuiltinHost {
        evaluator,
        system,
        unix,
        offsets,
        parts,
        pty_type,
        print_callback,
        close,
        send,
        resize,
        stop,
        connect,
        stdio
    },
    CallbackReader {
        callback,
        dict,
        buffer,
        eof,
        buffered,
        forward_error,
        kind
    }
);

#[repr(C)]
pub struct JobWaitHost {
    evaluator: *const EvaluatorHost,
    find: unsafe extern "C" fn(u64) -> *mut u8,
    offsets: [usize; 4],
    process_type: i32,
    stopped: unsafe extern "C" fn(*mut c_void) -> bool,
    wait: unsafe extern "C" fn(*mut c_void, i32, *mut c_void) -> i32,
    new_queue: unsafe extern "C" fn() -> *mut c_void,
    process: unsafe extern "C" fn(*mut c_void),
    replace_parent: unsafe extern "C" fn(*mut c_void, *mut c_void),
    free_queue: unsafe extern "C" fn(*mut c_void),
    incref: unsafe extern "C" fn(*mut u8),
    decref: unsafe extern "C" fn(*mut u8),
    clock: unsafe extern "C" fn() -> u64,
    main_events: *const *mut c_void,
    busy_start: unsafe extern "C" fn(),
    flush: unsafe extern "C" fn(),
    busy_stop: unsafe extern "C" fn(),
    invalid: unsafe extern "C" fn(),
}
unsafe fn job_field<T>(h: &JobWaitHost, channel: *mut u8, index: usize) -> *mut T {
    unsafe { channel.add(h.offsets[index]).cast() }
}
unsafe fn list_length(list: *const List) -> i32 {
    unsafe { if list.is_null() { 0 } else { (*list).len } }
}
/// # Safety
/// Arguments hold the Native list while process callbacks may mutate it. Prepared
/// channels acquire explicit references until their event queue and status are collected.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_jobwait(
    args: *mut Value,
    result: *mut Value,
    host: *const JobWaitHost,
) {
    unsafe {
        let h = &*host;
        let v = &*(*(*h.evaluator).expression).value;
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        if (*h.evaluator).secure() {
            return;
        }
        if (*args).kind != LIST || !matches!((*args.add(1)).kind, NUMBER | UNKNOWN) {
            (h.invalid)();
            return;
        }
        let list = (*args).data.list;
        let mut capacity = list_length(list) as usize;
        let mut jobs = (v.calloc)(capacity, core::mem::size_of::<*mut u8>()).cast::<*mut u8>();
        let queue = (h.new_queue)();
        let mut index = 0usize;
        let mut item = if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        };
        while !item.is_null() {
            if index == capacity {
                // Native indexed its original-size allocation after reentrant list growth.
                // Preserve defined cases while making newly appended entries safe to prepare.
                let next = capacity.saturating_mul(2).max(index + 1);
                let array = (v.calloc)(next, core::mem::size_of::<*mut u8>()).cast::<*mut u8>();
                ptr::copy_nonoverlapping(jobs, array, capacity);
                (v.free)(jobs.cast());
                jobs = array;
                capacity = next;
            }
            let value = ptr::addr_of!((*item).value);
            let channel = if (*value).kind == NUMBER {
                (h.find)((*value).data.number as u64)
            } else {
                ptr::null_mut()
            };
            if channel.is_null() || *job_field::<i32>(h, channel, 0) != h.process_type {
                *jobs.add(index) = ptr::null_mut();
            } else if (h.stopped)(job_field::<c_void>(h, channel, 1)) {
                (h.wait)(job_field::<c_void>(h, channel, 1), -1, ptr::null_mut());
                *jobs.add(index) = ptr::null_mut();
            } else {
                *jobs.add(index) = channel;
                (h.incref)(channel);
                if *job_field::<i32>(h, channel, 2) < 0 {
                    (h.process)(*job_field::<*mut c_void>(h, channel, 3));
                    (h.replace_parent)(*job_field::<*mut c_void>(h, channel, 3), queue);
                }
            }
            index += 1;
            item = (*item).next;
        }
        let prepared = index;
        let mut remaining = -1i32;
        let mut before = 0;
        if (*args.add(1)).kind == NUMBER && (*args.add(1)).data.number >= 0 {
            remaining = (*args.add(1)).data.number as i32;
            before = (h.clock)();
        }
        let busy = remaining != 0;
        if busy {
            (h.busy_start)();
            (h.flush)();
        }
        let mut i = 0;
        while i < list_length(list) as usize {
            if remaining == 0 {
                break;
            }
            let channel = if i < prepared {
                *jobs.add(i)
            } else {
                ptr::null_mut()
            };
            if !channel.is_null() {
                if (h.wait)(job_field::<c_void>(h, channel, 1), remaining, queue) < 0 {
                    break;
                }
                if remaining > 0 {
                    let now = (h.clock)();
                    remaining = 0
                        .min(remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i32));
                    before = now;
                }
            }
            i += 1;
        }
        let returned = crate::value::reovim_tv_list_alloc(v, list_length(list) as isize);
        i = 0;
        while i < list_length(list) as usize {
            let channel = if i < prepared {
                *jobs.add(i)
            } else {
                ptr::null_mut()
            };
            if channel.is_null() {
                crate::value::reovim_tv_list_append_number(v, returned, -3);
            } else {
                (h.process)(*job_field::<*mut c_void>(h, channel, 3));
                (h.replace_parent)(*job_field::<*mut c_void>(h, channel, 3), *h.main_events);
                crate::value::reovim_tv_list_append_number(
                    v,
                    returned,
                    i64::from(*job_field::<i32>(h, channel, 2)),
                );
                (h.decref)(channel);
            }
            i += 1;
        }
        (h.free_queue)(queue);
        (v.free)(jobs.cast());
        if busy {
            (h.busy_stop)();
        }
        (*returned).refs += 1;
        (*result).kind = LIST;
        (*result).data.list = returned;
    }
}

crate::foundations::layout!(
    reovim_final_layout_27,
    JobWaitHost {
        evaluator,
        find,
        offsets,
        process_type,
        stopped,
        wait,
        new_queue,
        process,
        replace_parent,
        free_queue,
        incref,
        decref,
        clock,
        main_events,
        busy_start,
        flush,
        busy_stop,
        invalid
    }
);

#[path = "channel_builtins_funcs_retired.rs"]
pub(crate) mod channel_builtins_funcs_retired;

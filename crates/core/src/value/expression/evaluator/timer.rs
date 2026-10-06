//! Timer lifetime and callback control; platform watcher storage stays opaque.
use super::*;
type TimeCallback = unsafe extern "C" fn(*mut c_void, *mut c_void);
#[repr(C)]
pub struct TimerHost {
    evaluator: *const EvaluatorHost,
    map: *mut crate::maps::Map,
    next_id: *mut u64,
    size: usize,
    offsets: [usize; 9],
    watcher_offsets: [usize; 2],
    did_emsg: *mut i32,
    called_emsg: *const i32,
    thrown: *const bool,
    pressed: unsafe extern "C" fn() -> bool,
    set_pressed: unsafe extern "C" fn(bool),
    discard_exception: unsafe extern "C" fn(),
    initialize: unsafe extern "C" fn(*mut c_void, *mut c_void),
    new_queue: unsafe extern "C" fn() -> *mut c_void,
    free_queue: unsafe extern "C" fn(*mut c_void),
    start: unsafe extern "C" fn(*mut c_void, TimeCallback, u64, u64),
    stop: unsafe extern "C" fn(*mut c_void),
    close: unsafe extern "C" fn(*mut c_void, TimeCallback),
    due: TimeCallback,
    closed: TimeCallback,
}
// Offsets are emitted from pinned native layouts, including platform libuv storage.
const WATCHER: usize = 0;
const ID: usize = 1;
const REPEAT: usize = 2;
const REFS: usize = 3;
const ERRORS: usize = 4;
const TIMEOUT: usize = 5;
const STOPPED: usize = 6;
const PAUSED: usize = 7;
const CALLBACK: usize = 8;
unsafe fn field<T>(h: &TimerHost, t: *mut u8, index: usize) -> *mut T {
    unsafe { t.add(h.offsets[index]).cast() }
}
unsafe fn values(h: &TimerHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
macro_rules! timer {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&TimerHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host layouts and callbacks obey native main-thread timer lifetime contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const TimerHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
timer!(find_timer_by_nr,reovim_timer_find,(h,number:i64)->*mut u8,{
 unsafe{let key=number as u64;let empty=ptr::null_mut::<u8>();let slot=crate::maps::reovim_map_get(h.map,ptr::addr_of!(key).cast(),8,1,core::mem::size_of::<*mut u8>(),ptr::addr_of!(empty).cast(),values(h).array);*slot.cast::<*mut u8>()}
});
timer!(add_timer_info,reovim_timer_info,(h,ret:*mut Value,t:*mut u8)->(),{
 unsafe{
  let v=values(h);let d=crate::value::reovim_tv_dict_alloc(v);crate::value::reovim_tv_list_append_dict(v,(*ret).data.list,d);
  for (key,number) in [(c"id".as_ptr(),i64::from(*field::<i32>(h,t,ID))),(c"time".as_ptr(),*field::<i64>(h,t,TIMEOUT)),(c"paused".as_ptr(),i64::from(*field::<bool>(h,t,PAUSED))),(c"repeat".as_ptr(),i64::from((*field::<i32>(h,t,REPEAT)).max(-1)))]{crate::value::reovim_tv_dict_add_nr(v,d,key.cast(),garray::string_len(key.cast()),number);}
  let item=crate::value::reovim_tv_dict_item_alloc_len(v,c"callback".as_ptr().cast(),8);if crate::value::reovim_tv_dict_add(v,d,item)==0{(v.free)(item.cast());return;}
  crate::value::expression::reovim_callback_put((*h.evaluator).expression,field(h,t,CALLBACK),ptr::addr_of_mut!((*item).value));
 }
});
timer!(add_timer_info_all,reovim_timer_info_all,(h,ret:*mut Value)->(),{
 unsafe{crate::value::reovim_tv_list_alloc_ret(values(h),ret,(*h.map).set.hash.keys as isize);let mut i=0;while i<(*h.map).set.hash.keys{let t=*(*h.map).values.cast::<*mut u8>().add(i as usize);if !*field::<bool>(h,t,STOPPED) || *field::<i32>(h,t,REFS)>1{add_timer_info(h,ret,t);}i+=1;}}
});
timer!(timer_decref,reovim_timer_decref,(h,t:*mut u8)->(),{
 unsafe{let refs=field::<i32>(h,t,REFS);*refs-=1;if *refs==0{(values(h).free)(t.cast());}}
});
timer!(timer_stop,reovim_timer_stop,(h,t:*mut u8)->(),{
 unsafe{if *field::<bool>(h,t,STOPPED){return;}*field::<bool>(h,t,STOPPED)=true;let w=field::<c_void>(h,t,WATCHER);(h.stop)(w);(h.close)(w,h.closed);}
});
timer!(timer_close_cb,reovim_timer_closed,(h,watcher:*mut c_void,data:*mut c_void)->(),{
 unsafe{let _=watcher;let t=data.cast::<u8>();let w=field::<u8>(h,t,WATCHER);(h.free_queue)(*w.add(h.watcher_offsets[0]).cast::<*mut c_void>());crate::value::expression::reovim_callback_free((*h.evaluator).expression,field(h,t,CALLBACK));let mut key=*field::<i32>(h,t,ID) as u64;let mut removed=core::mem::MaybeUninit::<*mut u8>::uninit();crate::maps::reovim_map_del(h.map,ptr::addr_of_mut!(key).cast(),8,1,core::mem::size_of::<*mut u8>(),removed.as_mut_ptr().cast(),ptr::null_mut(),values(h).array);timer_decref(h,t);}
});
timer!(timer_start,reovim_timer_start,(h,timeout:i64,repeat:i32,callback:*const Callback)->u64,{
 unsafe{
  let t=(values(h).malloc)(h.size).cast::<u8>();*field::<i32>(h,t,REFS)=1;*field::<bool>(h,t,STOPPED)=false;*field::<bool>(h,t,PAUSED)=false;*field::<i32>(h,t,ERRORS)=0;*field::<i32>(h,t,REPEAT)=repeat;*field::<i64>(h,t,TIMEOUT)=timeout;*field::<i32>(h,t,ID)=*h.next_id as i32;*h.next_id=(*h.next_id).wrapping_add(1);*field::<Callback>(h,t,CALLBACK)= *callback;
  let w=field::<u8>(h,t,WATCHER);(h.initialize)(w.cast(),t.cast());*w.add(h.watcher_offsets[0]).cast::<*mut c_void>()=(h.new_queue)();*w.add(h.watcher_offsets[1]).cast::<bool>()=true;(h.start)(w.cast(),h.due,timeout as u64,timeout as u64);
  let key=*field::<i32>(h,t,ID) as u64;let slot=crate::maps::reovim_map_put_ref(h.map,ptr::addr_of!(key).cast(),8,1,core::mem::size_of::<*mut u8>(),ptr::addr_of!(t).cast(),ptr::null_mut(),ptr::null_mut(),values(h).array);*slot.cast::<*mut u8>()=t;key
 }
});
timer!(timer_due_cb,reovim_timer_due,(h,watcher:*mut c_void,data:*mut c_void)->(),{
 unsafe{
  let _=watcher;let t=data.cast::<u8>();let saved=*h.did_emsg;let before=*h.called_emsg;let pressed=(h.pressed)();
  if *field::<bool>(h,t,STOPPED) || *field::<bool>(h,t,PAUSED){return;}
  *field::<i32>(h,t,REFS)+=1;
  if *field::<i32>(h,t,REPEAT)>=0{*field::<i32>(h,t,REPEAT)-=1;if *field::<i32>(h,t,REPEAT)==0{timer_stop(h,t);}}
  let mut argv=[Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};2];argv[0].kind=NUMBER;argv[0].data.number=i64::from(*field::<i32>(h,t,ID));let mut ret=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
  reovim_callback_call(h.evaluator,field(h,t,CALLBACK),1,argv.as_mut_ptr(),&mut ret);
  if *h.called_emsg>before && *h.did_emsg!=0{*field::<i32>(h,t,ERRORS)+=1;if *h.thrown{(h.discard_exception)();}}
  *h.did_emsg=saved;(h.set_pressed)(pressed);
  if *field::<i32>(h,t,ERRORS)>=3{timer_stop(h,t);}(values(h).clear)(&mut ret);
  if !*field::<bool>(h,t,STOPPED) && *field::<i64>(h,t,TIMEOUT)==0{(h.start)(field(h,t,WATCHER),h.due,0,0);}timer_decref(h,t);
 }
});
timer!(timer_stop_all,reovim_timer_stop_all,(h)->(),{
 unsafe{let mut i=0;while i<(*h.map).set.hash.keys{let t=*(*h.map).values.cast::<*mut u8>().add(i as usize);timer_stop(h,t);i+=1;}}
});
timer!(timer_teardown,reovim_timer_teardown,(h)->(),{unsafe{timer_stop_all(h)}});
crate::foundations::layout!(
    reovim_timer_layout,
    TimerHost {
        evaluator,
        map,
        next_id,
        size,
        offsets,
        watcher_offsets,
        did_emsg,
        called_emsg,
        thrown,
        pressed,
        set_pressed,
        discard_exception,
        initialize,
        new_queue,
        free_queue,
        start,
        stop,
        close,
        due,
        closed
    }
);

timer!(f_timer_info,reovim_f_timer_info,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let v=values(h);
  // The all-timers helper owns list initialization. Avoid allocating a first
  // list that would be overwritten and left on the native GC chain.
  if (*args).kind==UNKNOWN{add_timer_info_all(h,ret);return;}
  crate::value::reovim_tv_list_alloc_ret(v,ret,-1);
  if crate::value::expression::reovim_tv_check_for_number_arg((*h.evaluator).expression,args,0)==0{return;}
  let t=find_timer_by_nr(h,crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()));if !t.is_null() && (!*field::<bool>(h,t,STOPPED) || *field::<i32>(h,t,REFS)>1){add_timer_info(h,ret,t);}
 }
});
timer!(f_timer_pause,reovim_f_timer_pause,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let _=ret;let v=values(h);if (*args).kind!=NUMBER{(v.message)(c"E39: Number expected".as_ptr().cast());return;}
  let paused=crate::value::reovim_tv_get_number_chk(v,args.add(1),ptr::null_mut())!=0;let t=find_timer_by_nr(h,crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()));
  if !t.is_null(){let old=*field::<bool>(h,t,PAUSED);if !old && paused{(h.stop)(field(h,t,WATCHER));}else if old && !paused{let timeout=*field::<i64>(h,t,TIMEOUT) as u64;(h.start)(field(h,t,WATCHER),h.due,timeout,timeout);}*field::<bool>(h,t,PAUSED)=paused;}
 }
});
timer!(f_timer_start,reovim_f_timer_start,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let v=values(h);let mut repeat=1;(*ret).data.number= -1;if ((*h.evaluator).secure)(){return;}
  if (*args.add(2)).kind!=UNKNOWN{
   if crate::value::expression::reovim_tv_check_for_nonnull_dict_arg((*h.evaluator).expression,args,2)==0{return;}
   let item=crate::value::reovim_tv_dict_find(v,(*args.add(2)).data.dict,c"repeat".as_ptr().cast(),6);
   if !item.is_null(){repeat=crate::value::reovim_tv_get_number_chk(v,ptr::addr_of!((*item).value),ptr::null_mut()) as i32;if repeat==0{repeat=1;}}
  }
  let mut cb=core::mem::MaybeUninit::<Callback>::uninit();if !reovim_callback_from_typval(h.evaluator,cb.as_mut_ptr(),args.add(1)){return;}
  (*ret).data.number=timer_start(h,crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()),repeat,cb.as_ptr()) as i64;
 }
});
timer!(f_timer_stop,reovim_f_timer_stop,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;if crate::value::expression::reovim_tv_check_for_number_arg((*h.evaluator).expression,args,0)==0{return;}let t=find_timer_by_nr(h,crate::value::reovim_tv_get_number_chk(values(h),args,ptr::null_mut()));if !t.is_null(){timer_stop(h,t);}}
});
timer!(f_timer_stopall,reovim_f_timer_stopall,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=(args,ret);timer_stop_all(h);}
});

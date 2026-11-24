//! Timer lifetime and callback control; platform watcher storage stays opaque.
use super::retired::hosts;
use super::*;
pub type TimerHost = u8;
/// `sizeof(timer_T)`
const TIMER_SIZE: usize = 240;
/// `offsetof(timer_T, tw)`, `timer_id`, `repeat_count`, `refcount`, `emsg_count`, `timeout`,
/// `stopped`, `paused`, `callback`
const OFFSETS: [usize; 9] = [0, 192, 196, 200, 204, 208, 216, 217, 224];
/// `offsetof(TimeWatcher, events)`, `blockable`
const WATCHER_OFFSETS: [usize; 2] = [176, 184];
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
unsafe fn field<T>(t: *mut u8, index: usize) -> *mut T {
    unsafe { t.add(OFFSETS[index]).cast() }
}
unsafe fn values() -> &'static ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
fn timer_map() -> *mut crate::maps::Map {
    (&raw mut hosts::timers).cast()
}
macro_rules! timer {
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host layouts and callbacks obey native main-thread timer lifetime contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(_host:*const TimerHost,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
timer!(find_timer_by_nr,reovim_timer_find,(number:i64)->*mut u8,{
 unsafe{let key=number as u64;let empty=ptr::null_mut::<u8>();let slot=crate::maps::reovim_map_get(timer_map(),ptr::addr_of!(key).cast(),8,1,core::mem::size_of::<*mut u8>(),ptr::addr_of!(empty).cast(),values().array());*slot.cast::<*mut u8>()}
});
timer!(add_timer_info,reovim_timer_info,(ret:*mut Value,t:*mut u8)->(),{
 unsafe{
  let ev = crate::host_tables::evaluator();
  let v=values();let d=crate::value::reovim_tv_dict_alloc(v);crate::value::reovim_tv_list_append_dict(v,(*ret).data.list,d);
  for (key,number) in [(c"id".as_ptr(),i64::from(*field::<i32>(t,ID))),(c"time".as_ptr(),*field::<i64>(t,TIMEOUT)),(c"paused".as_ptr(),i64::from(*field::<bool>(t,PAUSED))),(c"repeat".as_ptr(),i64::from((*field::<i32>(t,REPEAT)).max(-1)))]{crate::value::reovim_tv_dict_add_nr(v,d,key.cast(),garray::string_len(key.cast()),number);}
  let item=crate::value::reovim_tv_dict_item_alloc_len(v,c"callback".as_ptr().cast(),8);if crate::value::reovim_tv_dict_add(v,d,item)==0{crate::allocation::xfree(item.cast());return;}
  crate::value::expression::reovim_callback_put((*ev).expression(),field(t,CALLBACK),ptr::addr_of_mut!((*item).value));
 }
});
timer!(add_timer_info_all,reovim_timer_info_all,(ret:*mut Value)->(),{
 unsafe{let map = timer_map(); crate::value::reovim_tv_list_alloc_ret(values(),ret,(*map).set.hash.keys as isize);let mut i=0;while i<(*map).set.hash.keys{let t=*(*map).values.cast::<*mut u8>().add(i as usize);if !*field::<bool>(t,STOPPED) || *field::<i32>(t,REFS)>1{add_timer_info(ret,t);}i+=1;}}
});
timer!(timer_decref,reovim_timer_decref,(t:*mut u8)->(),{
 unsafe{let refs=field::<i32>(t,REFS);*refs-=1;if *refs==0{crate::allocation::xfree(t.cast());}}
});
timer!(timer_stop,reovim_timer_stop,(t:*mut u8)->(),{
 unsafe{if *field::<bool>(t,STOPPED){return;}*field::<bool>(t,STOPPED)=true;let w=field::<c_void>(t,WATCHER);crate::event::watchers::entry_time_watcher_stop(w);crate::event::watchers::entry_time_watcher_close(w,Some(super::retired::timer_close_cb));}
});
timer!(timer_close_cb,reovim_timer_closed,(watcher:*mut c_void,data:*mut c_void)->(),{
 unsafe{let _=watcher;let ev = crate::host_tables::evaluator();let t=data.cast::<u8>();let w=field::<u8>(t,WATCHER);crate::event::multiqueue::entry_multiqueue_free((*w.add(WATCHER_OFFSETS[0]).cast::<*mut c_void>()).cast());crate::value::expression::reovim_callback_free((*ev).expression(),field(t,CALLBACK));let mut key=*field::<i32>(t,ID) as u64;let mut removed=core::mem::MaybeUninit::<*mut u8>::uninit();crate::maps::reovim_map_del(timer_map(),ptr::addr_of_mut!(key).cast(),8,1,core::mem::size_of::<*mut u8>(),removed.as_mut_ptr().cast(),ptr::null_mut(),values().array());timer_decref(t);}
});
timer!(timer_start,reovim_timer_start,(timeout:i64,repeat:i32,callback:*const Callback)->u64,{
 unsafe{
  let t=crate::allocation::xmalloc(TIMER_SIZE).cast::<u8>();*field::<i32>(t,REFS)=1;*field::<bool>(t,STOPPED)=false;*field::<bool>(t,PAUSED)=false;*field::<i32>(t,ERRORS)=0;*field::<i32>(t,REPEAT)=repeat;*field::<i64>(t,TIMEOUT)=timeout;*field::<i32>(t,ID)=hosts::last_timer_id as i32;hosts::last_timer_id=hosts::last_timer_id.wrapping_add(1);*field::<Callback>(t,CALLBACK)= *callback;
  let w=field::<u8>(t,WATCHER);hosts::reovim_timer_initialize(w.cast(),t.cast());*w.add(WATCHER_OFFSETS[0]).cast::<*mut c_void>()=hosts::reovim_timer_new_queue();*w.add(WATCHER_OFFSETS[1]).cast::<bool>()=true;crate::event::watchers::entry_time_watcher_start(w.cast(),hosts::reovim_timer_due_cb,timeout as u64,timeout as u64);
  let key=*field::<i32>(t,ID) as u64;let slot=crate::maps::reovim_map_put_ref(timer_map(),ptr::addr_of!(key).cast(),8,1,core::mem::size_of::<*mut u8>(),ptr::addr_of!(t).cast(),ptr::null_mut(),ptr::null_mut(),values().array());*slot.cast::<*mut u8>()=t;key
 }
});
timer!(timer_due_cb,reovim_timer_due,(watcher:*mut c_void,data:*mut c_void)->(),{
 unsafe{
  let _=watcher;let ev = crate::host_tables::evaluator();let t=data.cast::<u8>();let saved=*hosts::did_emsg_ptr();let before=hosts::called_emsg();let pressed=hosts::get_pressedreturn();
  if *field::<bool>(t,STOPPED) || *field::<bool>(t,PAUSED){return;}
  *field::<i32>(t,REFS)+=1;
  if *field::<i32>(t,REPEAT)>=0{*field::<i32>(t,REPEAT)-=1;if *field::<i32>(t,REPEAT)==0{timer_stop(t);}}
  let mut argv=[Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};2];argv[0].kind=NUMBER;argv[0].data.number=i64::from(*field::<i32>(t,ID));let mut ret=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
  reovim_callback_call(ev,field(t,CALLBACK),1,argv.as_mut_ptr(),&mut ret);
  if hosts::called_emsg()>before && *hosts::did_emsg_ptr()!=0{*field::<i32>(t,ERRORS)+=1;if hosts::did_throw(){crate::ex_eval::retired::c_discard_current_exception();}}
  *hosts::did_emsg_ptr()=saved;hosts::set_pressedreturn(pressed);
  if *field::<i32>(t,ERRORS)>=3{timer_stop(t);}crate::value::typval_retired::entry_tv_clear(&mut ret);
  if !*field::<bool>(t,STOPPED) && *field::<i64>(t,TIMEOUT)==0{crate::event::watchers::entry_time_watcher_start(field(t,WATCHER),hosts::reovim_timer_due_cb,0,0);}timer_decref(t);
 }
});
timer!(timer_stop_all,reovim_timer_stop_all,()->(),{
 unsafe{let map = timer_map(); let mut i=0;while i<(*map).set.hash.keys{let t=*(*map).values.cast::<*mut u8>().add(i as usize);timer_stop(t);i+=1;}}
});
timer!(timer_teardown,reovim_timer_teardown,()->(),{unsafe{timer_stop_all()}});

timer!(f_timer_info,reovim_f_timer_info,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let ev = crate::host_tables::evaluator();
  let v=values();
  // The all-timers helper owns list initialization. Avoid allocating a first
  // list that would be overwritten and left on the native GC chain.
  if (*args).kind==UNKNOWN{add_timer_info_all(ret);return;}
  crate::value::reovim_tv_list_alloc_ret(v,ret,-1);
  if crate::value::expression::reovim_tv_check_for_number_arg((*ev).expression(),args,0)==0{return;}
  let t=find_timer_by_nr(crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()));if !t.is_null() && (!*field::<bool>(t,STOPPED) || *field::<i32>(t,REFS)>1){add_timer_info(ret,t);}
 }
});
timer!(f_timer_pause,reovim_f_timer_pause,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let _=ret;let v=values();if (*args).kind!=NUMBER{(crate::value::typval_retired::reovim_value_message)(c"E39: Number expected".as_ptr().cast());return;}
  let paused=crate::value::reovim_tv_get_number_chk(v,args.add(1),ptr::null_mut())!=0;let t=find_timer_by_nr(crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()));
  if !t.is_null(){let old=*field::<bool>(t,PAUSED);if !old && paused{crate::event::watchers::entry_time_watcher_stop(field(t,WATCHER));}else if old && !paused{let timeout=*field::<i64>(t,TIMEOUT) as u64;crate::event::watchers::entry_time_watcher_start(field(t,WATCHER),hosts::reovim_timer_due_cb,timeout,timeout);}*field::<bool>(t,PAUSED)=paused;}
 }
});
timer!(f_timer_start,reovim_f_timer_start,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let ev = crate::host_tables::evaluator();
  let v=values();let mut repeat=1;(*ret).data.number= -1;if (*ev).secure(){return;}
  if (*args.add(2)).kind!=UNKNOWN{
   if crate::value::expression::reovim_tv_check_for_nonnull_dict_arg((*ev).expression(),args,2)==0{return;}
   let item=crate::value::reovim_tv_dict_find(v,(*args.add(2)).data.dict,c"repeat".as_ptr().cast(),6);
   if !item.is_null(){repeat=crate::value::reovim_tv_get_number_chk(v,ptr::addr_of!((*item).value),ptr::null_mut()) as i32;if repeat==0{repeat=1;}}
  }
  let mut cb=core::mem::MaybeUninit::<Callback>::uninit();if !reovim_callback_from_typval(ev,cb.as_mut_ptr(),args.add(1)){return;}
  (*ret).data.number=timer_start(crate::value::reovim_tv_get_number_chk(v,args,ptr::null_mut()),repeat,cb.as_ptr()) as i64;
 }
});
timer!(f_timer_stop,reovim_f_timer_stop,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;let ev = crate::host_tables::evaluator();if crate::value::expression::reovim_tv_check_for_number_arg((*ev).expression(),args,0)==0{return;}let t=find_timer_by_nr(crate::value::reovim_tv_get_number_chk(values(),args,ptr::null_mut()));if !t.is_null(){timer_stop(t);}}
});
timer!(f_timer_stopall,reovim_f_timer_stopall,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=(args,ret);timer_stop_all();}
});

//! Iterative container marking shares the native GC stacks and allocation contract.
use super::retired::hosts;
use super::*;
use crate::value::expression::{DictWatcher, Partial};
#[repr(C)]
pub struct HashStack {
    table: *mut HashTable,
    previous: *mut HashStack,
}
#[repr(C)]
pub struct ListStack {
    list: *mut List,
    previous: *mut ListStack,
}
pub type GcHost = u8;
/// `offsetof(buf_T, b_next)`, `b_bufvar + di_tv`, `b_prompt_callback`, `b_prompt_interrupt`,
/// `b_cfu_cb`, `b_ofu_cb`, `b_tsrfu_cb`, `b_tfu_cb`, `b_ffu_cb`, `b_p_cpt_cb`, `b_p_cpt_count`
pub(super) const BUFFER_OFFSETS: [usize; 11] = [
    120, 11136, 11184, 11200, 10288, 10312, 10912, 10336, 10360, 10264, 10272,
];
/// `offsetof(tabpage_T, tp_next)`, `tp_firstwin`, `tp_winvar + di_tv`
const TAB_OFFSETS: [usize; 3] = [8, 40, 192];
/// `offsetof(win_T, w_next)`, `w_winvar + di_tv`
const WINDOW_OFFSETS: [usize; 2] = [112, 4128];
/// `offsetof(Channel, on_data)`, `on_stderr`, `on_exit`
const CHANNEL_OFFSETS: [usize; 3] = [1856, 1920, 1984];
/// `offsetof(timer_T, callback)`
const TIMER_OFFSET: usize = 224;

macro_rules! marking {
 ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
  unsafe fn $name($($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host services and C-owned GC stacks satisfy the pinned marking contract.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(_host:*const GcHost,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
 };
}
unsafe fn values() -> &'static ValueHost {
    unsafe { &*(*(*crate::host_tables::evaluator()).expression).value }
}
pub(super) fn user_host() -> *const userfunc::UserFunctionHost {
    (&raw const hosts::reovim_user_function_host).cast()
}
unsafe fn callback(
    cb: *mut Callback,
    id: i32,
    hash: *mut *mut HashStack,
    list: *mut *mut ListStack,
) -> bool {
    unsafe {
        match (*cb).kind {
            0 | 1 => false,
            2 => {
                let mut tv = Value {
                    kind: PARTIAL,
                    lock: 0,
                    data: Payload {
                        pointer: (*cb).data.pointer,
                    },
                };
                set_ref_in_item(&mut tv, id, hash, list)
            }
            3 => hosts::abort(),
            _ => unreachable!(),
        }
    }
}
marking!(set_ref_in_ht,reovim_gc_hash,(table:*mut HashTable,id:i32,list:*mut *mut ListStack)->bool,{
 unsafe{
  let v=values();let mut hash=ptr::null_mut::<HashStack>();let mut table=table;let mut abort=false;
  loop{
   if !abort{let mut todo=(*table).used;let mut slot=(*table).array;
    while todo>0{if !(*slot).key.is_null() && (*slot).key!=v.removed{todo-=1;abort=abort || set_ref_in_item(ptr::addr_of_mut!((*crate::value::dict_slot_item(slot)).value),id,&mut hash,list);}slot=slot.add(1);}
   }
   if hash.is_null(){break;}table=(*hash).table;let old=hash;hash=(*hash).previous;(v.free)(old.cast());
  }abort
 }
});
marking!(set_ref_in_list_items,reovim_gc_list,(list:*mut List,id:i32,hash:*mut *mut HashStack)->bool,{
 unsafe{
  let v=values();let mut stack=ptr::null_mut::<ListStack>();let mut list=list;let mut abort=false;
  loop{let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};while !item.is_null(){if abort{break;}abort=set_ref_in_item(ptr::addr_of_mut!((*item).value),id,hash,&mut stack);item=(*item).next;}
   if stack.is_null(){break;}list=(*stack).list;let old=stack;stack=(*stack).previous;(v.free)(old.cast());
  }abort
 }
});
marking!(set_ref_in_item_dict,reovim_gc_dict,(dict:*mut Dict,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{
  if dict.is_null() || (*dict).copy_id==id{return false;}(*dict).copy_id=id;
  if hash.is_null(){return set_ref_in_ht(ptr::addr_of_mut!((*dict).table),id,list);}
  let node=(values().malloc)(core::mem::size_of::<HashStack>()).cast::<HashStack>();ptr::write(node,HashStack{table:ptr::addr_of_mut!((*dict).table),previous:*hash});*hash=node;
  let head=ptr::addr_of_mut!((*dict).watchers);let mut node=(*head).next;
  while node!=head{let watcher=node.cast::<u8>().sub(core::mem::offset_of!(DictWatcher,node)).cast::<DictWatcher>();let _=callback(ptr::addr_of_mut!((*watcher).callback),id,hash,list);node=(*node).next;}
  false
 }
});
marking!(set_ref_in_item_list,reovim_gc_item_list,(value:*mut List,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{
  if value.is_null() || (*value).copy_id==id{return false;}(*value).copy_id=id;
  if list.is_null(){return set_ref_in_list_items(value,id,hash);}
  let node=(values().malloc)(core::mem::size_of::<ListStack>()).cast::<ListStack>();ptr::write(node,ListStack{list:value,previous:*list});*list=node;false
 }
});
marking!(set_ref_in_item_partial,reovim_gc_partial,(partial:*mut Partial,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{
  if partial.is_null() || (*partial).copy_id==id{return false;}(*partial).copy_id=id;
  let mut abort=userfunc::reovim_user_set_ref_in_func(user_host(),(*partial).name,(*partial).func.cast(),id);
  if !(*partial).dict.is_null(){let mut tv=Value{kind:DICT,lock:0,data:Payload{dict:(*partial).dict}};abort=abort || set_ref_in_item(&mut tv,id,hash,list);}
  for i in 0..(*partial).argc{abort=abort || set_ref_in_item((*partial).argv.add(i as usize),id,hash,list);}abort
 }
});
marking!(set_ref_in_item,reovim_gc_item,(tv:*mut Value,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{match (*tv).kind{
  DICT=>set_ref_in_item_dict((*tv).data.dict,id,hash,list),
  LIST=>set_ref_in_item_list((*tv).data.list,id,hash,list),
  FUNC=>userfunc::reovim_user_set_ref_in_func(user_host(),(*tv).data.string,ptr::null_mut(),id),
  PARTIAL=>set_ref_in_item_partial((*tv).data.pointer.cast(),id,hash,list),
  _=>false,
 }}
});
crate::foundations::layout!(
    reovim_gc_layout,
    HashStack { table, previous },
    ListStack { list, previous }
);

marking!(free_unref_items,reovim_gc_free_unref,(id:i32)->i32,{
 unsafe{
  let v=values();let mut freed=false;
  // This native global is mutable; ValueHost exposes read access to ordinary
  // free kernels while this collector alone owns the two-pass transition.
  *v.in_free.cast_mut()=true;
  let mut dict=*v.gc_dict;
  while !dict.is_null(){if (*dict).copy_id & !1 != id & !1{crate::value::reovim_tv_dict_free_contents(v,dict);freed=true;}dict=(*dict).used_next;}
  let mut list=*v.gc_list;
  while !list.is_null(){if (*list).copy_id & !1 != id & !1 && (*list).watch.is_null(){crate::value::reovim_tv_list_free_contents(v,list);freed=true;}list=(*list).used_next;}
  let mut dict=*v.gc_dict;
  while !dict.is_null(){let next=(*dict).used_next;if (*dict).copy_id & !1 != id & !1{crate::value::reovim_tv_dict_free_dict(v,dict);}dict=next;}
  let mut list=*v.gc_list;
  while !list.is_null(){let next=(*list).used_next;if (*list).copy_id & !1 != id & !1 && (*list).watch.is_null(){crate::value::reovim_tv_list_free_list(v,list);}list=next;}
  *v.in_free.cast_mut()=false;i32::from(freed)
 }
});

unsafe fn pointer_at(base: *mut u8, offset: usize) -> *mut u8 {
    unsafe { *base.add(offset).cast::<*mut u8>() }
}
marking!(garbage_collect_globvars,reovim_gc_globals,(id:i32)->i32,{
 unsafe{i32::from(set_ref_in_ht(hosts::reovim_gc_global_table(),id,ptr::null_mut()))}
});
marking!(garbage_collect_vimvars,reovim_gc_vimvars,(id:i32)->bool,{
 unsafe{set_ref_in_ht(hosts::reovim_gc_vim_table(),id,ptr::null_mut())}
});
marking!(garbage_collect_scriptvars,reovim_gc_scripts,(id:i32)->bool,{
 unsafe{let mut abort=false;let mut i=1;while i<=hosts::reovim_gc_script_count(){abort=abort || set_ref_in_ht(hosts::reovim_gc_script_table(i),id,ptr::null_mut());i+=1;}abort}
});
pub(crate) unsafe fn collect(testing: bool) -> bool {
    unsafe {
        reovim_gc_collect(
            (*crate::api::helpers::reovim_api_helpers_host.evaluator).gc,
            testing,
        )
    }
}

marking!(garbage_collect,reovim_gc_collect,(testing:bool)->bool,{
 unsafe{
  let ev = crate::host_tables::evaluator();
  if !testing{*hosts::want_garbage_collect_ptr()=false;*hosts::may_garbage_collect_ptr()=false;*hosts::garbage_collect_at_exit_ptr()=false;}
  let stack=(&raw mut hosts::exestack).cast::<GArray>();
  if (*stack).maxlen-(*stack).len>500{
   let growth=((*stack).len/2).max((*stack).growsize);
   if (*stack).len+growth<(*stack).maxlen{
    let bytes=(*stack).itemsize as usize*((*stack).len+growth) as usize;
    let resized=((*values().array).realloc)((*stack).data.cast(),bytes);
    (*stack).maxlen=(*stack).len+growth;(*stack).data=resized.cast();
   }
  }
  let id=super::retired::get_copyID();let mut abort=userfunc::reovim_user_set_ref_in_previous_funccal(user_host(),id);
  abort=abort || garbage_collect_scriptvars(id);
  let mut buffer=hosts::firstbuf().cast::<u8>();
  while !buffer.is_null(){
   abort=abort || set_ref_in_item(buffer.add(BUFFER_OFFSETS[1]).cast(),id,ptr::null_mut(),ptr::null_mut());
   for offset in &BUFFER_OFFSETS[2..9]{abort=abort || callback(buffer.add(*offset).cast(),id,ptr::null_mut(),ptr::null_mut());}
   let cpt=pointer_at(buffer,BUFFER_OFFSETS[9]).cast::<Callback>();
   if !abort && !cpt.is_null(){abort=abort || crate::input::complete::retired::set_ref_in_cpt_callbacks(cpt.cast(),*buffer.add(BUFFER_OFFSETS[10]).cast::<i32>(),id);}
   buffer=pointer_at(buffer,BUFFER_OFFSETS[0]);
  }
  abort = abort || crate::input::complete::retired::set_ref_in_insexpand_funcs(id);
  abort = abort || hosts::set_ref_in_opfunc(id);
  abort = abort || crate::tag::retired::set_ref_in_tagfunc(id);
  abort = abort || hosts::set_ref_in_findfunc(id);
  let mut tab=hosts::first_tabpage().cast::<u8>();
  while !tab.is_null(){
   let mut window=if tab==hosts::curtab().cast::<u8>(){hosts::firstwin().cast::<u8>()}else{pointer_at(tab,TAB_OFFSETS[1])};
   while !window.is_null(){abort=abort || set_ref_in_item(window.add(WINDOW_OFFSETS[1]).cast(),id,ptr::null_mut(),ptr::null_mut());window=pointer_at(window,WINDOW_OFFSETS[0]);}
   tab=pointer_at(tab,TAB_OFFSETS[0]);
  }
  let mut i=0;while i<hosts::reovim_gc_autocmd_count(){let window=hosts::reovim_gc_autocmd_window(i);if !window.is_null(){abort=abort || set_ref_in_item(window.add(WINDOW_OFFSETS[1]).cast(),id,ptr::null_mut(),ptr::null_mut());}i+=1;}
  let mut cursor=ptr::null();loop{cursor=hosts::reovim_gc_register_next(cursor);if cursor.is_null(){break;}}
  let mut cursor=ptr::null();loop{cursor=hosts::reovim_gc_mark_next(cursor);if cursor.is_null(){break;}}
  let mut tab=hosts::first_tabpage().cast::<u8>();while !tab.is_null(){abort=abort || set_ref_in_item(tab.add(TAB_OFFSETS[2]).cast(),id,ptr::null_mut(),ptr::null_mut());tab=pointer_at(tab,TAB_OFFSETS[0]);}
  abort=abort || garbage_collect_globvars(id)!=0;
  abort=abort || userfunc::reovim_user_set_ref_in_call_stack(user_host(),id);
  abort=abort || userfunc::reovim_user_set_ref_in_functions(user_host(),id);
  let channels = (&raw mut hosts::channels).cast::<crate::maps::Map>();
  let mut i=0;while i<(*channels).set.hash.keys{
   let channel=*(*channels).values.cast::<*mut u8>().add(i as usize);
   let _=reovim_set_ref_in_callback_reader(ev,channel.add(CHANNEL_OFFSETS[0]).cast(),id,ptr::null_mut(),ptr::null_mut());
   let _=reovim_set_ref_in_callback_reader(ev,channel.add(CHANNEL_OFFSETS[1]).cast(),id,ptr::null_mut(),ptr::null_mut());
   let _=callback(channel.add(CHANNEL_OFFSETS[2]).cast(),id,ptr::null_mut(),ptr::null_mut());i+=1;
  }
  let timers = (&raw mut hosts::timers).cast::<crate::maps::Map>();
  let mut i=0;while i<(*timers).set.hash.keys{let timer=*(*timers).values.cast::<*mut u8>().add(i as usize);let _=callback(timer.add(TIMER_OFFSET).cast(),id,ptr::null_mut(),ptr::null_mut());i+=1;}
  abort=abort || userfunc::reovim_user_set_ref_in_func_args(user_host(),id);
  abort=abort || garbage_collect_vimvars(id);
  abort=abort || crate::quickfix::retired::set_ref_in_quickfix(id);
  if !abort{let freed=free_unref_items(id)!=0;userfunc::reovim_user_free_unref_funccal(user_host(),id,i32::from(testing)) || freed}
  else{if hosts::p_verbose()>0{hosts::reovim_gc_aborted();}false}
 }
});

marking!(f_garbagecollect,reovim_f_garbagecollect,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;*hosts::want_garbage_collect_ptr()=true;if (*args).kind!=UNKNOWN && crate::value::reovim_tv_get_number_chk(values(),args,ptr::null_mut())==1{*hosts::garbage_collect_at_exit_ptr()=true;}}
});

pub(crate) mod direct {
    use super::{HashStack, HashTable, List, ListStack, reovim_gc_hash, reovim_gc_list};

    pub(crate) unsafe fn set_ref_in_ht(
        table: *mut HashTable,
        id: i32,
        list: *mut *mut ListStack,
    ) -> bool {
        unsafe { reovim_gc_hash(crate::host_tables::gc(), table, id, list) }
    }

    pub(crate) unsafe fn set_ref_in_list_items(
        list: *mut List,
        id: i32,
        hash: *mut *mut HashStack,
    ) -> bool {
        unsafe { reovim_gc_list(crate::host_tables::gc(), list, id, hash) }
    }
}

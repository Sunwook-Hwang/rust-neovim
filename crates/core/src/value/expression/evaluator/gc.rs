//! Iterative container marking shares the native GC stacks and allocation contract.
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
#[repr(C)]
pub struct GcHost {
    evaluator: *const EvaluatorHost,
    pub(super) user: *const userfunc::UserFunctionHost,
    fatal: unsafe extern "C" fn() -> !,
    pub(super) root: *const GcRootHost,
}
macro_rules! marking {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&GcHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host services and C-owned GC stacks satisfy the pinned marking contract.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const GcHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &GcHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn callback(
    h: &GcHost,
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
                set_ref_in_item(h, &mut tv, id, hash, list)
            }
            3 => (h.fatal)(),
            _ => unreachable!(),
        }
    }
}
marking!(set_ref_in_ht,reovim_gc_hash,(h,table:*mut HashTable,id:i32,list:*mut *mut ListStack)->bool,{
 unsafe{
  let v=values(h);let mut hash=ptr::null_mut::<HashStack>();let mut table=table;let mut abort=false;
  loop{
   if !abort{let mut todo=(*table).used;let mut slot=(*table).array;
    while todo>0{if !(*slot).key.is_null() && (*slot).key!=v.removed{todo-=1;abort=abort || set_ref_in_item(h,ptr::addr_of_mut!((*crate::value::dict_slot_item(slot)).value),id,&mut hash,list);}slot=slot.add(1);}
   }
   if hash.is_null(){break;}table=(*hash).table;let old=hash;hash=(*hash).previous;(v.free)(old.cast());
  }abort
 }
});
marking!(set_ref_in_list_items,reovim_gc_list,(h,list:*mut List,id:i32,hash:*mut *mut HashStack)->bool,{
 unsafe{
  let v=values(h);let mut stack=ptr::null_mut::<ListStack>();let mut list=list;let mut abort=false;
  loop{let mut item=if list.is_null(){ptr::null_mut()}else{(*list).first};while !item.is_null(){if abort{break;}abort=set_ref_in_item(h,ptr::addr_of_mut!((*item).value),id,hash,&mut stack);item=(*item).next;}
   if stack.is_null(){break;}list=(*stack).list;let old=stack;stack=(*stack).previous;(v.free)(old.cast());
  }abort
 }
});
marking!(set_ref_in_item_dict,reovim_gc_dict,(h,dict:*mut Dict,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{
  if dict.is_null() || (*dict).copy_id==id{return false;}(*dict).copy_id=id;
  if hash.is_null(){return set_ref_in_ht(h,ptr::addr_of_mut!((*dict).table),id,list);}
  let node=(values(h).malloc)(core::mem::size_of::<HashStack>()).cast::<HashStack>();ptr::write(node,HashStack{table:ptr::addr_of_mut!((*dict).table),previous:*hash});*hash=node;
  let head=ptr::addr_of_mut!((*dict).watchers);let mut node=(*head).next;
  while node!=head{let watcher=node.cast::<u8>().sub(core::mem::offset_of!(DictWatcher,node)).cast::<DictWatcher>();let _=callback(h,ptr::addr_of_mut!((*watcher).callback),id,hash,list);node=(*node).next;}
  false
 }
});
marking!(set_ref_in_item_list,reovim_gc_item_list,(h,value:*mut List,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{
  if value.is_null() || (*value).copy_id==id{return false;}(*value).copy_id=id;
  if list.is_null(){return set_ref_in_list_items(h,value,id,hash);}
  let node=(values(h).malloc)(core::mem::size_of::<ListStack>()).cast::<ListStack>();ptr::write(node,ListStack{list:value,previous:*list});*list=node;false
 }
});
marking!(set_ref_in_item_partial,reovim_gc_partial,(h,partial:*mut Partial,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{
  if partial.is_null() || (*partial).copy_id==id{return false;}(*partial).copy_id=id;
  let mut abort=userfunc::reovim_user_set_ref_in_func(h.user,(*partial).name,(*partial).func.cast(),id);
  if !(*partial).dict.is_null(){let mut tv=Value{kind:DICT,lock:0,data:Payload{dict:(*partial).dict}};abort=abort || set_ref_in_item(h,&mut tv,id,hash,list);}
  for i in 0..(*partial).argc{abort=abort || set_ref_in_item(h,(*partial).argv.add(i as usize),id,hash,list);}abort
 }
});
marking!(set_ref_in_item,reovim_gc_item,(h,tv:*mut Value,id:i32,hash:*mut *mut HashStack,list:*mut *mut ListStack)->bool,{
 unsafe{match (*tv).kind{
  DICT=>set_ref_in_item_dict(h,(*tv).data.dict,id,hash,list),
  LIST=>set_ref_in_item_list(h,(*tv).data.list,id,hash,list),
  FUNC=>userfunc::reovim_user_set_ref_in_func(h.user,(*tv).data.string,ptr::null_mut(),id),
  PARTIAL=>set_ref_in_item_partial(h,(*tv).data.pointer.cast(),id,hash,list),
  _=>false,
 }}
});
crate::foundations::layout!(
    reovim_gc_layout,
    GcHost {
        evaluator,
        user,
        fatal,
        root
    },
    HashStack { table, previous },
    ListStack { list, previous }
);

marking!(free_unref_items,reovim_gc_free_unref,(h,id:i32)->i32,{
 unsafe{
  let v=values(h);let mut freed=false;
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

#[repr(C)]
pub struct GcRootHost {
    stack: *mut GArray,
    want: *mut bool,
    may: *mut bool,
    at_exit: *mut bool,
    copy_id: unsafe extern "C" fn() -> i32,
    script_count: unsafe extern "C" fn() -> i32,
    script_table: unsafe extern "C" fn(i32) -> *mut HashTable,
    globals: unsafe extern "C" fn() -> *mut HashTable,
    vimvars: unsafe extern "C" fn() -> *mut HashTable,
    buffers: *mut *mut u8,
    tabs: *mut *mut u8,
    current_tab: *mut *mut u8,
    windows: *mut *mut u8,
    pub(super) buffer_offsets: [usize; 11],
    tab_offsets: [usize; 3],
    window_offsets: [usize; 2],
    autocmd_count: unsafe extern "C" fn() -> i32,
    autocmd_window: unsafe extern "C" fn(i32) -> *mut u8,
    special: [unsafe extern "C" fn(i32) -> bool; 5],
    completions: unsafe extern "C" fn(*mut Callback, i32, i32) -> bool,
    registers: unsafe extern "C" fn(*const c_void) -> *const c_void,
    marks: unsafe extern "C" fn(*const c_void) -> *const c_void,
    channels: *mut crate::maps::Map,
    timers: *mut crate::maps::Map,
    channel_offsets: [usize; 3],
    timer_offset: usize,
    verbose: *const i64,
    aborted_message: unsafe extern "C" fn(),
}
unsafe fn pointer_at(base: *mut u8, offset: usize) -> *mut u8 {
    unsafe { *base.add(offset).cast::<*mut u8>() }
}
marking!(garbage_collect_globvars,reovim_gc_globals,(h,id:i32)->i32,{
 unsafe{i32::from(set_ref_in_ht(h,((*h.root).globals)(),id,ptr::null_mut()))}
});
marking!(garbage_collect_vimvars,reovim_gc_vimvars,(h,id:i32)->bool,{
 unsafe{set_ref_in_ht(h,((*h.root).vimvars)(),id,ptr::null_mut())}
});
marking!(garbage_collect_scriptvars,reovim_gc_scripts,(h,id:i32)->bool,{
 unsafe{let r=&*h.root;let mut abort=false;let mut i=1;while i<=(r.script_count)(){abort=abort || set_ref_in_ht(h,(r.script_table)(i),id,ptr::null_mut());i+=1;}abort}
});
pub(crate) unsafe fn collect(testing: bool) -> bool {
    unsafe {
        reovim_gc_collect(
            (*crate::api::helpers::reovim_api_helpers_host.evaluator).gc,
            testing,
        )
    }
}

marking!(garbage_collect,reovim_gc_collect,(h,testing:bool)->bool,{
 unsafe{
  let r=&*h.root;
  if !testing{*r.want=false;*r.may=false;*r.at_exit=false;}
  let stack=r.stack;
  if (*stack).maxlen-(*stack).len>500{
   let growth=((*stack).len/2).max((*stack).growsize);
   if (*stack).len+growth<(*stack).maxlen{
    let bytes=(*stack).itemsize as usize*((*stack).len+growth) as usize;
    let resized=((*values(h).array).realloc)((*stack).data.cast(),bytes);
    (*stack).maxlen=(*stack).len+growth;(*stack).data=resized.cast();
   }
  }
  let id=(r.copy_id)();let mut abort=userfunc::reovim_user_set_ref_in_previous_funccal(h.user,id);
  abort=abort || garbage_collect_scriptvars(h,id);
  let mut buffer=*r.buffers;
  while !buffer.is_null(){
   abort=abort || set_ref_in_item(h,buffer.add(r.buffer_offsets[1]).cast(),id,ptr::null_mut(),ptr::null_mut());
   for offset in &r.buffer_offsets[2..9]{abort=abort || callback(h,buffer.add(*offset).cast(),id,ptr::null_mut(),ptr::null_mut());}
   let cpt=pointer_at(buffer,r.buffer_offsets[9]).cast::<Callback>();
   if !abort && !cpt.is_null(){abort=abort || (r.completions)(cpt,*buffer.add(r.buffer_offsets[10]).cast::<i32>(),id);}
   buffer=pointer_at(buffer,r.buffer_offsets[0]);
  }
  for service in &r.special[..4]{abort=abort || service(id);}
  let mut tab=*r.tabs;
  while !tab.is_null(){
   let mut window=if tab==*r.current_tab{*r.windows}else{pointer_at(tab,r.tab_offsets[1])};
   while !window.is_null(){abort=abort || set_ref_in_item(h,window.add(r.window_offsets[1]).cast(),id,ptr::null_mut(),ptr::null_mut());window=pointer_at(window,r.window_offsets[0]);}
   tab=pointer_at(tab,r.tab_offsets[0]);
  }
  let mut i=0;while i<(r.autocmd_count)(){let window=(r.autocmd_window)(i);if !window.is_null(){abort=abort || set_ref_in_item(h,window.add(r.window_offsets[1]).cast(),id,ptr::null_mut(),ptr::null_mut());}i+=1;}
  let mut cursor=ptr::null();loop{cursor=(r.registers)(cursor);if cursor.is_null(){break;}}
  let mut cursor=ptr::null();loop{cursor=(r.marks)(cursor);if cursor.is_null(){break;}}
  let mut tab=*r.tabs;while !tab.is_null(){abort=abort || set_ref_in_item(h,tab.add(r.tab_offsets[2]).cast(),id,ptr::null_mut(),ptr::null_mut());tab=pointer_at(tab,r.tab_offsets[0]);}
  abort=abort || garbage_collect_globvars(h,id)!=0;
  abort=abort || userfunc::reovim_user_set_ref_in_call_stack(h.user,id);
  abort=abort || userfunc::reovim_user_set_ref_in_functions(h.user,id);
  let mut i=0;while i<(*r.channels).set.hash.keys{
   let channel=*(*r.channels).values.cast::<*mut u8>().add(i as usize);
   let _=reovim_set_ref_in_callback_reader(h.evaluator,channel.add(r.channel_offsets[0]).cast(),id,ptr::null_mut(),ptr::null_mut());
   let _=reovim_set_ref_in_callback_reader(h.evaluator,channel.add(r.channel_offsets[1]).cast(),id,ptr::null_mut(),ptr::null_mut());
   let _=callback(h,channel.add(r.channel_offsets[2]).cast(),id,ptr::null_mut(),ptr::null_mut());i+=1;
  }
  let mut i=0;while i<(*r.timers).set.hash.keys{let timer=*(*r.timers).values.cast::<*mut u8>().add(i as usize);let _=callback(h,timer.add(r.timer_offset).cast(),id,ptr::null_mut(),ptr::null_mut());i+=1;}
  abort=abort || userfunc::reovim_user_set_ref_in_func_args(h.user,id);
  abort=abort || garbage_collect_vimvars(h,id);
  abort=abort || (r.special[4])(id);
  if !abort{let freed=free_unref_items(h,id)!=0;userfunc::reovim_user_free_unref_funccal(h.user,id,i32::from(testing)) || freed}
  else{if *r.verbose>0{(r.aborted_message)();}false}
 }
});
crate::foundations::layout!(
    reovim_gc_root_layout,
    GcRootHost {
        stack,
        want,
        may,
        at_exit,
        copy_id,
        script_count,
        script_table,
        globals,
        vimvars,
        buffers,
        tabs,
        current_tab,
        windows,
        buffer_offsets,
        tab_offsets,
        window_offsets,
        autocmd_count,
        autocmd_window,
        special,
        completions,
        registers,
        marks,
        channels,
        timers,
        channel_offsets,
        timer_offset,
        verbose,
        aborted_message
    }
);

marking!(f_garbagecollect,reovim_f_garbagecollect,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let _=ret;*(*h.root).want=true;if (*args).kind!=UNKNOWN && crate::value::reovim_tv_get_number_chk(values(h),args,ptr::null_mut())==1{*(*h.root).at_exit=true;}}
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

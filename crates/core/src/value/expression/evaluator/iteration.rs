//! For-loop state owns its container and advances list watches before assignment.
use super::*;
use crate::value::Watch;
#[repr(C)]
pub struct ForInfo {
    semicolon: i32,
    count: i32,
    watch: Watch,
    list: *mut List,
    blob_index: i32,
    blob: *mut Blob,
    string: *mut u8,
    byte_index: i32,
}
#[repr(C)]
pub struct IterationHost {
    evaluator: *const EvaluatorHost,
    emsg_skip: *mut i32,
    diagnostic: unsafe extern "C" fn(i32),
    assign: unsafe extern "C" fn(*mut u8, *mut Value, i32, i32, i32, i32, *mut u8) -> i32,
    compose: unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool,
}
macro_rules! iteration {
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&IterationHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Host services and arguments obey the pinned native loop contract.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const IterationHost,$($arg:$ty),*)->$ret {unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &IterationHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
iteration!(eval_for_line,reovim_iteration_eval,(h,arg:*const u8,error:*mut bool,command:*mut c_void,context:*mut EvalArg)->*mut c_void,{
 unsafe {
  let v=values(h);let fi=(v.calloc)(1,core::mem::size_of::<ForInfo>()).cast::<ForInfo>();*error=true;
  let skip=(*context).flags&1==0;
  let expr=reovim_skip_var_list(h.evaluator,arg,ptr::addr_of_mut!((*fi).count),ptr::addr_of_mut!((*fi).semicolon),false);
  if expr.is_null(){return fi.cast();}
  let expr=crate::text::reovim_text_skipwhite(expr);
  if *expr!=b'i' || *expr.add(1)!=b'n' || !matches!(*expr.add(2),0|b' '|b'\t'){(h.diagnostic)(0);return fi.cast();}
  if skip{*h.emsg_skip+=1;}
  let expr=crate::text::reovim_text_skipwhite(expr.add(2));let mut tv=core::mem::MaybeUninit::<Value>::uninit();let tv=tv.as_mut_ptr();
  if reovim_eval0(h.evaluator,expr,tv,command,context)==1{
   *error=false;
   if !skip{
    match (*tv).kind{
     LIST=>{let list=(*tv).data.list;if list.is_null(){(v.clear)(tv);}else{(*fi).list=list;crate::value::reovim_tv_list_watch_add(v,list,ptr::addr_of_mut!((*fi).watch));(*fi).watch.item=(*list).first;}}
     BLOB=>{if !(*tv).data.blob.is_null(){let mut copy=core::mem::MaybeUninit::<Value>::uninit();crate::value::reovim_tv_blob_copy(v,(*tv).data.blob,copy.as_mut_ptr());(*fi).blob=(*copy.as_ptr()).data.blob;}(v.clear)(tv);}
     STRING=>{(*fi).string=(*tv).data.string;(*tv).data.string=ptr::null_mut();if (*fi).string.is_null(){(*fi).string=(v.malloc)(1).cast();*(*fi).string=0;}}
     _=>{(h.diagnostic)(1);(v.clear)(tv);}
    }
   }
  }
  if skip{*h.emsg_skip-=1;}fi.cast()
 }
});
iteration!(next_for_item,reovim_iteration_next,(h,state:*mut c_void,arg:*mut u8)->bool,{
 unsafe {
  let fi=state.cast::<ForInfo>();let v=values(h);
  if !(*fi).blob.is_null(){
   if (*fi).blob_index>=(*(*fi).blob).array.len{return false;}
   let mut tv=Value{kind:NUMBER,lock:2,data:Payload{number:i64::from(*(*(*fi).blob).array.data.cast::<u8>().add((*fi).blob_index as usize))}};
   (*fi).blob_index+=1;
   return (h.assign)(arg,&mut tv,1,(*fi).semicolon,(*fi).count,0,ptr::null_mut())==1;
  }
  if !(*fi).string.is_null(){
   let start=(*fi).string.add((*fi).byte_index as usize);let len=crate::grapheme::reovim_utfc_ptr2len(start,h.compose);
   if len==0{return false;}
   let bytes=(v.malloc)(len as usize+1).cast::<u8>();ptr::copy_nonoverlapping(start,bytes,len as usize);*bytes.add(len as usize)=0;
   let mut tv=Value{kind:STRING,lock:2,data:Payload{string:bytes}};(*fi).byte_index+=len;
   let result=(h.assign)(arg,&mut tv,1,(*fi).semicolon,(*fi).count,0,ptr::null_mut())==1;
   (v.free)(tv.data.string.cast());return result;
  }
  let item=(*fi).watch.item;if item.is_null(){return false;}
  (*fi).watch.item=(*item).next;
  (h.assign)(arg,ptr::addr_of_mut!((*item).value),1,(*fi).semicolon,(*fi).count,0,ptr::null_mut())==1
 }
});
iteration!(free_for_info,reovim_iteration_free,(h,state:*mut c_void)->(),{
 unsafe{
  let fi=state.cast::<ForInfo>();if fi.is_null(){return;}let v=values(h);
  if !(*fi).list.is_null(){crate::value::reovim_tv_list_watch_remove(v,(*fi).list,ptr::addr_of_mut!((*fi).watch));crate::value::reovim_tv_list_unref(v,(*fi).list);}
  else if !(*fi).blob.is_null(){crate::value::reovim_tv_blob_unref(v,(*fi).blob);}
  else{(v.free)((*fi).string.cast());}(v.free)(fi.cast());
 }
});
crate::foundations::layout!(
    reovim_iteration_layout,
    IterationHost {
        evaluator,
        emsg_skip,
        diagnostic,
        assign,
        compose
    },
    ForInfo {
        semicolon,
        count,
        watch,
        list,
        blob_index,
        blob,
        string,
        byte_index
    }
);

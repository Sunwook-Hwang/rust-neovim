//! Lvalue traversal keeps recursive parsing and container lookup in Rust.
use super::retired::hosts;
use super::*;
pub type LValueHost = u8;
macro_rules! lvalue {
    ($name:ident,$symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
        // Original native signatures are retained at this ABI boundary.
        #[allow(clippy::too_many_arguments)]
        unsafe fn $name($($arg:$ty),*)->$ret {$body}
        /// # Safety
        /// Native arguments and host services satisfy the pinned lvalue contract.
        pub unsafe extern "C" fn $symbol(_host:*const LValueHost,$($arg:$ty),*)->$ret{unsafe{$name($($arg),*)}}
    };
}
unsafe fn values() -> &'static ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
fn user_host() -> *const userfunc::UserFunctionHost {
    (&raw const hosts::reovim_user_function_host).cast()
}
unsafe fn copy_key(key: *const u8, len: usize) -> *mut u8 {
    unsafe {
        let out = crate::allocation::xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(key, out, len);
        *out.add(len) = 0;
        out
    }
}
unsafe fn lua_value(tv: *const Value) -> bool {
    unsafe {
        (*tv).kind == PARTIAL
            && (*crate::host_tables::evaluator()).is_lua_partial((*tv).data.pointer.cast())
    }
}
lvalue!(get_lval_dict_item,reovim_lvalue_dict_item,(lp:*mut LValue,name:*mut u8,key:*mut u8,length:i32,end:*mut *mut u8,first:*mut Value,flags:i32,unlet:bool,result:*mut Value)->i32,{
    unsafe {
        let ev = crate::host_tables::evaluator();
        let v=values();let p=*end;let mut buffer=[0u8;65];let key=if length==-1{crate::value::reovim_tv_get_string_buf_chk(v,first,buffer.as_mut_ptr()).cast_mut()}else{key};
        (*lp).list=ptr::null_mut();
        if (*(*lp).tv).data.dict.is_null(){let dict=crate::value::reovim_tv_dict_alloc(v);(*(*lp).tv).data.dict=dict;(*dict).refs+=1;}
        (*lp).dict=(*(*lp).tv).data.dict;(*lp).dict_item=crate::value::reovim_tv_dict_find(v,(*lp).dict,key,length as isize);
        if !result.is_null() && (*(*lp).dict).scope!=0{
            let saved=if length!=-1{let byte=*key.add(length as usize);*key.add(length as usize)=0;byte}else{0};
            let wrong=((*(*lp).dict).scope==2 && matches!((*result).kind,FUNC|PARTIAL) && reovim_var_wrong_func_name(ev,key,(*lp).dict_item.is_null())) || !reovim_valid_varname(ev,key);
            if length!=-1{*key.add(length as usize)=saved;}
if wrong{return 0;}
        }
        if !(*lp).dict_item.is_null() && lua_value(ptr::addr_of!((*(*lp).dict_item).value)) && length==-1 && result.is_null(){hosts::reovim_lvalue_diagnostic(12,c"v:['lua']".as_ptr().cast(),0);return 0;}
        if (*lp).dict_item.is_null(){
            if (*lp).dict==hosts::get_vimvar_dict() || ptr::addr_of_mut!((*(*lp).dict).table)==userfunc::reovim_user_get_funccal_args_ht(user_host()){hosts::reovim_lvalue_diagnostic(0,name,0);return 0;}
            if matches!(*p,b'['|b'.') || unlet{if flags&2==0{hosts::reovim_lvalue_diagnostic(1,key,0);}return 0;}
            (*lp).key=copy_key(key,if length==-1{garray::string_len(key)}else{length as usize});*end=p;return 2;
        }
        if flags&16==0 && (reovim_var_check_ro(ev,i32::from((*(*lp).dict_item).flags),name,p.offset_from(name) as usize) || reovim_var_check_lock(ev,i32::from((*(*lp).dict_item).flags),name,p.offset_from(name) as usize)){return 0;}
        (*lp).tv=ptr::addr_of_mut!((*(*lp).dict_item).value);1
    }
});
lvalue!(get_lval_blob,reovim_lvalue_blob,(lp:*mut LValue,first:*mut Value,last:*mut Value,empty:bool,quiet:bool)->i32,{
    unsafe {
        let v=values();let blob=(*(*lp).tv).data.blob;let len=if blob.is_null(){0}else{(*blob).array.len};
        (*lp).first=if empty{0}else{crate::value::reovim_tv_get_number_chk(v,first,ptr::null_mut()) as i32};
        if crate::value::reovim_tv_blob_check_index(v,len,i64::from((*lp).first),quiet)==0{return 0;}
        if (*lp).range && !(*lp).empty_end{(*lp).last=crate::value::reovim_tv_get_number_chk(v,last,ptr::null_mut()) as i32;if crate::value::reovim_tv_blob_check_range(v,len,i64::from((*lp).first),i64::from((*lp).last),quiet)==0{return 0;}}
        (*lp).blob=(*(*lp).tv).data.blob;(*lp).tv=ptr::null_mut();1
    }
});
lvalue!(get_lval_list,reovim_lvalue_list,(lp:*mut LValue,first:*mut Value,last:*mut Value,empty:bool,flags:i32,quiet:bool)->i32,{
    unsafe {
        let _=flags;let v=values();(*lp).first=if empty{0}else{crate::value::reovim_tv_get_number_chk(v,first,ptr::null_mut()) as i32};
        (*lp).dict=ptr::null_mut();(*lp).list=(*(*lp).tv).data.list;(*lp).item=crate::value::reovim_tv_list_check_range_index_one(v,(*lp).list,ptr::addr_of_mut!((*lp).first),quiet);
        if (*lp).item.is_null(){return 0;}
        if (*lp).range && !(*lp).empty_end{
            (*lp).last=crate::value::reovim_tv_get_number_chk(v,last,ptr::null_mut()) as i32;
            if crate::value::reovim_tv_list_check_range_index_two(v,(*lp).list,ptr::addr_of_mut!((*lp).first),(*lp).item,ptr::addr_of_mut!((*lp).last),quiet)==0{return 0;}
        }
        (*lp).tv=ptr::addr_of_mut!((*(*lp).item).value);1
    }
});
lvalue!(get_lval_subscript,reovim_lvalue_subscript,(lp:*mut LValue,cursor:*mut u8,name:*mut u8,result:*mut Value,table:*mut HashTable,item:*mut DictItem,unlet:bool,flags:i32)->*mut u8,{
    unsafe {
        let _=(table,item);let ev = crate::host_tables::evaluator();let v=values();let e=&*ev;let quiet=flags&2!=0;let mut cursor=cursor;
        let mut first=core::mem::MaybeUninit::<Value>::uninit();let mut last=core::mem::MaybeUninit::<Value>::uninit();let first=first.as_mut_ptr();let last=last.as_mut_ptr();ptr::write(ptr::addr_of_mut!((*first).kind),UNKNOWN);ptr::write(ptr::addr_of_mut!((*last).kind),UNKNOWN);
        let mut empty=false;let mut success=false;
        'walk: {
            while *cursor==b'[' || (*cursor==b'.' && !matches!(*cursor.add(1),b'='|b'.')){
                if *cursor==b'.' && (*(*lp).tv).kind!=DICT{if !quiet{hosts::reovim_lvalue_diagnostic(2,name,0);}return ptr::null_mut();}
                if !matches!((*(*lp).tv).kind,LIST|DICT|BLOB){if !quiet{hosts::reovim_lvalue_diagnostic(3,name,0);}return ptr::null_mut();}
                if (*(*lp).tv).kind==LIST && (*(*lp).tv).data.list.is_null(){crate::value::reovim_tv_list_alloc_ret(v,(*lp).tv,-1);}
                else if (*(*lp).tv).kind==BLOB && (*(*lp).tv).data.blob.is_null(){crate::value::reovim_tv_blob_alloc_ret(v,(*lp).tv);}
                if (*lp).range{if !quiet{hosts::reovim_lvalue_diagnostic(4,name,0);}break 'walk;}
                let mut length=-1;let mut key=ptr::null_mut();
                if *cursor==b'.'{key=cursor.add(1);length=0;while (*key.add(length as usize)).is_ascii_alphanumeric() || *key.add(length as usize)==b'_'{length+=1;}if length==0{if !quiet{hosts::reovim_lvalue_diagnostic(5,name,0);}return ptr::null_mut();}cursor=key.add(length as usize);}
                else{
                    cursor=crate::text::reovim_text_skipwhite(cursor.add(1));
                    if *cursor==b':'{empty=true;}else{empty=false;let mut context=EvalArg::parsing();context.flags=1;if reovim_eval1(ev,&mut cursor,first,&mut context)==0 || !crate::value::expression::reovim_tv_check_str(e.expression(),first){break 'walk;}cursor=crate::text::reovim_text_skipwhite(cursor);}
                    if *cursor==b':'{
                        if (*(*lp).tv).kind==DICT{if !quiet{hosts::reovim_lvalue_diagnostic(6,name,0);}break 'walk;}
                        if !result.is_null() && !(((*result).kind==LIST && !(*result).data.list.is_null()) || ((*result).kind==BLOB && !(*result).data.blob.is_null())){if !quiet{hosts::reovim_lvalue_diagnostic(7,name,0);}break 'walk;}
                        cursor=crate::text::reovim_text_skipwhite(cursor.add(1));
                        if *cursor==b']'{(*lp).empty_end=true;}else{(*lp).empty_end=false;let mut context=EvalArg::parsing();context.flags=1;if reovim_eval1(ev,&mut cursor,last,&mut context)==0 || !crate::value::expression::reovim_tv_check_str(e.expression(),last){break 'walk;}}
                        (*lp).range=true;
                    }else{(*lp).range=false;}
                    if *cursor!=b']'{if !quiet{hosts::reovim_lvalue_diagnostic(8,name,0);}break 'walk;}cursor=cursor.add(1);
                }
                if (*(*lp).tv).kind==DICT{let status=get_lval_dict_item(lp,name,key,length,&mut cursor,first,flags,unlet,result);if status==0{break 'walk;}
if status==2{break;}}
                else if (*(*lp).tv).kind==BLOB{if get_lval_blob(lp,first,last,empty,quiet)==0{break 'walk;}break;}
                else if get_lval_list(lp,first,last,empty,flags,quiet)==0{break 'walk;}
                crate::value::typval_retired::entry_tv_clear(first);crate::value::typval_retired::entry_tv_clear(last);(*first).kind=UNKNOWN;(*last).kind=UNKNOWN;
            }
            success=true;
        }
        crate::value::typval_retired::entry_tv_clear(first);crate::value::typval_retired::entry_tv_clear(last);if success{cursor}else{ptr::null_mut()}
    }
});
lvalue!(get_lval,reovim_lvalue_get,(name:*mut u8,result:*mut Value,lp:*mut LValue,unlet:bool,skip:bool,flags:i32,name_flags:i32)->*mut u8,{
    unsafe {
        let ev = crate::host_tables::evaluator();
        let e=&*ev;ptr::write_bytes(lp,0,1);
        if skip{(*lp).name=name;return reovim_find_name_end(ev,name,ptr::null_mut(),ptr::null_mut(),1|name_flags).cast_mut();}
        let mut start=ptr::null();let mut end=ptr::null();let mut cursor=reovim_find_name_end(ev,name,&mut start,&mut end,name_flags).cast_mut();
        if !start.is_null(){
            if unlet && !matches!(*cursor,b' '|b'\t'|b'['|b'.') && !e.ends_command(i32::from(*cursor)){hosts::reovim_lvalue_diagnostic(9,cursor,0);return ptr::null_mut();}
            (*lp).expanded=reovim_make_expanded_name(ev,name,start.cast_mut(),end.cast_mut(),cursor);(*lp).name=(*lp).expanded;
            if (*lp).expanded.is_null(){if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() && flags&2==0{*hosts::emsg_severe_ptr()=true;hosts::reovim_lvalue_diagnostic(10,name,0);return ptr::null_mut();}(*lp).len=0;}
            else{(*lp).len=garray::string_len((*lp).name);}
        }else{(*lp).name=name;(*lp).len=cursor.offset_from(name) as usize;}
        if !matches!(*cursor,b'['|b'.') || (*lp).name.is_null(){return cursor;}
        let mut table=ptr::null_mut();let item=reovim_find_var(ev,(*lp).name,(*lp).len,if flags&16!=0{ptr::null_mut()}else{&mut table},flags&4);
        if item.is_null(){if flags&2==0{hosts::reovim_lvalue_diagnostic(11,(*lp).name,(*lp).len as i32);}return ptr::null_mut();}
        (*lp).tv=ptr::addr_of_mut!((*item).value);if (*(*lp).tv).kind==PARTIAL && (*crate::host_tables::evaluator()).is_script_namespace((*(*lp).tv).data.pointer.cast()){return cursor;}
        cursor=get_lval_subscript(lp,cursor,name,result,table,item,unlet,flags);if cursor.is_null(){return ptr::null_mut();}// Expanded names use another allocation; native metadata stores the wrapping address difference.
        (*lp).len=(cursor as usize).wrapping_sub((*lp).name as usize);cursor
    }
});
lvalue!(clear_lval,reovim_lvalue_clear,(lp:*mut LValue)->(),{
    unsafe{let _v=values();crate::allocation::xfree((*lp).expanded.cast());crate::allocation::xfree((*lp).key.cast());}
});

lvalue!(set_var_lval,reovim_lvalue_set,(lp:*mut LValue,end:*mut u8,result:*mut Value,copy:bool,constant:bool,op:*const u8)->(),{
    unsafe {
        let ev = crate::host_tables::evaluator();
        let v=values();let e=&*ev;
        if (*lp).tv.is_null(){
            let saved=*end;*end=0;
            if !(*lp).blob.is_null(){
                if !op.is_null() && *op!=b'='{hosts::reovim_lvalue_diagnostic(13,op,0);return;}
                if (crate::value::typval_retired::reovim_value_lock)((*(*lp).blob).lock,(*lp).name,crate::value::TV_CSTRING){return;}
                if (*lp).range && (*result).kind==BLOB{
                    if (*lp).empty_end{(*lp).last=(*(*lp).blob).array.len-1;}
                    if crate::value::reovim_tv_blob_set_range(v,(*lp).blob,i64::from((*lp).first),i64::from((*lp).last),result)==0{return;}
                }else{
                    let mut error=false;let number=crate::value::reovim_tv_get_number_chk(v,result,&mut error);
                    if !error{if !(0..=255).contains(&number){hosts::reovim_lvalue_invalid_blob(number);}else{crate::value::reovim_tv_blob_set_append(v,(*lp).blob,(*lp).first,number as u8);}}
                }
            }else if !op.is_null() && *op!=b'='{
                if constant{hosts::reovim_lvalue_diagnostic(14,(*lp).name,0);*end=saved;return;}
                let mut item=ptr::null_mut();let mut value=core::mem::MaybeUninit::<Value>::uninit();
                if reovim_eval_variable(ev,(*lp).name,(*lp).len as i32,value.as_mut_ptr(),&mut item,true,false)==1{
                    if (item.is_null() || (!reovim_var_check_ro(ev,i32::from((*item).flags),(*lp).name,crate::value::TV_CSTRING) && !crate::value::expression::reovim_tv_check_lock(e.expression(),ptr::addr_of!((*item).value),(*lp).name,crate::value::TV_CSTRING))) && (crate::value::expression::executor::entry_eexe_mod_op)(value.as_mut_ptr(),result,op)==1{e.set_var((*lp).name,(*lp).len,value.as_mut_ptr(),false);}
                    crate::value::typval_retired::entry_tv_clear(value.as_mut_ptr());
                }
            }else{hosts::set_var_const((*lp).name,(*lp).len,result,copy,constant);}
            *end=saved;return;
        }
        let lock=if (*lp).key.is_null(){(*(*lp).tv).lock}else{(*(*(*lp).tv).data.dict).lock};
        if (crate::value::typval_retired::reovim_value_lock)(lock,(*lp).name,crate::value::TV_CSTRING){return;}
        if (*lp).range{
            if constant{hosts::reovim_lvalue_diagnostic(15,(*lp).name,0);return;}
            crate::value::reovim_tv_list_assign_range(v,(*lp).list,(*result).data.list,(*lp).first,(*lp).last,(*lp).empty_end,op,(*lp).name);return;
        }
        let dict=(*lp).dict;let watched=!dict.is_null() && (*dict).watchers.next!=ptr::addr_of_mut!((*dict).watchers);
        let mut old=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}};
        if constant{hosts::reovim_lvalue_diagnostic(16,(*lp).name,0);return;}
        let mut modify=false;
        if !(*lp).key.is_null(){
            if !op.is_null() && *op!=b'='{hosts::reovim_lvalue_diagnostic(1,(*lp).key,0);return;}
            let target=(*(*lp).tv).data.dict;
            if (target==e.global_dict() || ptr::addr_of_mut!((*target).table)==userfunc::reovim_user_get_funccal_local_ht(user_host())) && matches!((*result).kind,FUNC|PARTIAL) && reovim_var_wrong_func_name(ev,(*lp).key,true){return;}
            let item=crate::value::reovim_tv_dict_item_alloc_len(v,(*lp).key,garray::string_len((*lp).key));
            if crate::value::reovim_tv_dict_add(v,target,item)==0{crate::allocation::xfree(item.cast());return;}(*lp).tv=ptr::addr_of_mut!((*item).value);
        }else{
            if watched{crate::value::reovim_tv_copy(v,(*lp).tv,&mut old);}
            if !op.is_null() && *op!=b'='{(crate::value::expression::executor::entry_eexe_mod_op)((*lp).tv,result,op);modify=true;}else{crate::value::typval_retired::entry_tv_clear((*lp).tv);}
        }
        if !modify{
            if copy{crate::value::reovim_tv_copy(v,result,(*lp).tv);}
            else{ptr::copy(result,(*lp).tv,1);(*(*lp).tv).lock=0;(*result).kind=UNKNOWN;(*result).lock=0;(*result).data.number=0;}
        }
        if watched{
            if old.kind==UNKNOWN{crate::value::expression::reovim_tv_dict_watcher_notify(e.expression(),dict,(*lp).key,(*lp).tv,ptr::null_mut());}
            else{crate::value::expression::reovim_tv_dict_watcher_notify(e.expression(),dict,ptr::addr_of!((*(*lp).dict_item).key).cast(),(*lp).tv,&mut old);crate::value::typval_retired::entry_tv_clear(&mut old);}
        }
    }
});

lvalue!(f_islocked,reovim_f_islocked,(args:*mut Value,ret:*mut Value)->(),{
 unsafe{
  let ev = crate::host_tables::evaluator();
  let v=values();(*ret).data.number= -1;let mut buffer=[0u8;65];let p=crate::value::reovim_tv_get_string_buf_chk(v,args,buffer.as_mut_ptr());let name=if p.is_null(){v.empty().cast_mut()}else{p.cast_mut()};
  let mut lv=core::mem::MaybeUninit::<LValue>::uninit();let lp=lv.as_mut_ptr();let end=get_lval(name,ptr::null_mut(),lp,false,false,4|16,2);
  if !end.is_null() && !(*lp).name.is_null(){
   if *end!=0{(crate::value::typval_retired::reovim_value_string_error)(if (*lp).len==0{c"E475: Invalid argument: %s".as_ptr().cast()}else{c"E488: Trailing characters: %s".as_ptr().cast()},end);}
   else if (*lp).tv.is_null(){let di=reovim_find_var(ev,(*lp).name,(*lp).len,ptr::null_mut(),1);if !di.is_null(){(*ret).data.number=i64::from((*di).flags&8!=0 || crate::value::reovim_tv_islocked(v,ptr::addr_of!((*di).value)));}}
   else if (*lp).range{(crate::value::typval_retired::reovim_value_message)(c"E786: Range not allowed".as_ptr().cast());}
   else if !(*lp).key.is_null(){(crate::value::typval_retired::reovim_value_string_error)(c"E716: Key not present in Dictionary: \"%s\"".as_ptr().cast(),(*lp).key);}
   else if !(*lp).list.is_null(){(*ret).data.number=i64::from(crate::value::reovim_tv_islocked(v,ptr::addr_of!((*(*lp).item).value)));}
   else{(*ret).data.number=i64::from(crate::value::reovim_tv_islocked(v,ptr::addr_of!((*(*lp).dict_item).value)));}
  }clear_lval(lp);
 }
});

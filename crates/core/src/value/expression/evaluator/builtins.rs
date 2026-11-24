//! Builtin entrypoints call their migrated value algorithms directly.
use super::*;
evaluation!(f_copy,reovim_f_copy,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{parser::var_item_copy(e,ptr::null(),args,ret,false,0);}});
evaluation!(f_flatten,reovim_f_flatten,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{flatten_common(&e.expression,args,ret,false);}});
evaluation!(f_flattennew,reovim_f_flattennew,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{flatten_common(&e.expression,args,ret,true);}});
evaluation!(f_funcref,reovim_f_funcref,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{common_function(e,args,ret,true);}});
evaluation!(f_function,reovim_f_function,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{common_function(e,args,ret,false);}});
evaluation!(f_max,reovim_f_max,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{max_min(&e.expression,args,ret,true);}});
evaluation!(f_min,reovim_f_min,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{max_min(&e.expression,args,ret,false);}});
evaluation!(f_json_encode,reovim_f_json_encode,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{(*ret).kind=STRING;(*ret).data.string=parser::encode_tv2json(e,args,ptr::null_mut());}});
evaluation!(f_match,reovim_f_match,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{find_some_match(e,args,ret,0);}});
evaluation!(f_matchend,reovim_f_matchend,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{find_some_match(e,args,ret,1);}});
evaluation!(f_matchlist,reovim_f_matchlist,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{find_some_match(e,args,ret,2);}});
evaluation!(f_matchstr,reovim_f_matchstr,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{find_some_match(e,args,ret,3);}});
evaluation!(f_matchstrpos,reovim_f_matchstrpos,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{unsafe{find_some_match(e,args,ret,4);}});

evaluation!(f_id,reovim_f_id,(e:*const EvaluatorHost,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let format=c"%p".as_ptr().cast();let len=e.format_values(ptr::null_mut(),0,format,args);(*ret).kind=STRING;(*ret).data.string=crate::allocation::xmalloc(len as usize+1).cast();e.format_values((*ret).data.string,len as usize+1,format,args);}
});

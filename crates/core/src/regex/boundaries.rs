//! Execution frontends share canonical regex state and allocation owners.
use super::{Match, MultiMatch, Prog};
use core::{ffi::c_void, ptr};
#[repr(transparent)]
pub struct BoundaryHost(pub(super) u8);
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$r:ident,$body:block)=>{
 /// # Safety
 /// Host and inputs follow the Native program,state and callback lifetime contracts.
 #[unsafe(no_mangle)] pub unsafe extern "C" fn $name($($arg:$ty,)*_host:*const BoundaryHost)->$ret{unsafe{let $r=&super::reovim_regex_host;$body}}
 };
}
export!(reovim_regex_bt_multi,(matched:*mut MultiMatch,win:*mut c_void,buf:*mut c_void,line:i32,col:i32,time:*mut u64,timeout:*mut i32)->i32,r,{
    super::init_regexec_multi(r,matched,win,buf,line);
    super::bt::bt_regexec_both(r,ptr::null_mut(),col,time,timeout)
});
export!(reovim_regex_bt_string,(matched:*mut Match,line:*mut u8,col:i32,newlines:bool)->i32,r,{
    let state=r.rex();
    (*state).single=matched;(*state).multi=ptr::null_mut();(*state).maxline=0;
    (*state).linebreak=newlines;(*state).buf= *r.current_buf();(*state).win=ptr::null_mut();
    (*state).ic=(*matched).ic;(*state).icombine=false;
    (*state).nobreak=(*(*matched).prog).re_flags&16!=0;(*state).maxcol=0;
    super::bt::bt_regexec_both(r,line,col,ptr::null_mut(),ptr::null_mut())
});
export!(reovim_regex_bt_free,(prog:*mut Prog)->(),r,{r.free(prog.cast());});
export!(reovim_regex_lower,(dest:*mut i32,character:i32)->(),r,{*dest=r.case_lower(character);});
export!(reovim_regex_upper,(dest:*mut i32,character:i32)->(),r,{*dest=r.case_upper(character);});
export!(reovim_regex_free_scratch,()->(),r,{
    let arrays=(*r.values()).array();
    crate::garray::clear(arrays,r.regstack());crate::garray::clear(arrays,r.backpos());
    r.free((*r.reg_tofree()).cast());r.free((*r.previous_sub()).cast());
});
export!(reovim_regex_cpo_flags,()->(),r,{
    let cpo: *mut u8 = *(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>();
    *r.reg_cpo_lit()=i32::from(!super::strchr(cpo,i32::from(b'l')).is_null());
});
export!(reovim_regex_multiline,(prog:*const Prog)->i32,_r,{((*prog).flags&4)as i32});
export!(reovim_regex_breakcheck,()->(),r,{super::reg_breakcheck(r)});
export!(reovim_regex_get_line,(line:i32)->*mut u8,r,{
    let mut out=ptr::null_mut();super::reg_getline_common(r,line,1,&mut out,ptr::null_mut());out
});
export!(reovim_regex_get_line_len,(line:i32)->i32,r,{
    let mut out=0;super::reg_getline_common(r,line,2,ptr::null_mut(),&mut out);out
});
export!(reovim_regex_submatch_line,(line:i32)->*mut u8,r,{
    let mut out=ptr::null_mut();super::reg_getline_common(r,line,5,&mut out,ptr::null_mut());out
});
export!(reovim_regex_submatch_line_len,(line:i32)->i32,r,{
    let mut out=0;super::reg_getline_common(r,line,6,ptr::null_mut(),&mut out);out
});
export!(reovim_regex_word,(character:i32)->bool,r,{super::reovim_regex_is_word_buf(character,(*r.rex()).buf)});
export!(reovim_regex_skip,(start:*mut u8,delimiter:i32,magic:i32)->*mut u8,r,{super::skip_regexp_ex(r,start,delimiter,magic,ptr::null_mut(),ptr::null_mut(),ptr::null_mut())});
export!(reovim_regex_had_eol,()->i32,r,{*r.had_eol()});
export!(reovim_regex_exec,(matched:*mut Match,line:*const u8,col:i32)->bool,r,{super::vim_regexec_string(r,matched,line,col,false)});
export!(reovim_regex_exec_newlines,(matched:*mut Match,line:*const u8,col:i32)->bool,r,{super::vim_regexec_string(r,matched,line,col,true)});
export!(reovim_regex_exec_program,(prog:*mut *mut Prog,ignore_case:bool,line:*const u8,col:i32)->bool,r,{
    let mut matched=Match{prog:*prog,start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:ignore_case};
    let result=super::vim_regexec_string(r,&mut matched,line,col,false);
    *prog=matched.prog;result
});
export!(reovim_regex_free_program,(prog:*mut Prog)->(),_r,{
    if !prog.is_null(){
        let service= *((*prog).engine.cast::<u8>().add(8).cast::<unsafe extern "C" fn(*mut Prog)>());
        service(prog);
    }
});

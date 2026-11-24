//! Spelling builtin iteration and suggestion ownership use native spell lookup services.
use super::*;
#[repr(C)]
pub struct SpellBuiltinHost {
    pub cursor_owner: *const crate::cursor::CursorHost,
    evaluator: *const EvaluatorHost,
    window: *const *mut u8,
    buffer: *const *mut u8,
    offsets: [usize; 5],
    attributes: [i32; 5],
    forward: i32,
    all_words: i32,
    parse_language: unsafe extern "C" fn(*mut u8) -> *mut u8,
    move_to: unsafe extern "C" fn(*mut u8, i32, i32, bool, *mut i32) -> usize,

    check: unsafe extern "C" fn(*mut u8, *mut u8, *mut i32, *mut i32, bool) -> usize,
    suggest: unsafe extern "C" fn(*mut GArray, *mut u8, i32, bool, bool),
    soundfold: unsafe extern "C" fn(*const u8) -> *mut u8,
}
macro_rules! spell_builtin{
 ($name:ident,$symbol:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
  unsafe fn $name($h:&SpellBuiltinHost,$($arg:$ty),*)->$ret{$body}
  /// # Safety
  /// Current window spell state, values and suggestion allocations obey native contracts.
  #[unsafe(no_mangle)]
  pub unsafe extern "C" fn $symbol(host:*const SpellBuiltinHost,$($arg:$ty),*)->$ret{unsafe{$name(&*host,$($arg),*)}}
 };
}
unsafe fn values(h: &SpellBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn spell_option(h: &SpellBuiltinHost) -> *mut i32 {
    unsafe { (*h.window).add(h.offsets[0]).cast() }
}
unsafe fn language(h: &SpellBuiltinHost) -> *const u8 {
    unsafe {
        let state = *(*h.window).add(h.offsets[2]).cast::<*mut u8>();
        *state.add(h.offsets[3]).cast::<*const u8>()
    }
}
spell_builtin!(f_soundfold,reovim_f_soundfold,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{(*ret).kind=STRING;let mut buf=[0u8;65];let p=crate::value::reovim_tv_get_string_buf_chk(values(h),args,buf.as_mut_ptr());(*ret).data.string=(h.soundfold)(if p.is_null(){values(h).empty}else{p});}
});
spell_builtin!(f_spellbadword,reovim_f_spellbadword,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let saved=*spell_option(h);if *spell_option(h)==0{(h.parse_language)(*h.window);*spell_option(h)=1;}
if *language(h)==0{(v.message)(c"E756: Spell checking is not possible".as_ptr().cast());*spell_option(h)=saved;return;}
  let mut word=c"".as_ptr().cast::<u8>();let mut attr=h.attributes[0];let mut len=0;let mut argbuf=[0u8;65];if (*args).kind==UNKNOWN{len=(h.move_to)(*h.window,h.forward,h.all_words,true,&mut attr);if len!=0{word=h.cursor_text();*(*h.window).add(h.offsets[1]).cast::<bool>()=true;}}
  else if **(*h.buffer).add(h.offsets[4]).cast::<*const u8>()!=0{let mut text=crate::value::reovim_tv_get_string_buf_chk(v,args,argbuf.as_mut_ptr()).cast_mut();let mut capital=-1;if !text.is_null(){while *text!=0{len=(h.check)(*h.window,text,&mut attr,&mut capital,false);if attr!=h.attributes[0]{word=text;break;}text=text.add(len);capital-=len as i32;len=0;}}}
  *spell_option(h)=saved;assert!(len<=i32::MAX as usize);crate::value::reovim_tv_list_alloc_ret(v,ret,2);let list=(*ret).data.list;crate::value::reovim_tv_list_append_string(v,list,word,len as isize);let description=if attr==h.attributes[1]{c"bad".as_ptr().cast()}else if attr==h.attributes[2]{c"rare".as_ptr().cast()}else if attr==h.attributes[3]{c"local".as_ptr().cast()}else if attr==h.attributes[4]{c"caps".as_ptr().cast()}else{ptr::null()};crate::value::reovim_tv_list_append_string(v,list,description,-1);
 }
});
spell_builtin!(f_spellsuggest,reovim_f_spellsuggest,(h,args:*mut Value,ret:*mut Value)->(),{
 unsafe{let v=values(h);let mut ga=GArray{len:0,maxlen:0,itemsize:0,growsize:0,data:ptr::null_mut()};let saved=*spell_option(h);if *spell_option(h)==0{(h.parse_language)(*h.window);*spell_option(h)=1;}
if *language(h)==0{(v.message)(c"E756: Spell checking is not possible".as_ptr().cast());*spell_option(h)=saved;return;}
  let mut buf=[0u8;65];let p=crate::value::reovim_tv_get_string_buf_chk(v,args,buf.as_mut_ptr());let text=if p.is_null(){v.empty.cast_mut()}else{p.cast_mut()};let mut capital=false;let mut call=true;let max=if (*args.add(1)).kind!=UNKNOWN{let mut error=false;let max=crate::value::reovim_tv_get_number_chk(v,args.add(1),&mut error) as i32;if max<=0{call=false;}else if (*args.add(2)).kind!=UNKNOWN{capital=crate::value::reovim_tv_get_number_chk(v,args.add(2),&mut error)!=0;if error{call=false;}}max}else{25};
  if call{(h.suggest)(&mut ga,text,max,capital,false);}crate::value::reovim_tv_list_alloc_ret(v,ret,ga.len as isize);for i in 0..ga.len{crate::value::reovim_tv_list_append_allocated_string(v,(*ret).data.list,*ga.data.cast::<*mut u8>().add(i as usize));}garray::reovim_ga_clear(v.array,&mut ga);*spell_option(h)=saved;
 }
});
crate::foundations::layout!(
    reovim_spell_builtin_layout,
    SpellBuiltinHost {
        cursor_owner,
        evaluator,
        window,
        buffer,
        offsets,
        attributes,
        forward,
        all_words,
        parse_language,
        move_to,
        check,
        suggest,
        soundfold
    }
);

impl SpellBuiltinHost {
    #[inline]
    pub(crate) unsafe fn cursor_text(&self) -> *mut u8 {
        unsafe { crate::cursor::reovim_get_cursor_pos_ptr(self.cursor_owner) }
    }
}

#[path = "spell_builtins_funcs_retired.rs"]
pub(crate) mod spell_builtins_funcs_retired;

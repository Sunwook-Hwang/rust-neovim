//! Literal and replay insertion connect key encoding, digraphs and redo storage in Rust.
use crate::input::{buffer, digraph};
use core::ffi::CStr;
/// Every former `InsertTextHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&InsertTextHost` pointers.
pub type InsertTextHost = u8;
/// `offsetof(buf_T,b_p_tw)`.
pub(crate) const TEXT_WIDTH_OFFSET: usize = 10704;
/// `kOptBoFlagCopy`.
pub(crate) const COPY_BEEP: u32 = 16;
/// `offsetof(buf_T,b_prompt_append_new_line)`.
pub(crate) const PROMPT_APPEND_OFFSET: usize = 11216;
/// `VV_CHAR`.
pub(crate) const CHARACTER_VARIABLE: i32 = 50;
/// `EVENT_INSERTCHARPRE`.
pub(crate) const CHARACTER_PRE_EVENT: i32 = 72;
/// `offsetof(buf_T,b_p_fex)`.
pub(crate) const FORMAT_EXPRESSION_OFFSET: usize = 10520;
/// `offsetof(buf_T,b_chartab)`.
pub(crate) const KEYWORD_OFFSET: usize = 5592;
#[inline]
pub(crate) unsafe fn text_width(ff: bool) -> i32 {
    unsafe { crate::value::textformat::retired::entry_comp_textwidth(ff) }
}
#[inline]
pub(crate) unsafe fn expression_format(lnum: i32, count: core::ffi::c_long, c: i32) -> i32 {
    unsafe { crate::value::textformat::retired::entry_fex_format(lnum, count, c) }
}
#[inline]
pub(crate) unsafe fn internal_format(
    textwidth: i32,
    second_indent: i32,
    flags: i32,
    format_only: bool,
    c: i32,
) {
    unsafe {
        crate::value::textformat::retired::entry_internal_format(
            textwidth,
            second_indent,
            flags,
            format_only,
            c,
        )
    }
}
#[inline]
pub(crate) unsafe fn has_event(event: i32) -> bool {
    unsafe {
        crate::autocmd::dispatch::reovim_autocmd_has_event(
            event,
            crate::host_tables::autocmd_dispatch(),
        )
    }
}
#[inline]
pub(crate) fn alphanumeric(c: i32) -> bool {
    (0..=255).contains(&c) && (c as u8).is_ascii_alphanumeric()
}
#[inline]
pub(crate) unsafe fn clear_show() {
    unsafe {
        crate::value::normal_mode::showcmd::reovim_clear_showcmd(crate::host_tables::normal_mode())
    }
}
#[inline]
pub(crate) unsafe fn no_text() {
    unsafe {
        (*crate::input::edit::edit_hf::buffers()).error(
            crate::input::edit::retired::E_NOINSTEXT
                .as_ptr()
                .cast::<u8>(),
        );
    }
}
#[inline]
pub(crate) unsafe fn variable_string(index: i32) -> *mut u8 {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let m = super::messages(e);
        crate::value::expression::evaluator::vars::reovim_vars_get_string(index, (*m).vars)
    }
}
#[inline]
pub(crate) unsafe fn check_cursor(window: *mut core::ffi::c_void) {
    unsafe {
        let owner = (*((&raw const crate::value::marks::retired::reovim_mark_host)
            .cast::<crate::value::marks::MarkHost>()))
        .cursor;
        crate::cursor::reovim_check_cursor_lnum(window, owner);
        crate::cursor::reovim_check_cursor_col(window, owner)
    }
}

#[inline]
pub(crate) unsafe fn show_character(character: i32) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::input::edit::edit_hf::show_command(character);
        crate::screen::reovim_setcursor((*m).screen)
    }
}

#[inline]
pub(crate) unsafe fn redrawing() -> bool {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        let s = (*m).screen;
        crate::screen::reovim_redrawing((*s).lazyredraw, (*s).do_redraw, s)
    }
}

macro_rules! text {
 ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Native insert services and key buffers obey the original literal/replay contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const InsertTextHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
text!(reovim_insert_special,(character:i32,allow_modifiers:i32,literal:i32)->(),h,{
 let a=&crate::input::edit::retired::reovim_insert_arrow_host;let b=&*crate::input::edit::edit_hf::buffers();
 let mut character=character;let allow=allow_modifiers!=0||*crate::input::buffer::buffer_hf::modifiers()&128!=0;let mut literal=literal!=0;
 if character<0||(*crate::input::buffer::buffer_hf::modifiers()!=0&&allow){
  let name=crate::keycodes::reovim_get_special_key_name(character,*crate::input::buffer::buffer_hf::modifiers(),crate::input::buffer::buffer_hf::keys());let length=CStr::from_ptr(name.cast()).to_bytes().len() as i32;
  character= *name.add((length-1)as usize)as i32;
  if length>2{
   if super::arrow::reovim_stop_arrow(a)==0{return;}*name.add((length-1)as usize)=0;
   crate::storage::change::reovim_change_insert_string(name,(length-1)as usize,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());
   buffer::reovim_AppendToRedobuffLit(name,-1,b);literal=false;
  }
 }
 if super::arrow::reovim_stop_arrow(a)==1{reovim_insertchar(character,if literal{4}else{0},-1,h);}
});
text!(reovim_stuff_inserted,(character:i32,count:i32,no_escape:i32)->i32,_h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let b=&*crate::input::edit::edit_hf::buffers();let mut insert=super::reovim_get_last_insert(e);
 if insert.data.is_null(){no_text();return 0;}
 if character!=0{buffer::reovim_stuffcharReadbuff(character,b);}
 for index in (0..insert.size).rev(){if *insert.data.add(index)==27{insert.size=index;break;}}
 let mut last=0;if insert.size>0{let ch= *insert.data.add(insert.size-1);if matches!(ch,b'0'|b'^')&&(no_escape!=0||(*insert.data==4&&count>1)){last=ch;insert.size-=1;}}
 let mut count=count;
 loop{buffer::reovim_stuffReadbuffLen(insert.data,insert.size as isize,b);
  match last{b'0'=>buffer::reovim_stuffReadbuffLen(c"\x16048".as_ptr().cast(),4,b),b'^'=>buffer::reovim_stuffReadbuffLen(c"\x16^".as_ptr().cast(),2,b),_=>{}}
  count-=1;if count<=0{break;}
 }
 if no_escape==0{buffer::reovim_stuffcharReadbuff(27,b);}1
});
text!(reovim_ins_ctrl_v,()->(),h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let b=&*crate::input::edit::edit_hf::buffers();
 super::redraw::reovim_ins_redraw(false,(&raw const crate::input::edit::retired::reovim_insert_redraw_host));let shown=redrawing()&&!buffer::reovim_char_avail(b);if shown{super::ui::reovim_edit_putchar(94,true,(&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>());}
 buffer::reovim_AppendToRedobuff(c"\x16".as_ptr().cast(),b);show_character(22);
 let character=super::reovim_get_literal(*crate::input::buffer::buffer_hf::modifiers()&2!=0,e);if shown{super::ui::reovim_edit_unputchar((&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>());}clear_show();
 reovim_insert_special(character,1,1,h);*(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>()+=1;*(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>()+=1;
});
text!(reovim_ins_digraph,()->i32,h,{
 let b=&*crate::input::edit::edit_hf::buffers();*(&raw mut crate::input::edit::retired::pc_status).cast::<i32>()=0;
 let mut shown=false;if redrawing()&&!buffer::reovim_char_avail(b){super::redraw::reovim_ins_redraw(false,(&raw const crate::input::edit::retired::reovim_insert_redraw_host));super::ui::reovim_edit_putchar(63,true,(&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>());shown=true;show_character(11);}
 *crate::input::buffer::buffer_hf::no_mapping()+=1;*crate::input::buffer::buffer_hf::allow_keys()+=1;let first=buffer::reovim_plain_vgetc(b);*crate::input::buffer::buffer_hf::no_mapping()-=1;*crate::input::buffer::buffer_hf::allow_keys()-=1;if shown{super::ui::reovim_edit_unputchar((&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>());}
 if first<0||*crate::input::buffer::buffer_hf::modifiers()!=0{clear_show();reovim_insert_special(first,1,0,h);return 0;}
 if first!=27{
  shown=false;if redrawing()&&!buffer::reovim_char_avail(b){super::redraw::reovim_ins_redraw(false,(&raw const crate::input::edit::retired::reovim_insert_redraw_host));if crate::value::expression::text::reovim_char2cells((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>(),first)==1{super::redraw::reovim_ins_redraw(false,(&raw const crate::input::edit::retired::reovim_insert_redraw_host));super::ui::reovim_edit_putchar(first,true,(&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>());shown=true;}show_character(first);}
  *crate::input::buffer::buffer_hf::no_mapping()+=1;*crate::input::buffer::buffer_hf::allow_keys()+=1;let second=buffer::reovim_plain_vgetc(b);*crate::input::buffer::buffer_hf::no_mapping()-=1;*crate::input::buffer::buffer_hf::allow_keys()-=1;if shown{super::ui::reovim_edit_unputchar((&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>());}
  if second!=27{buffer::reovim_AppendToRedobuff(c"\x16".as_ptr().cast(),b);let character=digraph::reovim_digraph_get(first,second,true);clear_show();return character;}
 }clear_show();0
});
fn special(character: i32) -> bool {
    !(32..127).contains(&character) || matches!(character, 48 | 94)
}
fn white(character: i32) -> bool {
    matches!(character, 32 | 9)
}
unsafe fn word(character: i32) -> bool {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        crate::unicode::reovim_isword(
            character,
            super::buffer(e).add(KEYWORD_OFFSET).cast(),
            super::reovim_input_unicode_property,
        )
    }
}

text!(reovim_insertchar,(character:i32,flags:i32,second_indent:i32)->(),_h,{
 let l=&crate::input::edit::retired::reovim_insert_lifecycle_host;let a=&crate::input::edit::retired::reovim_insert_arrow_host;let e=&crate::input::edit::retired::reovim_edit_host;let b=&*crate::input::edit::edit_hf::buffers();
 let mut character=character;let force=flags&1;let width=text_width(force!=0);let blank=crate::input::edit::lifecycle::format_option(98);
 if width>0&&(force!=0||(!white(character)&&!(*(*crate::input::buffer::buffer_hf::state()).mode&0x100!=0&&*(*crate::input::buffer::buffer_hf::state()).mode&0x200==0&&*super::lifecycle::cursor_text()!=0)
  &&((*super::cursor(e)).line!=(*((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())).line||((!crate::input::edit::lifecycle::format_option(108)||*(&raw mut crate::input::edit::retired::Insstart_textlen).cast::<i32>()<=width)&&(!blank||*(&raw const crate::input::edit::retired::Insstart_blank_vcol).cast::<i32>()<=width))))){
  let mut internal=true;let column=super::ui::reovim_get_nolist_virtcol((&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>())+crate::value::expression::text::reovim_char2cells((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>(),if character!=0{character}else{crate::input::edit::lifecycle::cursor_character()});
  if **super::buffer(e).add(FORMAT_EXPRESSION_OFFSET).cast::<*const u8>()!=0&&flags&8==0&&(force!=0||column>width){
   internal=expression_format((*super::cursor(e)).line,1,character)!=0;*crate::input::edit::edit_hf::need_undo().cast_mut()=true;
  }
  if internal{internal_format(width,second_indent,flags,character==0,character);}
 }
 if character==0{return;}
 if *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>()&&character== *(&raw mut crate::startup::globals_retired::end_comment_pending).cast::<i32>(){
  let mut leader=[0u8;50];let line=super::arrow::current_line(a);let mut option=core::ptr::null_mut();
  let length=crate::storage::change::leader::reovim_change_leader_length(line,&mut option,false,true,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());
  if length>0&&!CStr::from_ptr(option.cast()).to_bytes().iter().all(|byte|*byte!=b'm'){
   while *option!=0&&*option.sub(1)!=b':'{option=option.add(1);}
   let mut middle=crate::options::reovim_copy_option_part(&mut option,leader.as_mut_ptr(),50,c",".as_ptr().cast_mut().cast(),(*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).options())as i32;
   while middle>0&&white(leader[(middle-1)as usize]as i32){middle-=1;}
   while *option!=0&&*option.sub(1)!=b':'{option=option.add(1);}
   let end=crate::options::reovim_copy_option_part(&mut option,leader.as_mut_ptr(),50,c",".as_ptr().cast_mut().cast(),(*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).options())as i32;
   let mut index=(*super::cursor(e)).col;loop{index-=1;if index<0||!white(*line.add(index as usize)as i32){break;}}index+=1;index-=middle;
   if index>=0&&end>0&&leader[(end-1)as usize]as i32== *(&raw mut crate::startup::globals_retired::end_comment_pending).cast::<i32>(){
    super::lifecycle::reovim_backspace_until_column(index,l);
    crate::storage::change::reovim_change_insert_bytes(leader.as_mut_ptr(),(end-1)as usize,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());
   }
  }
 }
 *(&raw mut crate::startup::globals_retired::end_comment_pending).cast::<i32>()=0;*(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>()=false;*(&raw mut crate::startup::globals_retired::did_si).cast::<bool>()=false;*(&raw mut crate::startup::globals_retired::can_si).cast::<bool>()=false;*(&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>()=false;
 if !special(character)&&crate::text_unicode::reovim_text_charlen(character)==1&&!has_event(CHARACTER_PRE_EVENT)
  &&!*super::retired::test_disable_char_avail()&&buffer::reovim_vpeekc(b)!=0&&*(*crate::input::buffer::buffer_hf::state()).mode&0x100==0&&!crate::input::edit::controller::indent_on()&&*(&raw mut crate::startup::globals_retired::p_ri).cast::<i32>()==0{
  let mut text=[0u8;101];let mut column=0;text[0]=character as u8;let mut length=1usize;if width>0{column=super::ui::reovim_get_nolist_virtcol((&raw const crate::input::edit::retired::reovim_insert_ui_host).cast::<crate::input::edit::ui::InsertUiHost>());}
  loop{
   character=buffer::reovim_vpeekc(b);
   if character==0||special(character)||crate::utf8::lead_length(character as u8)!=1||length>=100{break;}
   if width!=0{let byte=text[length-1];column+=if byte<128{(*(*((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>())).chartab.add(byte as usize)&7)as i32}else{0};if column>=width{break;}}
   if !*super::retired::no_abbr()&&!word(character)&&word(text[length-1]as i32){break;}
   character=buffer::reovim_vgetc(b);text[length]=character as u8;length+=1;
  }
  digraph::reovim_do_digraph(-1);digraph::reovim_do_digraph(text[length-1]as i32);text[length]=0;
  crate::storage::change::reovim_change_insert_string(text.as_mut_ptr(),length,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());
  let start=if flags&4!=0{super::reovim_redo_literal(text[0]as i32,e);1}else{0};
  if text[start]!=0{buffer::reovim_AppendToRedobuffLit(text.as_ptr().add(start),-1,b);}
 }else{
  let length=crate::text_unicode::reovim_text_charlen(character);
  if length>1{let mut text=[0u8;7];crate::unicode::reovim_utf_char2bytes(character,text.as_mut_ptr());text[length as usize]=0;
   crate::storage::change::reovim_change_insert_character_bytes(text.as_mut_ptr(),length as usize,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());buffer::reovim_AppendCharToRedobuff(character,b);
  }else{crate::storage::change::reovim_change_insert_character(character,(&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());if flags&4!=0{super::reovim_redo_literal(character,e);}else{buffer::reovim_AppendCharToRedobuff(character,b);}}
 }
});

text!(reovim_do_insert_char_pre,(character:i32)->*mut u8,_h,{
 let c=&crate::input::edit::retired::reovim_insert_controller_host;let mode=(*crate::input::buffer::buffer_hf::state()).mode.cast_mut();let saved= *mode;
 if character==29||!has_event(CHARACTER_PRE_EVENT){return core::ptr::null_mut();}
 let mut bytes=[0u8;22];let length=crate::unicode::reovim_utf_char2bytes(character,bytes.as_mut_ptr())as usize;bytes[length]=0;
 *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>()+=1;crate::input::edit::controller::set_variable(CHARACTER_VARIABLE,bytes.as_ptr(),length as isize);
 let mut result=core::ptr::null_mut();
 if super::controller::reovim_ins_apply_autocmds(CHARACTER_PRE_EVENT,c)!=0{
  let value=variable_string(CHARACTER_VARIABLE);
  if CStr::from_ptr(bytes.as_ptr().cast())!=CStr::from_ptr(value.cast()){
   result=crate::allocation::reovim_xstrdup(variable_string(CHARACTER_VARIABLE),crate::input::edit::edit_hf::allocation());
  }
 }
 crate::input::edit::controller::set_variable(CHARACTER_VARIABLE,core::ptr::null(),-1);*(&raw mut crate::startup::globals_retired::textlock).cast::<i32>()-=1;*mode=saved;result
});
unsafe fn prompt_start() -> *mut super::Position {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        super::buffer(e).add(super::PROMPT_START_OFFSET).cast()
    }
}
text!(reovim_init_prompt,(pending_command:i32)->(),_h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let changes=&*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());
 let prompt=super::reovim_prompt_text(e);let prompt_length=CStr::from_ptr(prompt.cast()).to_bytes().len()as i32;
 if (*prompt_start()).line<1||(*prompt_start()).line>*super::buffer(e).add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>(){
  (*prompt_start()).line=(*prompt_start()).line.min(*super::buffer(e).add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>()).max(1);
  *super::buffer(e).add(PROMPT_APPEND_OFFSET).cast::<bool>()=true;
 }
 (*super::cursor(e)).line=(*super::cursor(e)).line.max((*prompt_start()).line);
 let text=crate::storage::memline::reovim_ml_get((*prompt_start()).line,changes.memline());
 let length=crate::storage::memline::reovim_ml_length((*prompt_start()).line,changes.memline());
 let mut missing=(*prompt_start()).col<prompt_length||(*prompt_start()).col>length;
 if !missing{let start=(*prompt_start()).col-prompt_length;for index in 0..prompt_length{if *text.add((start+index)as usize)!= *prompt.add(index as usize){missing=true;break;}}}
 if (*prompt_start()).line==(*super::cursor(e)).line&&missing{
  if *text==0{
   crate::storage::memline::reovim_ml_replace_current((*prompt_start()).line,prompt,true,changes.memline());
   crate::storage::change::reovim_change_inserted((*prompt_start()).line,0,0,prompt_length,changes);
  }else{
   let line= *super::buffer(e).add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();
   crate::storage::memline::reovim_ml_append_current(line,prompt,0,0,changes.memline());
   crate::storage::change::reovim_change_line_marks(line,1,false,changes);
   (*prompt_start()).line= *super::buffer(e).add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();
   *super::buffer(e).add(PROMPT_APPEND_OFFSET).cast::<bool>()=true;
   crate::storage::undo::reovim_undo_clear_and_free(super::buffer(e).cast(),(&raw const crate::storage::undo::retired::reovim_storage_undo_host).cast::<crate::storage::undo::UndoHost>());
  }
  (*prompt_start()).col=prompt_length;(*super::cursor(e)).line= *super::buffer(e).add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();
  crate::input::edit::lifecycle::advance(*crate::input::buffer::buffer_hf::current_window(),crate::input::edit::movement::MAX_COLUMN);
 }
 if (*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).line!=(*prompt_start()).line||(*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).col!=(*prompt_start()).col{
  (*((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())).line=(*prompt_start()).line;(*((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())).col=(*prompt_start()).col;*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>().cast_mut()= *((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>());
  *(&raw mut crate::input::edit::retired::Insstart_textlen).cast::<i32>()=(*((&raw mut crate::startup::globals_retired::Insstart).cast::<crate::value::mbyte::Position>())).col;*(&raw const crate::input::edit::retired::Insstart_blank_vcol).cast::<i32>().cast_mut()=crate::input::edit::movement::MAX_COLUMN;*super::retired::arrow_used()=false;
 }
 if pending_command==65{crate::input::edit::lifecycle::advance(*crate::input::buffer::buffer_hf::current_window(),crate::input::edit::movement::MAX_COLUMN);}
 if (*prompt_start()).line==(*super::cursor(e)).line{(*super::cursor(e)).col=(*super::cursor(e)).col.max((*prompt_start()).col);}
 check_cursor(*crate::input::buffer::buffer_hf::current_window());
});
#[repr(C)]
pub struct CharacterSizeContext {
    pub window: *mut core::ffi::c_void,
    pub line: *mut u8,
    pub tabstop: bool,
    pub indent_width: i32,
    pub virtual_row: i32,
    pub left_width: i32,
    pub right_width: i32,
    pub maximum_head: i32,
    pub iterator: [crate::decoration::MarkIter; 1],
}
text!(reovim_ins_copychar,(line_number:i32)->i32,_h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let _b=&*crate::input::edit::edit_hf::buffers();
 if line_number<1||line_number>*super::buffer(e).add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>(){crate::input::edit::movement::beep(COPY_BEEP);return 0;}
 crate::input::edit::ui::validate_virtual(*crate::input::buffer::buffer_hf::current_window());let target= *(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::edit::ui::VIRTUAL_COLUMN).cast::<i32>();
 let line=crate::storage::memline::reovim_ml_get(line_number,(*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).memline());
 let mut ci=crate::render::char_info(line);
 // Character-size state is local and is unused when no column traversal occurs.
 if target>0&&*ci.ptr!=0{
 // Native init_size owns field initialization; the raw storage is never a Rust value.
 let mut context=core::mem::MaybeUninit::<CharacterSizeContext>::uninit();let raw=context.as_mut_ptr().cast();let cursor=&*(*((&raw const crate::value::indent::retired::reovim_indent_edit_host).cast::<crate::value::indent::IndentEditHost>())).cursor;
 let typ=cursor.init_size(raw,*crate::input::buffer::buffer_hf::current_window(),line_number,line);let mut column=0;
 while column<target&&*ci.ptr!=0{
  // The fast Native path has no decoration/wrapping head for non-tab ASCII.
  // Read its live character table directly instead of a Rust -> C -> Rust round trip.
  column+=if typ&&*ci.ptr<128&&*ci.ptr!=9{i32::from(*(*((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>())).chartab.add(*ci.ptr as usize)&7)}else{cursor.char_size(typ,column,ci.ptr,ci.chr.value,raw).width};if column>target{break;}
  let next=ci.ptr.add(ci.chr.len as usize);ci=if *next<0x80{crate::render::char_info(next)}else{crate::render::reovim_utfc_next_direct(ci,cursor.breaks,*(*cursor.mbyte).arabic!=0&&*(*cursor.mbyte).bidi==0)};
 }
 }
 let character=if ci.chr.value<0{*ci.ptr as i32}else{ci.chr.value};if character==0{crate::input::edit::movement::beep(COPY_BEEP);}character
});
text!(reovim_ins_ctrl_ey,(typed:i32)->i32,h,{
 let e=&crate::input::edit::retired::reovim_edit_host;let b=&*crate::input::edit::edit_hf::buffers();let mut character=typed;
 if crate::input::complete::tail::reovim_ctrl_x_mode_scroll((&raw const crate::input::complete::retired::reovim_complete_host).cast::<crate::input::complete::CompleteHost>()){
  if character==25{scroll_down();}else{scroll_up();}crate::input::edit::movement::redraw(*crate::input::buffer::buffer_hf::current_window(),crate::input::edit::movement::REDRAW_VALID);
 }else{
  character=reovim_ins_copychar((*super::cursor(e)).line+if character==25{-1}else{1},h);
  if character!=0{
   if character<256&&!alphanumeric(character){buffer::reovim_AppendToRedobuff(c"\x16".as_ptr().cast(),b);}
   let saved= *super::buffer(e).add(TEXT_WIDTH_OFFSET).cast::<i64>();*super::buffer(e).add(TEXT_WIDTH_OFFSET).cast::<i64>()= -1;
   reovim_insert_special(character,1,0,h);*super::buffer(e).add(TEXT_WIDTH_OFFSET).cast::<i64>()=saved;
   *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>()+=1;*(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>()+=1;character=22;crate::input::edit::lifecycle::auto_format(false,true);
  }
 }character
});
text!(reovim_ins_shift,(character:i32,last:i32)->(),_h,{
 let a=&crate::input::edit::retired::reovim_insert_arrow_host;let e=&crate::input::edit::retired::reovim_edit_host;let b=&*crate::input::edit::edit_hf::buffers();let indent=&*((&raw const crate::value::indent::retired::reovim_indent_edit_host).cast::<crate::value::indent::IndentEditHost>());
 if super::arrow::reovim_stop_arrow(a)==0{return;}buffer::reovim_AppendCharToRedobuff(character,b);
 let typ=if character==4&&matches!(last,48|94)&&(*super::cursor(e)).col>0{
  (*super::cursor(e)).col-=1;crate::input::edit::lifecycle::delete_character(false);if *(*crate::input::buffer::buffer_hf::state()).mode&0x100!=0{super::reovim_replace_pop_ins(e);}
  if last==94{*(&raw mut crate::startup::globals_retired::old_indent).cast::<i32>()=crate::value::indent::reovim_indent_size_ts(super::arrow::current_line(a),*super::buffer(e).add(crate::value::indent::retired::B_P_TS).cast::<i64>(),*super::buffer(e).add(crate::value::indent::retired::B_P_VTS_ARRAY).cast::<*mut i32>(),indent);}1
 }else if character==4{3}else{2};
 let mut context:CharacterSizeContext=core::mem::zeroed();crate::value::indent::reovim_change_indent(typ,0,1,true,core::ptr::addr_of_mut!(context).cast(),indent);
 if *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>(){let mut p=super::arrow::current_line(a);while matches!(*p,b' '|b'\t'){p=p.add(1);}
 if *p!=0{*(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>()=false;}}
 *(&raw mut crate::startup::globals_retired::did_si).cast::<bool>()=false;*(&raw mut crate::startup::globals_retired::can_si).cast::<bool>()=false;*(&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>()=false;*crate::input::edit::edit_hf::cindent()=false;
});

#[inline]
pub(crate) unsafe fn scroll_down() {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::scroll::reovim_scrolldown_clamp((*v).scroll)
    }
}
#[inline]
pub(crate) unsafe fn scroll_up() {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::scroll::reovim_scrollup_clamp((*v).scroll)
    }
}

//! Literal and replay insertion connect key encoding, digraphs and redo storage in Rust.
use crate::input::{buffer, digraph};
use core::ffi::CStr;
/// Every former `InsertTextHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&InsertTextHost` pointers.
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
pub(crate) use crate::autocmd::dispatch::reovim_autocmd_has_event as has_event;
pub(crate) use crate::value::textformat::retired::entry_comp_textwidth as text_width;
pub(crate) use crate::value::textformat::retired::entry_fex_format as expression_format;
pub(crate) use crate::value::textformat::retired::entry_internal_format as internal_format;
#[inline]
pub(crate) fn alphanumeric(c: i32) -> bool {
    (0..=255).contains(&c) && (c as u8).is_ascii_alphanumeric()
}
pub(crate) use crate::value::normal_mode::showcmd::reovim_clear_showcmd as clear_show;
#[inline]
pub(crate) fn no_text() {
    // SAFETY: Single-threaded editor runtime; `E_NOINSTEXT` is a static NUL-terminated error string.
    unsafe {
        crate::input::buffer::host::error(
            crate::input::edit::retired::E_NOINSTEXT
                .as_ptr()
                .cast::<u8>(),
        );
    }
}
pub(crate) use crate::input::complete::host::check_cursor;
pub(crate) use crate::value::expression::evaluator::vars::reovim_vars_get_string as variable_string;

pub(crate) use crate::value::normal_mode::showcmd::reovim_add_to_showcmd_c as show_character;

pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redrawing as redrawing;

macro_rules! text {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        pub fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Single-threaded editor runtime; insert services and key buffers are live.
            unsafe{$body}
        }
    };
}
text!(reovim_insert_special,(character:i32,allow_modifiers:i32,literal:i32)->(),h,{
let mut character=character;let allow=allow_modifiers!=0||reovim_base::editor_globals::mod_mask()&128!=0;let mut literal=literal!=0;
 if character<0||(reovim_base::editor_globals::mod_mask()!=0&&allow){
  let name=crate::keycodes::reovim_get_special_key_name(character,reovim_base::editor_globals::mod_mask());let length=CStr::from_ptr(name.cast()).to_bytes().len() as i32;
  character= *name.add((length-1)as usize)as i32;
  if length>2{
   if super::arrow::reovim_stop_arrow()==0{return;}*name.add((length-1)as usize)=0;
   crate::storage::change::reovim_change_insert_string(name,(length-1)as usize);
   buffer::reovim_AppendToRedobuffLit(name,-1);literal=false;
  }
 }
 if super::arrow::reovim_stop_arrow()==1{reovim_insertchar(character,if literal{4}else{0},-1);}
});
text!(reovim_stuff_inserted,(character:i32,count:i32,no_escape:i32)->i32,_h,{
let mut insert=super::reovim_get_last_insert();
 if insert.data.is_null(){no_text();return 0;}
 if character!=0{buffer::reovim_stuffcharReadbuff(character);}
 for index in (0..insert.size).rev(){if *insert.data.add(index)==27{insert.size=index;break;}}
 let mut last=0;if insert.size>0{let ch= *insert.data.add(insert.size-1);if matches!(ch,b'0'|b'^')&&(no_escape!=0||(*insert.data==4&&count>1)){last=ch;insert.size-=1;}}
 let mut count=count;
 loop{buffer::reovim_stuffReadbuffLen(insert.data,insert.size as isize);
  match last{b'0'=>buffer::reovim_stuffReadbuffLen(c"\x16048".as_ptr().cast(),4),b'^'=>buffer::reovim_stuffReadbuffLen(c"\x16^".as_ptr().cast(),2),_=>{}}
  count-=1;if count<=0{break;}
 }
 if no_escape==0{buffer::reovim_stuffcharReadbuff(27);}1
});
text!(reovim_ins_ctrl_v,()->(),h,{
super::redraw::reovim_ins_redraw(false);let shown=redrawing()&&!buffer::reovim_char_avail();if shown{super::ui::reovim_edit_putchar(94,true);}
 buffer::reovim_AppendToRedobuff(c"\x16".as_ptr().cast());show_character(22);
 let character=super::reovim_get_literal(reovim_base::editor_globals::mod_mask()&2!=0);if shown{super::ui::reovim_edit_unputchar();}clear_show();
 reovim_insert_special(character,1,1);super::with_edit_state(|s| s.revins.record_char());
});
text!(reovim_ins_digraph,()->i32,h,{
super::with_edit_state(|s| s.put_char = super::PutCharState::None);
 let mut shown=false;if redrawing()&&!buffer::reovim_char_avail(){super::redraw::reovim_ins_redraw(false);super::ui::reovim_edit_putchar(63,true);shown=true;show_character(11);}
 *crate::input::buffer::buffer_hf::no_mapping()+=1;*crate::input::buffer::buffer_hf::allow_keys()+=1;let first=buffer::reovim_plain_vgetc();*crate::input::buffer::buffer_hf::no_mapping()-=1;*crate::input::buffer::buffer_hf::allow_keys()-=1;if shown{super::ui::reovim_edit_unputchar();}
 if first<0||reovim_base::editor_globals::mod_mask()!=0{clear_show();reovim_insert_special(first,1,0);return 0;}
 if first!=27{
  shown=false;if redrawing()&&!buffer::reovim_char_avail(){super::redraw::reovim_ins_redraw(false);if crate::value::expression::text::reovim_char2cells(first)==1{super::redraw::reovim_ins_redraw(false);super::ui::reovim_edit_putchar(first,true);shown=true;}show_character(first);}
  *crate::input::buffer::buffer_hf::no_mapping()+=1;*crate::input::buffer::buffer_hf::allow_keys()+=1;let second=buffer::reovim_plain_vgetc();*crate::input::buffer::buffer_hf::no_mapping()-=1;*crate::input::buffer::buffer_hf::allow_keys()-=1;if shown{super::ui::reovim_edit_unputchar();}
  if second!=27{buffer::reovim_AppendToRedobuff(c"\x16".as_ptr().cast());let character=digraph::reovim_digraph_get(first,second,true);clear_show();return character;}
 }clear_show();0
});
fn special(character: i32) -> bool {
    !(32..127).contains(&character) || matches!(character, 48 | 94)
}
fn white(character: i32) -> bool {
    matches!(character, 32 | 9)
}
fn word(character: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf->b_chartab` is initialized.
    unsafe {
        crate::unicode::reovim_isword(
            character,
            super::buffer().add(KEYWORD_OFFSET).cast(),
            super::reovim_input_unicode_property,
        )
    }
}

text!(reovim_insertchar,(character:i32,flags:i32,second_indent:i32)->(),_h,{
let mut character=character;let force=flags&1;let width=text_width(force!=0);let blank=crate::input::edit::lifecycle::format_option(98);
 if width>0&&(force!=0||(!white(character)&&!(*crate::input::state::state_hf::mode()&0x100!=0&&*crate::input::state::state_hf::mode()&0x200==0&&*super::lifecycle::cursor_text()!=0)
  &&((*super::cursor()).line!=(*(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>())).line||((!crate::input::edit::lifecycle::format_option(108)||super::with_edit_state(|s| s.insstart_textlen)<=width)&&(!blank||super::with_edit_state(|s| s.insstart_blank_vcol)<=width))))){
  let mut internal=true;let column=super::ui::reovim_get_nolist_virtcol()+crate::value::expression::text::reovim_char2cells(if character!=0{character}else{crate::input::edit::lifecycle::cursor_character()});
  if **super::buffer().add(FORMAT_EXPRESSION_OFFSET).cast::<*const u8>()!=0&&flags&8==0&&(force!=0||column>width){
   internal=expression_format((*super::cursor()).line,1,character)!=0;super::with_edit_state(|s| s.ins_need_undo = true);
  }
  if internal{internal_format(width,second_indent,flags,character==0,character);}
 }
 if character==0{return;}
 if reovim_base::editor_globals::did_ai()&&character== reovim_base::editor_globals::end_comment_pending(){
  let mut leader=[0u8;50];let line=super::arrow::current_line();let mut option=core::ptr::null_mut();
  let length=crate::storage::change::leader::reovim_change_leader_length(line,&mut option,false,true);
  if length>0&&!CStr::from_ptr(option.cast()).to_bytes().iter().all(|byte|*byte!=b'm'){
   while *option!=0&&*option.sub(1)!=b':'{option=option.add(1);}
   let mut middle=crate::options::reovim_copy_option_part(&mut option,leader.as_mut_ptr(),50,c",".as_ptr().cast_mut().cast())as i32;
   while middle>0&&white(leader[(middle-1)as usize]as i32){middle-=1;}
   while *option!=0&&*option.sub(1)!=b':'{option=option.add(1);}
   let end=crate::options::reovim_copy_option_part(&mut option,leader.as_mut_ptr(),50,c",".as_ptr().cast_mut().cast())as i32;
   let mut index=(*super::cursor()).col;loop{index-=1;if index<0||!white(*line.add(index as usize)as i32){break;}}index+=1;index-=middle;
   if index>=0&&end>0&&leader[(end-1)as usize]as i32== reovim_base::editor_globals::end_comment_pending(){
    super::lifecycle::reovim_backspace_until_column(index);
    crate::storage::change::reovim_change_insert_bytes(leader.as_mut_ptr(),(end-1)as usize);
   }
  }
 }
 reovim_base::editor_globals::set_end_comment_pending(0);reovim_base::editor_globals::set_did_ai(false);reovim_base::editor_globals::set_did_si(false);reovim_base::editor_globals::set_can_si(false);reovim_base::editor_globals::set_can_si_back(false);
 if !special(character)&&crate::text_unicode::reovim_text_charlen(character)==1&&!has_event(CHARACTER_PRE_EVENT)
  &&!*super::retired::test_disable_char_avail()&&buffer::reovim_vpeekc()!=0&&*crate::input::state::state_hf::mode()&0x100==0&&!crate::input::edit::controller::indent_on()&&*crate::startup::globals_retired::p_ri.get().cast::<i32>()==0{
  let mut text=[0u8;101];let mut column=0;text[0]=character as u8;let mut length=1usize;if width>0{column=super::ui::reovim_get_nolist_virtcol();}
  loop{
   character=buffer::reovim_vpeekc();
   if character==0||special(character)||crate::utf8::lead_length(character as u8)!=1||length>=100{break;}
   if width!=0{let byte=text[length-1];column+=if byte<128{(*crate::value::expression::text::chartab().add(byte as usize)&7)as i32}else{0};if column>=width{break;}}
   if !reovim_base::editor_globals::no_abbr()&&!word(character)&&word(text[length-1]as i32){break;}
   character=buffer::reovim_vgetc();text[length]=character as u8;length+=1;
  }
  digraph::reovim_do_digraph(-1);digraph::reovim_do_digraph(text[length-1]as i32);text[length]=0;
  crate::storage::change::reovim_change_insert_string(text.as_mut_ptr(),length);
  let start=if flags&4!=0{super::reovim_redo_literal(text[0]as i32);1}else{0};
  if text[start]!=0{buffer::reovim_AppendToRedobuffLit(text.as_ptr().add(start),-1);}
 }else{
  let length=crate::text_unicode::reovim_text_charlen(character);
  if length>1{let mut text=[0u8;7];crate::unicode::reovim_utf_char2bytes(character,text.as_mut_ptr());text[length as usize]=0;
   crate::storage::change::reovim_change_insert_character_bytes(text.as_mut_ptr(),length as usize);buffer::reovim_AppendCharToRedobuff(character);
  }else{crate::storage::change::reovim_change_insert_character(character);if flags&4!=0{super::reovim_redo_literal(character);}else{buffer::reovim_AppendCharToRedobuff(character);}}
 }
});

text!(reovim_do_insert_char_pre,(character:i32)->*mut u8,_h,{
let mode=crate::input::state::state_hf::mode().cast_mut();let saved= *mode;
 if character==29||!has_event(CHARACTER_PRE_EVENT){return core::ptr::null_mut();}
 let mut bytes=[0u8;22];let length=crate::unicode::reovim_utf_char2bytes(character,bytes.as_mut_ptr())as usize;bytes[length]=0;
 *crate::startup::globals_retired::textlock.get().cast::<i32>()+=1;crate::input::edit::controller::set_variable(CHARACTER_VARIABLE,bytes.as_ptr(),length as isize);
 let mut result=core::ptr::null_mut();
 if super::controller::reovim_ins_apply_autocmds(CHARACTER_PRE_EVENT)!=0{
  let value=variable_string(CHARACTER_VARIABLE);
  if CStr::from_ptr(bytes.as_ptr().cast())!=CStr::from_ptr(value.cast()){
   result=crate::allocation::reovim_xstrdup(variable_string(CHARACTER_VARIABLE));
  }
 }
 crate::input::edit::controller::set_variable(CHARACTER_VARIABLE,core::ptr::null(),-1);*crate::startup::globals_retired::textlock.get().cast::<i32>()-=1;*mode=saved;result
});
fn prompt_start() -> *mut super::Position {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `PROMPT_START_OFFSET` is `b_prompt_start`.
    unsafe { super::buffer().add(super::PROMPT_START_OFFSET).cast() }
}
text!(reovim_init_prompt,(pending_command:i32)->(),_h,{
 let prompt=super::reovim_prompt_text();let prompt_length=CStr::from_ptr(prompt.cast()).to_bytes().len()as i32;
 if (*prompt_start()).line<1||(*prompt_start()).line>*super::buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>(){
  (*prompt_start()).line=(*prompt_start()).line.min(*super::buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>()).max(1);
  *super::buffer().add(PROMPT_APPEND_OFFSET).cast::<bool>()=true;
 }
 (*super::cursor()).line=(*super::cursor()).line.max((*prompt_start()).line);
 let text=crate::storage::memline::reovim_ml_get((*prompt_start()).line);
 let length=crate::storage::memline::reovim_ml_length((*prompt_start()).line);
 let mut missing=(*prompt_start()).col<prompt_length||(*prompt_start()).col>length;
 if !missing{let start=(*prompt_start()).col-prompt_length;for index in 0..prompt_length{if *text.add((start+index)as usize)!= *prompt.add(index as usize){missing=true;break;}}}
 if (*prompt_start()).line==(*super::cursor()).line&&missing{
  if *text==0{
   crate::storage::memline::reovim_ml_replace_current((*prompt_start()).line,prompt,true);
   crate::storage::change::reovim_change_inserted((*prompt_start()).line,0,0,prompt_length);
  }else{
   let line= *super::buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();
   crate::storage::memline::reovim_ml_append_current(line,prompt,0,0);
   crate::storage::change::reovim_change_line_marks(line,1,false);
   (*prompt_start()).line= *super::buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();
   *super::buffer().add(PROMPT_APPEND_OFFSET).cast::<bool>()=true;
   crate::storage::undo::reovim_undo_clear_and_free(super::buffer().cast());
  }
  (*prompt_start()).col=prompt_length;(*super::cursor()).line= *super::buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();
  crate::input::edit::lifecycle::advance(reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::input::buffer::buffer_hf::current_window()),crate::input::edit::movement::MAX_COLUMN);
 }
 if (*crate::startup::globals_retired::Insstart_orig.get().cast_const().cast::<crate::value::mbyte::Position>()).line!=(*prompt_start()).line||(*crate::startup::globals_retired::Insstart_orig.get().cast_const().cast::<crate::value::mbyte::Position>()).col!=(*prompt_start()).col{
  (*(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>())).line=(*prompt_start()).line;(*(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>())).col=(*prompt_start()).col;*crate::startup::globals_retired::Insstart_orig.get().cast::<crate::value::mbyte::Position>()= *(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>());
  let start_col = (*(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>())).col;super::with_edit_state(|s| { s.insstart_textlen = start_col; s.insstart_blank_vcol = crate::input::edit::movement::MAX_COLUMN; });reovim_base::editor_globals::set_arrow_used(false);
 }
 if pending_command==65{crate::input::edit::lifecycle::advance(reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::input::buffer::buffer_hf::current_window()),crate::input::edit::movement::MAX_COLUMN);}
 if (*prompt_start()).line==(*super::cursor()).line{(*super::cursor()).col=(*super::cursor()).col.max((*prompt_start()).col);}
 check_cursor(*crate::input::buffer::buffer_hf::current_window());
});
pub use crate::decoration::CharacterSizeContext;
text!(reovim_ins_copychar,(line_number:i32)->i32,_h,{
if line_number<1||line_number>*super::buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>(){crate::input::edit::movement::beep(COPY_BEEP);return 0;}
 crate::input::edit::ui::validate_virtual(*crate::input::buffer::buffer_hf::current_window());let target= *(*crate::input::buffer::buffer_hf::current_window()).cast::<u8>().add(crate::input::edit::ui::VIRTUAL_COLUMN).cast::<i32>();
 let line=crate::storage::memline::reovim_ml_get(line_number);
 let mut ci=crate::render::char_info(line);
 // Character-size state is local and is unused when no column traversal occurs.
 if target>0&&*ci.ptr!=0{
 // Native init_size owns field initialization; the raw storage is never a Rust value.
 let mut context=crate::input::empty_character_size_context();let raw=(&raw mut context).cast();
 let typ=crate::cursor::init_size(raw,*crate::input::buffer::buffer_hf::current_window(),line_number,line);let mut column=0;
 while column<target&&*ci.ptr!=0{
  // The fast Native path has no decoration/wrapping head for non-tab ASCII.
  // Read its live character table directly instead of a Rust -> C -> Rust round trip.
  column+=if typ&&*ci.ptr<128&&*ci.ptr!=9{i32::from(*crate::value::expression::text::chartab().add(*ci.ptr as usize)&7)}else{crate::cursor::char_size(typ,column,ci.ptr,ci.chr.value,raw).width};if column>target{break;}
  let next=ci.ptr.add(ci.chr.len as usize);ci=if *next<0x80{crate::render::char_info(next)}else{crate::render::reovim_utfc_next_direct(ci,crate::grapheme::utf8proc_grapheme_break_stateful,crate::value::mbyte::arabic_shaping())};
 }
 }
 let character=if ci.chr.value<0{*ci.ptr as i32}else{ci.chr.value};if character==0{crate::input::edit::movement::beep(COPY_BEEP);}character
});
text!(reovim_ins_ctrl_ey,(typed:i32)->i32,h,{
let mut character=typed;
 if crate::input::complete::tail::reovim_ctrl_x_mode_scroll(){
  if character==25{scroll_down();}else{scroll_up();}crate::input::edit::movement::redraw(*crate::input::buffer::buffer_hf::current_window(),crate::input::edit::movement::REDRAW_VALID);
 }else{
  character=reovim_ins_copychar((*super::cursor()).line+if character==25{-1}else{1});
  if character!=0{
   if character<256&&!alphanumeric(character){buffer::reovim_AppendToRedobuff(c"\x16".as_ptr().cast());}
   let saved= *super::buffer().add(TEXT_WIDTH_OFFSET).cast::<i64>();*super::buffer().add(TEXT_WIDTH_OFFSET).cast::<i64>()= -1;
   reovim_insert_special(character,1,0);*super::buffer().add(TEXT_WIDTH_OFFSET).cast::<i64>()=saved;
   super::with_edit_state(|s| s.revins.record_char());character=22;crate::input::edit::lifecycle::auto_format(false,true);
  }
 }character
});
text!(reovim_ins_shift,(character:i32,last:i32)->(),_h,{
if super::arrow::reovim_stop_arrow()==0{return;}buffer::reovim_AppendCharToRedobuff(character);
 let typ=if character==4&&matches!(last,48|94)&&(*super::cursor()).col>0{
  (*super::cursor()).col-=1;crate::input::edit::lifecycle::delete_character(false);if *crate::input::state::state_hf::mode()&0x100!=0{super::reovim_replace_pop_ins();}
  if last==94{reovim_base::editor_globals::set_old_indent(crate::value::indent::reovim_indent_size_ts(super::arrow::current_line(),*super::buffer().add(crate::value::indent::retired::B_P_TS).cast::<i64>(),*super::buffer().add(crate::value::indent::retired::B_P_VTS_ARRAY).cast::<*mut i32>()));}1
 }else if character==4{3}else{2};
 let mut context = crate::input::empty_character_size_context();crate::value::indent::reovim_change_indent(typ,0,1,true,core::ptr::addr_of_mut!(context).cast());
 if reovim_base::editor_globals::did_ai(){let mut p=super::arrow::current_line();while matches!(*p,b' '|b'\t'){p=p.add(1);}
 if *p!=0{reovim_base::editor_globals::set_did_ai(false);}}
 reovim_base::editor_globals::set_did_si(false);reovim_base::editor_globals::set_can_si(false);reovim_base::editor_globals::set_can_si_back(false);super::with_edit_state(|s| s.can_cindent = false);
});

pub(crate) use crate::cursor::viewport::scroll::reovim_scrolldown_clamp as scroll_down;
pub(crate) use crate::cursor::viewport::scroll::reovim_scrollup_clamp as scroll_up;

#[cfg(test)]
mod tests {
    use super::{alphanumeric, special, white};

    #[test]
    fn insert_text_char_predicates() {
        assert!(alphanumeric(b'a' as i32));
        assert!(alphanumeric(b'Z' as i32));
        assert!(alphanumeric(b'7' as i32));
        assert!(!alphanumeric(b'_' as i32));
        assert!(!alphanumeric(-1));
        assert!(!alphanumeric(256));

        assert!(white(b' ' as i32));
        assert!(white(b'\t' as i32));
        assert!(!white(b'\n' as i32));

        assert!(special(0));
        assert!(special(31));
        assert!(special(127));
        assert!(special(b'0' as i32));
        assert!(special(b'^' as i32));
        assert!(!special(b'a' as i32));
        assert!(!special(b' ' as i32));
    }
}

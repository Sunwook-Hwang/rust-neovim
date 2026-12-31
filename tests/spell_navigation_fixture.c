static const char *last;
const char *reovim_spell_navigation_last(void){return last;}
#define CHECK(n,a,b) do{last=n;if((a)!=(b))return 0;(*count)++;}while(0)
static void free_matches(char **matches,int n){for(int i=0;i<n;i++)xfree(matches[i]);xfree(matches);}
int reovim_spell_navigation_fixture(uint64_t *count){
 const ReovimSpellNavigationHost *h=&reovim_spell_navigation_host;pos_T original=curwin->w_cursor;bool interrupted=got_int;bool saved_need=*h->need_cap;emsg_silent++;
 for(int col=0;col<=ml_get_buf_len(curwin->w_buffer,original.lnum);col++){
  CHECK("capital need at every byte column",native_check_need_cap(curwin,original.lnum,col),reovim_spell_navigation_cap(curwin,original.lnum,col,h));
  CHECK("word start at every byte column",native_spell_word_start(col),reovim_spell_navigation_word_start(col,h));
  native_spell_expand_check_cap(col);reovim_spell_navigation_expand_cap(col,h);CHECK("completion cap state",spell_expand_need_cap,*h->need_cap);
 }
 for(int curline=0;curline<2;curline++)for(int dir=-1;dir<=1;dir+=2)for(int behavior=0;behavior<3;behavior++)for(int stop=0;stop<2;stop++){
  got_int=stop;DecorState before=decor_state;curwin->w_cursor=original;hlf_T ca=HLF_SPL,ra=ca;
  size_t cl=native_spell_move_to(curwin,dir,(smt_T)behavior,curline,&ca);pos_T cp=curwin->w_cursor;
  CHECK("C decoration state restored",memcmp(&before,&decor_state,sizeof(before)),0);
  curwin->w_cursor=original;size_t rl=reovim_spell_navigation_move(curwin,dir,behavior,curline,&ra,h);pos_T rp=curwin->w_cursor;
  CHECK("move length",cl,rl);CHECK("move position",memcmp(&cp,&rp,sizeof(cp)),0);CHECK("move attribute (backward unchanged)",ca,ra);
  CHECK("Rust decoration state restored",memcmp(&before,&decor_state,sizeof(before)),0);
 }
 got_int=interrupted;curwin->w_cursor=original;
 // The navigation-column parent is also called separately with a fresh local state.
 DecorState saved=decor_state;int cn=-1,rn=-1;memset(&decor_state,0,sizeof(decor_state));TriState cs=native_decor_spell_nav_col(curwin,original.lnum,&cn,original.col);cs=native_decor_spell_nav_col(curwin,original.lnum,&cn,original.col);decor_state_free(&decor_state);
 memset(&decor_state,0,sizeof(decor_state));TriState rs=reovim_spell_navigation_decor(curwin,original.lnum,&rn,original.col,h);rs=reovim_spell_navigation_decor(curwin,original.lnum,&rn,original.col,h);decor_state_free(&decor_state);decor_state=saved;CHECK("decor spelling",cs,rs);CHECK("decor line reuse",cn,rn);
 CHECK("syntax spelling",native_can_syn_spell(curwin,original.lnum,original.col),reovim_spell_navigation_syntax(curwin,original.lnum,original.col,h));
 for(int cap=0;cap<2;cap++){spell_expand_need_cap=cap;*h->need_cap=cap;char **cm,**rm;int cl=native_expand_spelling(original.lnum,"helllo",&cm),rl=reovim_spell_navigation_expand(original.lnum,"helllo",&rm,h);CHECK("suggestion count",cl,rl);for(int i=0;i<cl;i++)CHECK("suggestion bytes",strcmp(cm[i],rm[i]),0);free_matches(cm,cl);free_matches(rm,rl);}
 *h->need_cap=saved_need;emsg_silent--;return 1;
}

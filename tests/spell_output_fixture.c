static const char *last;
const char *reovim_spell_output_last(void){return last;}
#define CHECK(n,a,b) do{last=n;if((a)!=(b))return 0;(*count)++;}while(0)
static void clear_lines(void){while(curbuf->b_ml.ml_line_count>1)ml_delete(curbuf->b_ml.ml_line_count);ml_replace(1,xstrdup(""),false);}
typedef struct {int lines,matches,direction,result;char **text;char **completion;int *flags;} Snapshot;
static Snapshot snapshot(int direction,int result,compl_T *first){
 Snapshot s={.lines=curbuf->b_ml.ml_line_count,.direction=direction,.result=result};s.text=xcalloc((size_t)s.lines,sizeof(char *));for(int i=0;i<s.lines;i++)s.text[i]=xstrdup(ml_get(i+1));
 for(compl_T *p=first;p!=NULL;){s.matches++;p=p->cp_next;if(p==first)break;assert(s.matches<10000);}
 s.completion=xcalloc((size_t)s.matches,sizeof(char *));s.flags=xcalloc((size_t)s.matches,sizeof(int));compl_T *p=first;
 for(int i=0;i<s.matches;i++){s.completion[i]=xstrdup(p->cp_str.data);s.flags[i]=p->cp_flags;p=p->cp_next;}return s;
}
static void destroy(Snapshot *s){for(int i=0;i<s->lines;i++)xfree(s->text[i]);for(int i=0;i<s->matches;i++)xfree(s->completion[i]);xfree(s->text);xfree(s->completion);xfree(s->flags);}
static void clear_matches(compl_T *p,const ReovimCompleteHost *h){compl_T *first=p;while(p!=NULL){compl_T *next=p->cp_next;reovim_ins_compl_item_free(p,h);p=next;if(p==first)break;}}
int reovim_spell_output_fixture(char *word,char *pattern,int dumpflags,int wordflags,int kind,int interruption,uint64_t *count){
 const ReovimSpellOutputHost *h=&reovim_spell_output_host;slang_T *lang=LANGP_ENTRY(curwin->w_s->b_langp,0)->lp_slang;Snapshot snapshots[2];
 for(int rust=0;rust<2;rust++){
  clear_lines();void *first=NULL,*current=NULL,*shown=NULL,*old=NULL;String pat={.data=pattern,.size=pattern?strlen(pattern):0},leader={0},orig=pat;bool stop=(interruption&1)!=0,expired=(interruption&2)!=0;
  ReovimCompleteHost completion=*h->completion;completion.first=&first;completion.current=&current;completion.shown=&shown;completion.old=&old;completion.pattern=&pat;completion.leader=&leader;completion.original=&orig;completion.completion_interrupted=&stop;completion.time_expired=&expired;
  fixture_completion=&completion;ReovimSpellOutputHost custom=*h;custom.completion=&completion;Direction dir=BACKWARD;int result=0;
  if(kind==0){if(rust)reovim_spell_output_word(lang,word,pattern,&dir,dumpflags,wordflags,0,&custom);else native_dump_word(lang,word,pattern,&dir,dumpflags,wordflags,0);}
  else if(kind==1){if(rust)result=reovim_spell_output_prefixes(lang,word,pattern,&dir,dumpflags,wordflags,1,&custom);else result=native_dump_prefixes(lang,word,pattern,&dir,dumpflags,wordflags,1);}
  else {if(rust)reovim_spell_output_dump(pattern,0,&dir,dumpflags,&custom);else native_spell_dump_compl(pattern,0,&dir,dumpflags);}
  snapshots[rust]=snapshot(dir,result,first);clear_matches(first,&completion);
 }
 Snapshot *c=&snapshots[0],*r=&snapshots[1];CHECK("output line count",c->lines,r->lines);CHECK("completion count",c->matches,r->matches);CHECK("completion direction",c->direction,r->direction);CHECK("prefix return line",c->result,r->result);
 for(int i=0;i<c->lines;i++)CHECK("output bytes",strcmp(c->text[i],r->text[i]),0);for(int i=0;i<c->matches;i++){CHECK("completion bytes",strcmp(c->completion[i],r->completion[i]),0);CHECK("completion flags",c->flags[i],r->flags[i]);}
 destroy(c);destroy(r);clear_lines();return 1;
}
void reovim_spell_output_dispatch(int rust,int kind,int force){exarg_T e={.forceit=force};if(kind==0){if(rust)reovim_spell_output_replace(&e,&reovim_spell_output_host);else native_ex_spellrepall(&e);}else if(kind==1){if(rust)reovim_spell_output_info(&e,&reovim_spell_output_host);else native_ex_spellinfo(&e);}else{if(rust)reovim_spell_output_ex_dump(&e,&reovim_spell_output_host);else native_ex_spelldump(&e);}}
void reovim_spell_output_replacement(const char *from,const char *to){xfree(repl_from);xfree(repl_to);repl_from=from?xstrdup(from):NULL;repl_to=to?xstrdup(to):NULL;}
void reovim_spell_output_count(const char *word,int times){for(int i=0;i<times;i++)count_common_word(LANGP_ENTRY(curwin->w_s->b_langp,0)->lp_slang,(char *)word,-1,1);}
int reovim_spell_output_incoming(uint64_t *count){
 const ReovimCompleteHost *h=&reovim_complete_host;
 CHECK("completion word start direct",h->spell_start==reovim_spell_word_start_direct,1);CHECK("completion cap direct",h->spell_capital==reovim_spell_expand_cap_direct,1);CHECK("completion dump direct",h->spell_dump==reovim_spell_dump_direct,1);CHECK("completion previous direct",h->spell_previous==reovim_spell_previous_direct,1);
 CHECK("winline check direct",reovim_winline_host.spell_check==reovim_spell_lookup_check_direct,1);CHECK("winline move direct",reovim_winline_host.spell_move==reovim_spell_navigation_move_direct,1);CHECK("winline word end direct",reovim_winline_host.spell_word_end==reovim_spell_word_end_direct,1);
 CHECK("string compile direct",reovim_option_string_host.compile_cap==reovim_spell_compile_cap_direct,1);CHECK("startup table direct",reovim_option_startup_host.spell_chartab==reovim_spell_table_init_direct,1);CHECK("screen spell window direct",reovim_screen_host.spell_window==reovim_spell_window_direct,1);
 CHECK("winline cap direct",reovim_winline_host.need_cap==reovim_spell_need_cap_direct,1);CHECK("winline cat direct",reovim_winline_host.spell_cat==reovim_spell_cat_line_direct,1);CHECK("completion expand direct",h->spelling_completion==reovim_spell_expand_direct,1);
 CHECK("builtin language direct",reovim_spell_builtin_host.parse_language==reovim_spell_language_parse_direct,1);CHECK("builtin move direct",reovim_spell_builtin_host.move_to==reovim_spell_navigation_move_direct,1);CHECK("builtin check direct",reovim_spell_builtin_host.check==reovim_spell_lookup_check_direct,1);CHECK("builtin soundfold direct",reovim_spell_builtin_host.soundfold==reovim_spell_soundfold_direct,1);
 int found=0;for(int i=0;i<reovim_ex_lookup_host.count;i++){const CommandDefinition *c=reovim_ex_lookup_host.commands+i;
  if(strcmp(c->cmd_name,"spellinfo")==0){CHECK("generated info direct",c->cmd_func==reovim_spell_info_direct,1);found++;}
  if(strcmp(c->cmd_name,"spelldump")==0){CHECK("generated dump direct",c->cmd_func==reovim_spell_ex_dump_direct,1);found++;}
  if(strcmp(c->cmd_name,"spellrepall")==0){CHECK("generated repall direct",c->cmd_func==reovim_spell_repall_direct,1);found++;}
 }CHECK("three generated handlers",found,3);return 1;
}

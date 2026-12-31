static const char *last;
const char *reovim_spell_language_last(void){return last;}
#define CHECK(n,a,b) do{last=n;if((a)!=(b))return 0;(*count)++;}while(0)
int reovim_spell_language_fixture(int selected,uint64_t *count){
 (void)selected;
 const ReovimSpellLanguageHost *h=&reovim_spell_language_host;
 CHECK("reload directly uses Rust parse",reovim_spell_language_parse_direct!=NULL,1);
 const char *patterns[]={NULL,"","[.!?]\\_[\\])'\" \\t]\\+","a*","\\("};
 for(size_t i=0;i<5;i++){synblock_T cs={0},rs={0};cs.b_p_spc=rs.b_p_spc=(char *)patterns[i];cs.b_cap_prog=vim_regcomp("^old",RE_MAGIC);rs.b_cap_prog=vim_regcomp("^old",RE_MAGIC);regprog_T *co=cs.b_cap_prog,*ro=rs.b_cap_prog;emsg_silent++;const char *ce=native_compile_cap_prog(&cs),*re=reovim_spell_language_compile(&rs,h);emsg_silent--;CHECK("cap error presence",ce==NULL,re==NULL);if(ce){CHECK("cap error text",strcmp(ce,re),0);CHECK("cap prior program restored",cs.b_cap_prog==co&&rs.b_cap_prog==ro,1);}CHECK("cap program presence",cs.b_cap_prog==NULL,rs.b_cap_prog==NULL);if(cs.b_cap_prog){regmatch_T cm={.regprog=cs.b_cap_prog},rm={.regprog=rs.b_cap_prog};CHECK("cap regex match",vim_regexec(&cm,"old",0),vim_regexec(&rm,"old",0));cs.b_cap_prog=cm.regprog;rs.b_cap_prog=rm.regprog;}vim_regfree(cs.b_cap_prog);vim_regfree(rs.b_cap_prog);}
 // Dictionaries are loaded by the Lua probe before this comparison. No runtime calls needed.
 const char *ce=native_parse_spelllang(curwin);int len=curwin->w_s->b_langp.ga_len;langp_T *snapshot=xmemdupz(curwin->w_s->b_langp.ga_data,(size_t)len*sizeof(langp_T));bool mid[256];memcpy(mid,curwin->w_s->b_spell_ismw,sizeof(mid));char *wide=curwin->w_s->b_spell_ismw_mb?xstrdup(curwin->w_s->b_spell_ismw_mb):NULL;int cjk=curwin->w_s->b_cjk;
 const char *re=reovim_spell_language_parse(curwin,h);CHECK("parse result",ce==NULL,re==NULL);CHECK("language count",len,curwin->w_s->b_langp.ga_len);CHECK("language records",memcmp(snapshot,curwin->w_s->b_langp.ga_data,(size_t)len*sizeof(langp_T)),0);CHECK("midword table",memcmp(mid,curwin->w_s->b_spell_ismw,sizeof(mid)),0);CHECK("midword wide presence",wide==NULL,curwin->w_s->b_spell_ismw_mb==NULL);if(wide)CHECK("midword wide",strcmp(wide,curwin->w_s->b_spell_ismw_mb),0);CHECK("CJK",cjk,curwin->w_s->b_cjk);xfree(snapshot);xfree(wide);
 CHECK("option result",native_did_set_spell_option()==NULL,reovim_spell_language_option(h)==NULL);
 bool saved=*h->recursive;*h->recursive=true;CHECK("recursive parse suppressed",reovim_spell_language_parse(curwin,h)==NULL,1);*h->recursive=saved;
 return 1;
}

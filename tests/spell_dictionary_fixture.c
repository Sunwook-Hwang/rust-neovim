static const char *last;
const char *reovim_spell_dictionary_last(void){return last;}
#define CHECK(n,a,b) do{last=n;if((a)!=(b))return 0;(*count)++;}while(0)
#define BYTES(n,a,b,size) CHECK(n,memcmp(a,b,size),0)
static void compare_count(slang_T *a,slang_T *b,const char *key,int *ok){hashitem_T *x=hash_find(&a->sl_wordcount,key),*y=hash_find(&b->sl_wordcount,key);*ok=(HASHITEM_EMPTY(x)==HASHITEM_EMPTY(y));if(*ok&&!HASHITEM_EMPTY(x))*ok=HI2WC(x)->wc_count==HI2WC(y)->wc_count;}
int reovim_spell_dictionary_fixture(const char *spec,const char *word,uint64_t *count){
 const ReovimSpellDictionaryHost *h=&reovim_spell_dictionary_host;
 slang_T *c=native_slang_alloc("fixture"),*r=reovim_spell_dictionary_alloc("fixture",h);
 CHECK("allocation name",strcmp(c->sl_name,r->sl_name),0);CHECK("allocation defaults",c->sl_compmax,r->sl_compmax);
 c->sl_syllable=xstrdup(spec);r->sl_syllable=xstrdup(spec);
 CHECK("syllable initialization",native_init_syl_tab(c),reovim_spell_dictionary_syllable_init(r,h));
 CHECK("syllable len",c->sl_syl_items.ga_len,r->sl_syl_items.ga_len);CHECK("syllable base",strcmp(c->sl_syllable,r->sl_syllable),0);
 for(int i=0;i<c->sl_syl_items.ga_len;i++){syl_item_T *a=(syl_item_T *)c->sl_syl_items.ga_data+i,*b=(syl_item_T *)r->sl_syl_items.ga_data+i;CHECK("syllable item length",a->sy_len,b->sy_len);BYTES("syllable item",a->sy_chars,b->sy_chars,(size_t)a->sy_len+1);}
 CHECK("syllable count",native_count_syllables(c,word),reovim_spell_dictionary_syllables(r,word,h));
 for(int len=-1;len<256;len++){char key[300];memset(key,'x',sizeof(key));key[299]=0;
  for(int j=0;j<260;j++){native_count_common_word(c,key,len,255);reovim_spell_dictionary_count_word(r,key,len,255,h);}
  CHECK("word hash used",c->sl_wordcount.ht_used,r->sl_wordcount.ht_used);int ok;key[len==-1?299:len]=0;compare_count(c,r,key,&ok);CHECK("word count saturation",ok,1);
 }
 const char *regions[]={"","us","usgb","usgbcaaufrdenljp"};const char *requested[]={"us","gb","ca","zz",""};
 for(size_t i=0;i<4;i++)for(size_t j=0;j<5;j++)CHECK("region",native_find_region(regions[i],requested[j]),reovim_spell_dictionary_region(regions[i],requested[j],h));
 const char *rules[]={"","ab","ab/cd","[ab]c","[ab][cd]/ef","\200\377","[\200\377]a"};const char *flags[]={"","a","ab","ac","bc","cd","ef","abc","\200\377","\377a"};
 for(size_t i=0;i<7;i++){c->sl_comprules=(uint8_t *)xstrdup(rules[i]);r->sl_comprules=(uint8_t *)xstrdup(rules[i]);for(size_t j=0;j<10;j++)CHECK("compound rule",native_match_compoundrule(c,(const uint8_t *)flags[j]),reovim_spell_dictionary_compound_rule(r,(const uint8_t *)flags[j],h));xfree(c->sl_comprules);xfree(r->sl_comprules);c->sl_comprules=r->sl_comprules=NULL;}
 char *patterns[]={"ab","cd","","x","longpattern","","",""};garray_T pat={.ga_data=patterns};char combined[]="abcdxyz";
 for(int length=0;length<=7;length++)for(int n=0;n<=8;n++){pat.ga_len=n;CHECK("compound pattern",native_match_checkcompoundpattern(combined,length,&pat),reovim_spell_dictionary_compound_pattern(combined,length,&pat,h));}
 const char *mids[]={"","'-","·界🙂","á界·界","\255\195a"};
 for(size_t i=0;i<5;i++){synblock_T cs={0},rs={0};win_T cw={.w_s=&cs},rw={.w_s=&rs};c->sl_midword=xstrdup(mids[i]);r->sl_midword=xstrdup(mids[i]);native_use_midword(c,&cw);reovim_spell_dictionary_midword(r,&rw,h);BYTES("midword byte table",cs.b_spell_ismw,rs.b_spell_ismw,sizeof(cs.b_spell_ismw));CHECK("midword null",cs.b_spell_ismw_mb==NULL,rs.b_spell_ismw_mb==NULL);if(cs.b_spell_ismw_mb)CHECK("midword bytes",strcmp(cs.b_spell_ismw_mb,rs.b_spell_ismw_mb),0);native_clear_midword(&cw);reovim_spell_dictionary_midword_clear(&rw,h);BYTES("midword cleared",cs.b_spell_ismw,rs.b_spell_ismw,sizeof(cs.b_spell_ismw));CHECK("midword freed",rs.b_spell_ismw_mb==NULL,1);xfree(c->sl_midword);xfree(r->sl_midword);c->sl_midword=r->sl_midword=NULL;}
 int ids[]={0x01000101,0x02000201,0x00000302};c->sl_pidxs=xmemdupz(ids,sizeof(ids));r->sl_pidxs=xmemdupz(ids,sizeof(ids));c->sl_prefixcnt=r->sl_prefixcnt=4;c->sl_prefprog=xcalloc(4,sizeof(regprog_T *));r->sl_prefprog=xcalloc(4,sizeof(regprog_T *));
 const char *expr[]={NULL,"^a","^b",".*"};for(int i=1;i<4;i++){c->sl_prefprog[i]=vim_regcomp((char *)expr[i],RE_MAGIC);r->sl_prefprog[i]=vim_regcomp((char *)expr[i],RE_MAGIC);}
 for(int total=0;total<=3;total++)for(int id=0;id<4;id++)for(int aff=0;aff<2;aff++)for(int req=0;req<2;req++){int fl=(id<<24)|(aff?WF_HAS_AFF:0);CHECK("prefix",native_valid_word_prefix(total,0,fl,(char *)word,c,req),reovim_spell_dictionary_prefix(total,0,fl,(char *)word,r,req,h));}
 c->sl_compprog=vim_regcomp("^[ab]*$",RE_MAGIC);r->sl_compprog=vim_regcomp("^[ab]*$",RE_MAGIC);
 for(int max=0;max<4;max++)for(int syl=0;syl<4;syl++)for(size_t f=0;f<10;f++){c->sl_compmax=r->sl_compmax=max;c->sl_compsylmax=r->sl_compsylmax=syl;CHECK("compound regex syllables",native_can_compound(c,word,(const uint8_t *)flags[f]),reovim_spell_dictionary_compound(r,word,(const uint8_t *)flags[f],h));}

 for(int side=0;side<2;side++){
  slang_T *p=side?r:c;
  p->sl_fname=xstrdup("fixture.spl");p->sl_info=xstrdup("information");p->sl_midword=xstrdup("'-");
  p->sl_fbyts=xcalloc(1,1);p->sl_kbyts=xcalloc(1,1);p->sl_pbyts=xcalloc(1,1);p->sl_fidxs=xcalloc(1,sizeof(idx_T));p->sl_kidxs=xcalloc(1,sizeof(idx_T));
  for(int array=0;array<2;array++){garray_T *g=array?&p->sl_repsal:&p->sl_rep;ga_grow(g,2);g->ga_len=2;fromto_T *v=g->ga_data;for(int i=0;i<2;i++){v[i].ft_from=xstrdup("from");v[i].ft_to=xstrdup("to");}}
  ga_init(&p->sl_sal,sizeof(salitem_T),2);ga_grow(&p->sl_sal,2);p->sl_sal.ga_len=2;salitem_T *sal=p->sl_sal.ga_data;
  for(int i=0;i<2;i++){memset(sal+i,0,sizeof(salitem_T));sal[i].sm_lead=xstrdup("leadoneofrules");sal[i].sm_oneof=sal[i].sm_lead+4;sal[i].sm_rules=sal[i].sm_lead+9;sal[i].sm_to=xstrdup("to");sal[i].sm_lead_w=xcalloc(2,sizeof(int));sal[i].sm_oneof_w=xcalloc(2,sizeof(int));sal[i].sm_to_w=xcalloc(2,sizeof(int));}
  ga_init(&p->sl_comppat,sizeof(char *),2);ga_grow(&p->sl_comppat,2);p->sl_comppat.ga_len=2;((char **)p->sl_comppat.ga_data)[0]=xstrdup("before");((char **)p->sl_comppat.ga_data)[1]=xstrdup("after");
  p->sl_sbyts=xcalloc(1,1);p->sl_sidxs=xcalloc(1,sizeof(idx_T));p->sl_sugbuf=open_spellbuf();p->sl_sugloaded=true;p->sl_sugtime=42;
  p->sl_compstartflags=(uint8_t *)xstrdup("start");p->sl_compallflags=(uint8_t *)xstrdup("all");hash_init(&p->sl_map_hash);hash_add(&p->sl_map_hash,xstrdup("map"));
 }
 native_slang_clear(c);reovim_spell_dictionary_clear(r,h);CHECK("cleared prefix",c->sl_prefixcnt,r->sl_prefixcnt);CHECK("cleared word count",c->sl_wordcount.ht_used,r->sl_wordcount.ht_used);CHECK("cleared syllable",r->sl_syllable==NULL,1);
 // hash_clear_all does not reinitialize map storage; reinitialize before reuse.
 hash_init(&c->sl_map_hash);hash_init(&r->sl_map_hash);
 c->sl_sofo=r->sl_sofo=true;c->sl_sal.ga_len=r->sl_sal.ga_len=1;native_slang_clear(c);reovim_spell_dictionary_clear(r,h);CHECK("null SOFO array",r->sl_sal.ga_len,0);
 native_slang_free(c);reovim_spell_dictionary_free(r,h);return 1;
}
int reovim_spell_dictionary_lifecycle(uint64_t *count){
 const ReovimSpellDictionaryHost *h=&reovim_spell_dictionary_host;
 buf_T *a=native_open_spellbuf(),*b=reovim_spell_dictionary_open(h);
 CHECK("spell buffer",a->b_spell,b->b_spell);CHECK("swap flag",a->b_p_swf,b->b_p_swf);CHECK("memline line count",a->b_ml.ml_line_count,b->b_ml.ml_line_count);
 native_close_spellbuf(a);reovim_spell_dictionary_close(b,h);native_close_spellbuf(NULL);reovim_spell_dictionary_close(NULL,h);
 char *saved=int_wordlist;const char *names[]={"fixture","/private/tmp/reovim-dictionary-absent",""};
 for(size_t i=0;i<3;i++){char ca[MAXPATHL],ra[MAXPATHL];memset(ca,0xa5,sizeof(ca));memcpy(ra,ca,sizeof(ca));int_wordlist=(char *)names[i];native_int_wordlist_spl(ca);reovim_spell_dictionary_wordlist_name(ra,h);BYTES("wordlist format",ca,ra,sizeof(ca));}
 char *longname=xmalloc(5000);memset(longname,'x',4999);longname[4999]=0;int_wordlist=longname;char ca[MAXPATHL],ra[MAXPATHL];native_int_wordlist_spl(ca);reovim_spell_dictionary_wordlist_name(ra,h);BYTES("truncated wordlist",ca,ra,sizeof(ca));xfree(longname);int_wordlist=saved;
 // Exercise global cleanup with isolated live records, restoring editor roots afterwards.
 buf_T *oldbuf=firstbuf;slang_T *oldlang=first_lang;char *oldto=repl_to,*oldfrom=repl_from;
 for(int rust=0;rust<2;rust++){
  buf_T one={0},two={0};one.b_next=&two;firstbuf=&one;
  ga_init(&one.b_s.b_langp,sizeof(langp_T),1);ga_grow(&one.b_s.b_langp,1);one.b_s.b_langp.ga_len=1;
  ga_init(&two.b_s.b_langp,sizeof(langp_T),1);ga_grow(&two.b_s.b_langp,1);two.b_s.b_langp.ga_len=1;
  first_lang=slang_alloc("one");first_lang->sl_next=slang_alloc("two");repl_to=xstrdup("to");repl_from=xstrdup("from");int_wordlist=xstrdup("/private/tmp/reovim-dictionary-absent");
  if(rust)reovim_spell_dictionary_free_all(h);else native_spell_free_all();
  CHECK("global language freed",first_lang==NULL,1);CHECK("replacement freed",repl_to==NULL&&repl_from==NULL,1);CHECK("wordlist freed",int_wordlist==NULL,1);CHECK("buffer language arrays freed",one.b_s.b_langp.ga_len==0&&two.b_s.b_langp.ga_len==0,1);
 }
 firstbuf=oldbuf;first_lang=oldlang;repl_to=oldto;repl_from=oldfrom;int_wordlist=saved;
 // Reload is also exercised against actual loaded dictionaries by the OFF/ON probe.
 return 1;
}

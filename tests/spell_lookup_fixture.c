static const char *last;
const char *reovim_spell_lookup_last(void){return last;}
#define CHECK(n,a,b) do{last=n;if((a)!=(b))return 0;(*count)++;}while(0)
#define BYTES(n,a,b) CHECK(n,memcmp(&(a),&(b),sizeof(a)),0)
int reovim_spell_lookup_fixture(char *input,uint64_t *count){
 const ReovimSpellLookupHost *h=&reovim_spell_lookup_host;
 const size_t len=strlen(input);
 for(size_t offset=0;offset<=len;offset++)for(int cap=0;cap<3;cap++)for(int nullable=0;nullable<2;nullable++){
  int ca=cap-1,ra=ca;hlf_T cat=HLF_COUNT,rat=HLF_COUNT;
  size_t c=native_spell_check(curwin,input+offset,&cat,nullable?NULL:&ca,false),r=reovim_spell_lookup_check(curwin,input+offset,&rat,nullable?NULL:&ra,false,h);
  CHECK("spell check length",c,r);CHECK("spell check attr",cat,rat);CHECK("spell check capcol",ca,ra);
 }
 for(int counted=0;counted<2;counted++){
  hlf_T ca=HLF_COUNT,ra=HLF_COUNT;int cc=-1,rc=-1;
  size_t a=native_spell_check(curwin,input,&ca,&cc,true);size_t b=reovim_spell_lookup_check(curwin,input,&ra,&rc,true,h);CHECK("counted spell length",a,b);CHECK("counted spell attr",ca,ra);CHECK("counted cap",cc,rc);
 }
 for(int language=0;language<curwin->w_s->b_langp.ga_len;language++){
  langp_T *lp=LANGP_ENTRY(curwin->w_s->b_langp,language);if(lp->lp_slang->sl_fidxs==NULL)continue;
  matchinf_T initial={0};initial.mi_lp=lp;initial.mi_word=input;initial.mi_win=curwin;initial.mi_end=spell_to_word_end(input,curwin);initial.mi_fend=initial.mi_end;
  if(*initial.mi_fend!=NUL)MB_PTR_ADV(initial.mi_fend);
  spell_casefold(curwin,input,(int)(initial.mi_fend-input),initial.mi_fword,MAXWLEN+1);initial.mi_fwordlen=(int)strlen(initial.mi_fword);initial.mi_result=initial.mi_result2=SP_BAD;
  for(int mode=0;mode<5;mode++){
   matchinf_T c=initial;
   if(mode==FIND_COMPOUND||mode==FIND_KEEPCOMPOUND){
    // Recursive compound modes require an already-consumed,nonempty first component.
    if(*input==NUL)continue;
    c.mi_compoff=mode==FIND_COMPOUND?utfc_ptr2len(c.mi_fword):utfc_ptr2len(input);
    if(c.mi_compoff==0)continue;
    c.mi_complen=1;c.mi_compflags[0]=lp->lp_slang->sl_compstartflags==NULL?0:lp->lp_slang->sl_compstartflags[0];
   }
   matchinf_T r=c;native_find_word(&c,mode);reovim_spell_lookup_word(&r,mode,h);BYTES("find word state",c,r);
  }
  for(int mode=0;mode<=3;mode+=3){matchinf_T c=initial,r=initial;native_find_prefix(&c,mode);reovim_spell_lookup_prefix(&r,mode,h);BYTES("prefix state",c,r);}
 }
 // Exercise the incremental folding parent separately at readable non-NUL starts.
 for(size_t offset=0;offset<len;offset++){
  matchinf_T c={0},r={0};c.mi_win=r.mi_win=curwin;c.mi_fend=r.mi_fend=input+offset;
  int a=native_fold_more(&c),b=reovim_spell_lookup_more(&r,h);CHECK("fold more length",a,b);BYTES("fold more state",c,r);
 }
 return 1;
}
int reovim_spell_lookup_corrupt(uint64_t *count){
 uint8_t bytes[765]={0};idx_T indices[765]={0};char input[255];memset(input,'a',254);input[254]=0;
 for(int i=0;i<255;i++){int base=3*i;bytes[base]=2;bytes[base+1]=0;bytes[base+2]='a';indices[base+2]=base+3;}
 slang_T language={.sl_fbyts=bytes,.sl_fidxs=indices};langp_T lp={.lp_slang=&language};
 matchinf_T a={.mi_lp=&lp,.mi_word=input,.mi_fend=input+254,.mi_fwordlen=254,.mi_win=curwin,.mi_result=SP_BAD};memcpy(a.mi_fword,input,sizeof(input));matchinf_T b=a;
 emsg_silent++;native_find_word(&a,FIND_FOLDWORD);reovim_spell_lookup_word(&b,FIND_FOLDWORD,&reovim_spell_lookup_host);emsg_silent--;
 BYTES("corrupted tree bounded state",a,b);return 1;
}

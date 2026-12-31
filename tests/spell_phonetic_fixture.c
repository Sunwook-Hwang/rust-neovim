static const char *last;
const char *reovim_spell_phonetic_last(void){return last;}
#define CHECK(n,a,b) do{last=n;if((a)!=(b))goto cleanup;(*count)++;}while(0)
#define BYTES(n,a,b) CHECK(n,memcmp(a,b,sizeof(a)),0)
static int lead_a[]={ 'a',0 },lead_ab[]={ 'a','b',0 },lead_abc[]={ 'a','b','c',0 },lead_b[]={ 'b',0 },lead_bc[]={ 'b','c',0 },lead_c[]={ 'c',0 },lead_upper[]={ 'A',0 },lead_sigma[]={ 0x3c3,0 },lead_cjk[]={ 0x754c,0 },sentinel[]={0};
static int to_x[]={ 'x',0 },to_many[]={ 'x','x','y',0 },to_b[]={ 'b',0 },to_cjk[]={ 0x754c,0 },oneof[]={ 'b','c',0 },empty[]={0};
static int bucket_sigma[]={0x3a3,0x3c3,0x3c3,0x3c3,0};
static int bucket_cjk[]={0x754c,0x754c,0};
int reovim_spell_phonetic_fixture(const char *input,int mode,int flags,const char *control,uint64_t *count){
 int ok=0;win_T *previous=curwin;bool initialized=did_set_spelltab;spelltab_T saved=spelltab;init_spell_chartab();
 synblock_T syn={0};win_T win={.w_s=&syn,.w_p_spell=1};syn.b_p_spl="fixture";curwin=&win;
 slang_T lang={0};const ReovimSpellDictionaryHost *h=&reovim_spell_dictionary_host;
 for(int i=0;i<256;i++)lang.sl_sal_first[i]=-1;
 lang.sl_followup=(flags&1)!=0;lang.sl_collapse=(flags&2)!=0;lang.sl_rem_accents=(flags&4)!=0;
 salitem_T entries[10]={0};int *leads[]={lead_upper,lead_cjk,lead_abc,lead_ab,lead_a,lead_bc,lead_b,lead_c,lead_sigma,sentinel};
 for(int i=0;i<10;i++){entries[i].sm_lead_w=leads[i];entries[i].sm_leadlen=0;while(leads[i][entries[i].sm_leadlen])entries[i].sm_leadlen++;entries[i].sm_to_w=mode==3?NULL:mode==2?empty:mode==1?to_many:to_x;entries[i].sm_rules=(char *)control;}
 // '<' replacements must stop reapplying at a different head character.
 if(mode==4){entries[4].sm_to_w=to_b;entries[6].sm_to_w=to_cjk;entries[1].sm_to_w=NULL;}
 if(mode==5){entries[4].sm_oneof_w=oneof;entries[6].sm_oneof_w=oneof;}
 for(int i=0;i<9;i++){int byte=leads[i][0]&0xff;if(lang.sl_sal_first[byte]<0)lang.sl_sal_first[byte]=i;}
 lang.sl_sal.ga_len=9;lang.sl_sal.ga_data=entries;
 langp_T languages[2]={{.lp_slang=&lang},{.lp_slang=&lang}};syn.b_langp.ga_data=languages;syn.b_langp.ga_len=2;
 char a[512],b[512];memset(a,0xa5,sizeof(a));memcpy(b,a,sizeof(a));native_spell_soundfold_wsal(&lang,input,a);reovim_spell_phonetic_sal(&lang,input,b,h);BYTES("SAL bytes",a,b);
 for(int folded=0;folded<2;folded++){memset(a,0xa5,sizeof(a));memcpy(b,a,sizeof(a));native_spell_soundfold(&lang,(char *)input,folded,a);reovim_spell_phonetic_fold(&lang,(char *)input,folded,b,h);BYTES("SAL fold",a,b);}
 char *ca=native_eval_soundfold(input),*ra=reovim_spell_phonetic_eval(input,h);int eq=strcmp(ca,ra);xfree(ca);xfree(ra);CHECK("SAL eval",eq,0);
 int *buckets[256]={0};buckets[0xa3]=bucket_sigma;buckets[0xc3]=bucket_sigma;buckets[0x4c]=bucket_cjk;lang.sl_sal.ga_data=buckets;lang.sl_sal.ga_len=256;lang.sl_sofo=true;
 for(int i=0;i<256;i++)lang.sl_sal_first[i]=(i>='a'&&i<='z')?'x':(i>='A'&&i<='Z')?'y':0;
 memset(a,0xa5,sizeof(a));memcpy(b,a,sizeof(a));native_spell_soundfold_sofo(&lang,input,a);reovim_spell_phonetic_sofo(&lang,input,b,h);BYTES("SOFO bytes",a,b);
 memset(a,0xa5,sizeof(a));memcpy(b,a,sizeof(a));native_spell_soundfold(&lang,(char *)input,false,a);reovim_spell_phonetic_fold(&lang,(char *)input,false,b,h);BYTES("SOFO fold",a,b);
 ca=native_eval_soundfold(input);ra=reovim_spell_phonetic_eval(input,h);eq=strcmp(ca,ra);xfree(ca);xfree(ra);CHECK("SOFO eval",eq,0);
 for(int gate=0;gate<3;gate++){win.w_p_spell=gate==0?0:1;syn.b_p_spl=gate==1?"":"fixture";lang.sl_sal.ga_len=gate==2?0:256;ca=native_eval_soundfold(input);ra=reovim_spell_phonetic_eval(input,h);eq=strcmp(ca,ra);xfree(ca);xfree(ra);CHECK("eval gates",eq,0);}
 ok=1;
cleanup:curwin=previous;spelltab=saved;did_set_spelltab=initialized;return ok;
}

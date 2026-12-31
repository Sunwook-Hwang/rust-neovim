static const char *last;
const char *reovim_spell_file_read_last(void){return last;}
#define CHECK(n,a,b) do{last=n;if((a)!=(b))return 0;(*checks)++;}while(0)
#define BYTES(n,a,b,z) CHECK(n,memcmp(a,b,z),0)
static int strings(const char *a,const char *b){return a&&b?strcmp(a,b)==0:a==b;}
static int ints(const int *a,const int *b){if(!a||!b)return a==b;do{if(*a!=*b)return 0;}while(*a++&&*b++);return 1;}
static int dictionaries(slang_T *a,slang_T *b,uint64_t *checks){
 BYTES("region",a->sl_regions,b->sl_regions,17);BYTES("REP index",a->sl_rep_first,b->sl_rep_first,sizeof(a->sl_rep_first));BYTES("SAL index",a->sl_sal_first,b->sl_sal_first,sizeof(a->sl_sal_first));
 CHECK("prefix count",a->sl_prefixcnt,b->sl_prefixcnt);for(int i=0;i<a->sl_prefixcnt;i++){CHECK("prefix regex null",a->sl_prefprog[i]==NULL,b->sl_prefprog[i]==NULL);if(a->sl_prefprog[i]){const char *words[]={"","a","ab","x","界","á"};for(int j=0;j<6;j++){regmatch_T c={.regprog=a->sl_prefprog[i]},r={.regprog=b->sl_prefprog[i]};CHECK("prefix regex",vim_regexec(&c,words[j],0),vim_regexec(&r,words[j],0));a->sl_prefprog[i]=c.regprog;b->sl_prefprog[i]=r.regprog;}}}
 CHECK("rep length",a->sl_rep.ga_len,b->sl_rep.ga_len);for(int i=0;i<a->sl_rep.ga_len;i++){fromto_T *c=(fromto_T *)a->sl_rep.ga_data+i,*r=(fromto_T *)b->sl_rep.ga_data+i;CHECK("rep from",strings(c->ft_from,r->ft_from),1);CHECK("rep to",strings(c->ft_to,r->ft_to),1);}
 CHECK("sofo",a->sl_sofo,b->sl_sofo);CHECK("followup",a->sl_followup,b->sl_followup);CHECK("collapse",a->sl_collapse,b->sl_collapse);CHECK("accents",a->sl_rem_accents,b->sl_rem_accents);CHECK("sal length",a->sl_sal.ga_len,b->sl_sal.ga_len);
 if(a->sl_sofo){for(int i=0;i<a->sl_sal.ga_len;i++)CHECK("sofo wide list",ints(((int **)a->sl_sal.ga_data)[i],((int **)b->sl_sal.ga_data)[i]),1);}
 else{for(int i=0;i<a->sl_sal.ga_len;i++){salitem_T *c=(salitem_T *)a->sl_sal.ga_data+i,*r=(salitem_T *)b->sl_sal.ga_data+i;CHECK("sal lead",strings(c->sm_lead,r->sm_lead),1);CHECK("sal leadlen",c->sm_leadlen,r->sm_leadlen);CHECK("sal oneof",strings(c->sm_oneof,r->sm_oneof),1);CHECK("sal rules",strings(c->sm_rules,r->sm_rules),1);CHECK("sal to",strings(c->sm_to,r->sm_to),1);CHECK("sal wide lead",ints(c->sm_lead_w,r->sm_lead_w),1);CHECK("sal wide oneof",ints(c->sm_oneof_w,r->sm_oneof_w),1);CHECK("sal wide to",ints(c->sm_to_w,r->sm_to_w),1);}}
 CHECK("compound max",a->sl_compmax,b->sl_compmax);CHECK("compound min",a->sl_compminlen,b->sl_compminlen);CHECK("compound syl",a->sl_compsylmax,b->sl_compsylmax);CHECK("compound options",a->sl_compoptions,b->sl_compoptions);CHECK("compound rules",strings((char *)a->sl_comprules,(char *)b->sl_comprules),1);CHECK("compound start",strings((char *)a->sl_compstartflags,(char *)b->sl_compstartflags),1);CHECK("compound all",strings((char *)a->sl_compallflags,(char *)b->sl_compallflags),1);CHECK("compound program",a->sl_compprog==NULL,b->sl_compprog==NULL);CHECK("compound patterns",a->sl_comppat.ga_len,b->sl_comppat.ga_len);
 for(int i=0;i<a->sl_comppat.ga_len;i++)CHECK("compound pattern",strings(((char **)a->sl_comppat.ga_data)[i],((char **)b->sl_comppat.ga_data)[i]),1);
 CHECK("word count used",a->sl_wordcount.ht_used,b->sl_wordcount.ht_used);for(size_t i=0;i<=a->sl_wordcount.ht_mask;i++){hashitem_T *c=a->sl_wordcount.ht_array+i;if(!HASHITEM_EMPTY(c)){hashitem_T *r=hash_find(&b->sl_wordcount,c->hi_key);CHECK("word count key",HASHITEM_EMPTY(r),0);CHECK("word count",HI2WC(c)->wc_count,HI2WC(r)->wc_count);}}
 CHECK("map presence",a->sl_has_map,b->sl_has_map);BYTES("map low bytes",a->sl_map_array,b->sl_map_array,sizeof(a->sl_map_array));CHECK("map hash count",a->sl_map_hash.ht_used,b->sl_map_hash.ht_used);
 if(a->sl_has_map)for(size_t i=0;i<=a->sl_map_hash.ht_mask;i++){hashitem_T *c=a->sl_map_hash.ht_array+i;if(!HASHITEM_EMPTY(c)){hashitem_T *r=hash_find(&b->sl_map_hash,c->hi_key);CHECK("map hash key",HASHITEM_EMPTY(r),0);CHECK("map hash head",strcmp(c->hi_key+strlen(c->hi_key)+1,r->hi_key+strlen(r->hi_key)+1),0);}}
 return 1;
}
int reovim_spell_file_read_fixture(int kind,const char *input,size_t length,int option,uint64_t *checks){
 const ReovimSpellFileReadHost *h=&reovim_spell_file_read_host;spelltab_T saved=spelltab;bool did=did_set_spelltab;
 slang_T *c=slang_alloc("fixture"),*r=slang_alloc("fixture");FILE *cf=tmpfile(),*rf=tmpfile();if(!cf||!rf)return -1;fwrite(input,1,length,cf);fwrite(input,1,length,rf);rewind(cf);rewind(rf);int cr=0,rr=0;
 switch(kind){
 case 0:cr=native_spell_check_magic_string(cf);rr=reovim_spell_file_magic(rf,h);break;
 case 1:{int cn=0,rn=0;char *cs=native_read_cnt_string(cf,option,&cn),*rs=reovim_spell_file_counted(rf,option,&rn,h);CHECK("counted size",cn,rn);CHECK("counted null",cs==NULL,rs==NULL);if(cs)BYTES("counted bytes",cs,rs,(size_t)cn+1);xfree(cs);xfree(rs);break;}
 case 2:cr=native_read_region_section(cf,c,(int)length);rr=reovim_spell_file_region(rf,r,(int)length,h);break;
 case 3:{cr=native_read_charflags_section(cf);spelltab_T ct=spelltab;bool cd=did_set_spelltab;spelltab=saved;did_set_spelltab=did;rr=reovim_spell_file_charflags(rf,h);BYTES("chartab",&ct,&spelltab,sizeof(ct));CHECK("chartab initialized",cd,did_set_spelltab);break;}
 case 4:cr=native_read_prefcond_section(cf,c);rr=reovim_spell_file_prefcond(rf,r,h);break;
 case 5:cr=native_read_rep_section(cf,&c->sl_rep,c->sl_rep_first);rr=reovim_spell_file_rep(rf,&r->sl_rep,r->sl_rep_first,h);break;
 case 6:cr=native_read_sal_section(cf,c);rr=reovim_spell_file_sal(rf,r,h);break;
 case 7:cr=native_read_words_section(cf,c,(int)length);rr=reovim_spell_file_words(rf,r,(int)length,h);break;
 case 8:cr=native_read_sofo_section(cf,c);rr=reovim_spell_file_sofo(rf,r,h);break;
 case 9:cr=native_read_compound(cf,c,(int)length);rr=reovim_spell_file_compound(rf,r,(int)length,h);break;
 case 10:{c->sl_sofo=r->sl_sofo=true;cr=native_set_sofo(c,input,input+option);rr=reovim_spell_file_set_sofo(r,input,input+option,h);break;}
 case 11:{int *a=native_mb_str2wide(input),*b=reovim_spell_file_wide(input,h);CHECK("wide conversion",ints(a,b),1);xfree(a);xfree(b);break;}
 case 12:native_set_map_str(c,input);reovim_spell_file_map(r,input,h);break;
 case 13:{int cn=-1,rn=-1;cr=native_spell_read_tree(cf,&c->sl_fbyts,&cn,&c->sl_fidxs,option!=0,option);rr=reovim_spell_file_tree(rf,&r->sl_fbyts,&rn,&r->sl_fidxs,option!=0,option,h);CHECK("tree length",cn,rn);CHECK("tree byte null",c->sl_fbyts==NULL,r->sl_fbyts==NULL);if(c->sl_fbyts){BYTES("tree bytes",c->sl_fbyts,r->sl_fbyts,(size_t)cn);BYTES("tree indexes",c->sl_fidxs,r->sl_fidxs,(size_t)cn*sizeof(int));}break;}
 case 14:{uint8_t cb[1024]={0},rb[1024]={0};int ci[1024]={0},ri[1024]={0};cr=native_read_tree_node(cf,cb,ci,1024,0,false,0,option);rr=reovim_spell_file_node(rf,rb,ri,1024,0,false,0,option,h);BYTES("node bytes",cb,rb,1024);BYTES("node indexes",ci,ri,sizeof(ci));break;}
 case 16:fclose(cf);fclose(rf);cf=fopen("/dev/null","w");rf=fopen("/dev/null","w");if(!cf||!rf)return -1;cr=native_spell_check_magic_string(cf);rr=reovim_spell_file_magic(rf,h);break;
 case 15:{spelltab_T a=saved,b=saved;bool before=did_set_spelltab;if(length){a.st_isw[(uint8_t)input[0]]=!a.st_isw[(uint8_t)input[0]];b=a;}cr=native_set_spell_finish(&a);spelltab_T ct=spelltab;bool cd=did_set_spelltab;spelltab=saved;did_set_spelltab=before;rr=reovim_spell_file_finish(&b,h);BYTES("finish table",&ct,&spelltab,sizeof(ct));CHECK("finish initialized",cd,did_set_spelltab);break;}
 }
 CHECK("reader return",cr,rr);CHECK("stream consumed",ftell(cf),ftell(rf));CHECK("stream EOF",feof(cf)!=0,feof(rf)!=0);if(!dictionaries(c,r,checks))return 0;
 spelltab=saved;did_set_spelltab=did;fclose(cf);fclose(rf);slang_free(c);slang_free(r);return 1;
}
int reovim_spell_file_read_default(uint64_t *checks){CHECK("language load direct",reovim_spell_file_load_direct!=NULL,1);return 1;}

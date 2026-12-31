static uint64_t seed=8165798977ULL,checks;
static uint64_t random_bits(void) {seed^=seed<<13;seed^=seed>>7;seed^=seed<<17;return seed;}
#define CHECK(x) do {checks++;if(!(x)){fprintf(stderr,"Unicode text mismatch line %d comparison %llu\n",__LINE__,(unsigned long long)checks);abort();}}while(0)
#define EQ(fn,...) CHECK(fn(__VA_ARGS__)==bridge_##fn(__VA_ARGS__))
static void string_test(char *s,int n) {
 for(int bound=-1;bound<=n;bound++)EQ(vim_strnsize,s,bound);
 const char *escapes[]={"", "abc\\$' ", "한글", "\200\377", "\302\200\303\277", "\\"};
 for(size_t i=0;i<ARRAY_SIZE(escapes);i++)for(int mode=0;mode<2;mode++)for(int c=1;c<256;c+=51){char *a=vim_strsave_escaped_ext(s,escapes[i],c,mode),*b=bridge_vim_strsave_escaped_ext(s,escapes[i],c,mode);CHECK(!strcmp(a,b));free(a);free(b);}
 EQ(utf_valid_string,s,NULL);EQ(mb_charlen,s);EQ(enc_skip,s);
 const char *a=s,*b=s;size_t la=n,lb=n;CHECK(utf_safe_read_char_adv(&a,&la)==bridge_utf_safe_read_char_adv(&b,&lb));CHECK(a==b&&la==lb);
 for(int limit=-1;limit<=n;limit++)EQ(mb_charlen_len,s,limit);
 for(int limit=0;limit<=n;limit++) {
  EQ(utf_valid_string,s,s+limit);
  size_t ca=5,cb=5,ua=3,ub=3;mb_utflen(s,limit,&ca,&ua);bridge_mb_utflen(s,limit,&cb,&ub);CHECK(ca==cb&&ua==ub);
  for(size_t index=0;index<(size_t)limit+3;index++){EQ(mb_utf_index_to_bytes,s,limit,index,false);EQ(mb_utf_index_to_bytes,s,limit,index,true);}
 }
 for(int i=0;i<n;i++)for(int size=1;size<=n-i;size++) {
  CharBoundsOff a=utf_cp_bounds_len(s,s+i,size),b=bridge_utf_cp_bounds_len(s,s+i,size);CHECK(a.begin_off==b.begin_off&&a.end_off==b.end_off);
 }
 a=s;b=s;CHECK(mb_cptr2char_adv(&a)==bridge_mb_cptr2char_adv(&b));CHECK(a==b);
 a=s;b=s;CHECK(mb_ptr2char_adv(&a)==bridge_mb_ptr2char_adv(&b));CHECK(a==b);
 char da[256]={0},db[256]={0},*pa=da,*pb=db;a=s;b=s;mb_copy_char(&a,&pa);bridge_mb_copy_char(&b,&pb);CHECK(a==b&&pa-da==pb-db&&!memcmp(da,db,256));
 strcpy(da,s);strcpy(db,s);remove_bom(da);bridge_remove_bom(db);CHECK(!strcmp(da,db));
 a=s;b=s;const char *ra=mb_unescape(&a),*rb=bridge_mb_unescape(&b);CHECK(a==b&&(!ra==!rb));if(ra)CHECK(!strcmp(ra,rb));
 char *p=reverse_text(s),*q=bridge_reverse_text(s);CHECK(!strcmp(p,q));free(p);free(q);
 p=vim_strsave_escape_ks(s);q=bridge_vim_strsave_escape_ks(s);CHECK(!strcmp(p,q));free(p);free(q);
 strcpy(da,s);strcpy(db,s);vim_unescape_ks(da);bridge_vim_unescape_ks(db);CHECK(!strcmp(da,db));
 for(int c=-1;c<512;c+=17)EQ(vim_strchr,s,c);
}
int main(void) {
 for(int mode=0;mode<8;mode++) {
  chartab_initialized=mode&1;dy_flags=(mode&2)?kOptDyFlagUhex:0;buf.format=(mode&4)?EOL_MAC:0;
  for(int i=0;i<256;i++)g_chartab[i]=(uint8_t)((random_bits()&0x10)|(random_bits()%8));
  for(int c=-256;c<1024;c++){
   char a[16]={0},b[16]={0};if(c>=0&&c<=255){transchar_nonprint(&buf,a,c);bridge_transchar_nonprint(&buf,b,c);CHECK(!strcmp(a,b));}
   strcpy(a,transchar_buf(&buf,c));strcpy(b,bridge_transchar_buf(&buf,c));CHECK(!strcmp(a,b));
  }
 }
 for(int c=-100;c<0x110000;c++){EQ(utf_char2len,c);EQ(utf_fold,c);EQ(utf_allow_break_before,c);EQ(utf_allow_break_after,c);EQ(utf_allow_break,c,c);char a[24]={0},b[24]={0};char *p=add_char2buf(c,a),*q=bridge_add_char2buf(c,b);CHECK(p-a==q-b&&!memcmp(a,b,24));}
 const char *enc[]={"","utf-8","ucs-2","ucs-2le","ucs-4","utf-16le","utf-32","8bit-latin1","2byte-cp932"};
 for(size_t i=0;i<ARRAY_SIZE(enc);i++)for(int mode=0;mode<4;mode++){buf.b_p_bomb=mode&1;buf.b_p_bin=mode&2;buf.b_p_fenc=(char *)enc[i];EQ(bomb_size);}
 const char *cases[]={"", "0123456789abcdef", "0123456789abcdef한글🙂é", "0123456789abcdef\xe2\x82", "0123456789abcdef\xc0\x80", "0123456789abcdef\xf8\x88\x80\x80\x80","한글🙂é","👨‍👩‍👧‍👦","لا","لآ","\xef\xbb\xbf" "a\xef\xbb\xbf","\xc3\x83","\xed\xa0\x80","\xc0\x80","\x80\xfeX","\xf8\x88\x80\x80\x80","2byte-utf-8","8bit-utf-8"};
 for(int mode=0;mode<4;mode++)for(size_t i=0;i<ARRAY_SIZE(cases);i++){p_arshape=mode&1;p_tbidi=mode&2;char s[128]={0};strcpy(s,cases[i]);string_test(s,(int)strlen(s));}
 for(int i=0;i<5000;i++) {
  p_arshape=i&1;p_tbidi=i&2;
  char a[128]={0},b[128]={0};int n=random_bits()%24,m=random_bits()%24;
  for(int j=0;j<n;j++)a[j]=(char)(1+random_bits()%255);for(int j=0;j<m;j++)b[j]=(char)(1+random_bits()%255);
  string_test(a,n);for(int na=0;na<=n;na++)for(int nb=0;nb<=m;nb++)EQ(utf_strnicmp,a,b,na,nb);
 }
 size_t page=sysconf(_SC_PAGESIZE);char *map=mmap(NULL,page*2,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANON,-1,0);assert(map!=MAP_FAILED);assert(!mprotect(map+page,page,PROT_NONE));
 for(size_t n=1;n<16;n++){char *p=map+page-n;memset(p,0x80,n);EQ(utf_valid_string,p,p+n);const char *a=p,*b=p;size_t na=n,nb=n;CHECK(utf_safe_read_char_adv(&a,&na)==bridge_utf_safe_read_char_adv(&b,&nb));CHECK(a==b&&na==nb);p[n-1]=0;EQ(mb_charlen,p);}
 // Packed ASCII loads must remain inside the declared region at a protected page.
 for(size_t n=1;n<=128;n++) {
  char *p=map+page-n;memset(p,'a',n);
  size_t ca=0,cb=0,ua=0,ub=0;
  mb_utflen(p,n,&ca,&ua);bridge_mb_utflen(p,n,&cb,&ub);CHECK(ca==cb&&ua==ub);
  for(size_t idx=0;idx<=n+1;idx++) { EQ(mb_utf_index_to_bytes,p,n,idx,false);EQ(mb_utf_index_to_bytes,p,n,idx,true); }
 }
 munmap(map,page*2);printf("Unicode text production bridges: %llu comparisons passed\n",(unsigned long long)checks);
}

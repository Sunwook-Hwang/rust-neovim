static uint64_t rng=0xa8194b5347692ULL, checks;
static uint64_t random_bits(void) { rng^=rng<<13; rng^=rng>>7; rng^=rng<<17; return rng; }
#define CHECK(x) do { checks++; if (!(x)) { fprintf(stderr,"failed line %d iteration %llu\n",__LINE__,(unsigned long long)checks); abort(); } } while(0)
#define OFFSET(fn,...) CHECK(fn(__VA_ARGS__)==bridge_##fn(__VA_ARGS__))
#define MUTATE(fn,...) do { memcpy(a,s,sizeof(a));memcpy(b,s,sizeof(b));fn(a,__VA_ARGS__);bridge_##fn(b,__VA_ARGS__);CHECK(!memcmp(a,b,sizeof(a))); } while(0)
static void test_strings(char *s,size_t n) {
 char a[128],b[128],t[128];memset(t,'Q',sizeof(t));t[127]=0;
 OFFSET(skipwhite,s); OFFSET(skipwhite_len,s,n); OFFSET(skipdigits,s);OFFSET(skipbin,s);
 OFFSET(skiphex,s); OFFSET(skiptodigit,s); OFFSET(skiptobin,s); OFFSET(skiptohex,s);
 OFFSET(skiptowhite,s);OFFSET(skiptowhite_esc,s); OFFSET(vim_isblankline,s);
 OFFSET(hexhex2nr,s); OFFSET(has_non_ascii,s); OFFSET(has_non_ascii_len,s,n);
 OFFSET(vim_strnicmp_asc,s,t,n);
 memcpy(a,s,128);memcpy(b,s,128);vim_strup(a);bridge_vim_strup(b);CHECK(!memcmp(a,b,128));
 MUTATE(vim_strncpy_up,t,n); MUTATE(vim_memcpy_up,t,n); MUTATE(vim_strcpy_up,t);
 memcpy(a,s,128);memcpy(b,s,128);del_trailing_spaces(a);bridge_del_trailing_spaces(b);CHECK(!memcmp(a,b,128));
 memcpy(a,s,128);memcpy(b,s,128);backslash_halve(a);bridge_backslash_halve(b);CHECK(!memcmp(a,b,strlen(a)+1));
 char *p=backslash_halve_save(s),*q=bridge_backslash_halve_save(s);CHECK(!strcmp(p,q));free(p);free(q);
 memcpy(a,s,128);memcpy(b,s,128);rl_mirror_ascii(a,a+n);bridge_rl_mirror_ascii(b,b+n);CHECK(!memcmp(a,b,128));
 for(int c=0;c<256;c+=17) {
  if(xstrchrnul(s,(char)c)!=bridge_xstrchrnul(s,(char)c)){fprintf(stderr,"find c=%d C=%td R=%td first=%d\n",c,xstrchrnul(s,(char)c)-s,bridge_xstrchrnul(s,(char)c)-s,(unsigned char)*s);} OFFSET(xstrchrnul,s,(char)c);
  OFFSET(xmemscan,s,(char)c,n);
  OFFSET(memcnt,s,(char)c,n);
  MUTATE(memchrsub,(char)c,(char)0,n);
  if(c) { OFFSET(strcnt,s,(char)c);MUTATE(strchrsub,(char)c,(char)0); }
 }
 memcpy(a,s,128);memcpy(b,s,128);CHECK(xstpncpy(a,t,n)-a==bridge_xstpncpy(b,t,n)-b);CHECK(!memcmp(a,b,128));
 memcpy(a,s,128);memcpy(b,s,128);CHECK(xstrlcpy(a,t,n)==bridge_xstrlcpy(b,t,n));CHECK(!memcmp(a,b,128));
 // Source inside destination is explicitly supported by xstrlcat.
 for(int offset=0;offset<2;offset++) {
  memcpy(a,s,128);memcpy(b,s,128);CHECK(xstrlcat(a,a+offset,128)==bridge_xstrlcat(b,b+offset,128));CHECK(!memcmp(a,b,128));
 }
 p=vim_strnsave_unquoted(s,n);q=bridge_vim_strnsave_unquoted(s,n);
 // Quoting can retain embedded NUL: compare bounded output capacity, not strlen alone.
 size_t len=0;bool quoted=false;
 for(size_t i=0;i<n;i++){ if(s[i]=='"')quoted=!quoted;else{if(s[i]=='\\'&&quoted&&i+1<n&&(s[i+1]=='\\'||s[i+1]=='"'))i++;len++;}}
 CHECK(!memcmp(p,q,len+1));free(p);free(q);
}
static void test_numbers(const char *s,int bound) {
 const int flags[]={0,1,2,4,8,15,16,31,128,129,130,132,136,138,144,148};
 for(size_t i=0;i<sizeof(flags)/sizeof(*flags);i++) for(int strict=0;strict<2;strict++) for(int outputs=0;outputs<4;outputs++) {
  int pa=999,pb=999,la=999,lb=999;int64_t a=123,b=123;uint64_t ua=456,ub=456;bool oa=false,ob=false;
  vim_str2nr(s,&pa,&la,flags[i],outputs&1?&a:NULL,outputs&2?&ua:NULL,bound,strict,&oa);
  bridge_vim_str2nr(s,&pb,&lb,flags[i],outputs&1?&b:NULL,outputs&2?&ub:NULL,bound,strict,&ob);
  if(!(pa==pb&&la==lb&&a==b&&ua==ub&&oa==ob)) fprintf(stderr,"numeric %s flag=%d bound=%d strict=%d outputs=%d: %d/%d %d/%d %lld/%lld %llu/%llu\n",s,flags[i],bound,strict,outputs,pa,pb,la,lb,(long long)a,(long long)b,(unsigned long long)ua,(unsigned long long)ub);
  CHECK(pa==pb&&la==lb&&a==b&&ua==ub&&oa==ob);
 }
}
int main(void) {
 for(int c=-256;c<2048;c++) { OFFSET(hex2nr,c);OFFSET(nr2hex,(unsigned)c);g_chartab[(unsigned)c&255]=(unsigned char)random_bits();OFFSET(vim_isIDc,c);OFFSET(vim_isfilec,c);OFFSET(vim_is_fname_char,c);char a[16],b[16];memset(a,0xa5,16);memset(b,0xa5,16);CHECK(transchar_hex(a,c)==bridge_transchar_hex(b,c));CHECK(!memcmp(a,b,16)); }
 for(int k=0;k<100000;k++) {
  uint64_t bits=random_bits();double d;memcpy(&d,&bits,8);OFFSET(xfpclassify,d);OFFSET(xisinf,d);OFFSET(xisnan,d);OFFSET(xctz,bits);OFFSET(xpopcount,bits);OFFSET(trim_to_int,(int64_t)bits);
  int a=(int)(bits%INT_MAX),b=a,digit=k%10;CHECK(vim_append_digit_int(&a,digit)==bridge_vim_append_digit_int(&b,digit));CHECK(a==b);
 }
 for(int sign=0;sign<2;sign++)for(int space=0;space<2;space++)for(int positive=0;positive<2;positive++)for(int c=0;c<128;c++)CHECK(!strcmp(infinity_str(positive,c,sign,space),bridge_infinity_str(positive,c,sign,space)));
 for(int a=0;a<128;a++)for(int b=0;b<128;b++) {char s[4]={(char)a,(char)b,0,0};OFFSET(format_typeof,s);}
 char s[128];memset(s,0,sizeof(s));
 for(int i=0;i<10000;i++) {
  memset(s,0,sizeof(s));size_t n=random_bits()%60;
  for(size_t j=0;j<n;j++)s[j]=(char)random_bits();s[n]=0;
  test_strings(s,n);
  const char *a=s,*b=s;unsigned ua,ub;
  for(int err=0;err<2;err++){a=s;b=s;errors=0;int ra=get_unsigned_int(s,&a,&ua,err),ea=errors;errors=0;int rb=bridge_get_unsigned_int(s,&b,&ub,err);CHECK(ra==rb&&a==b&&ua==ub&&ea==errors);}
 }
 const char *numbers[]={"","-","0","09","0128","0x","0xF","-0o177","0b101'101","123'","-9223372036854775809","18446744073709551615","18446744073709551616","99999999999999999999999999999999999999999999999999999999999","0XAB'CD","15a","12\xff","0\xff","0o7'8"};
 for(size_t i=0;i<sizeof(numbers)/sizeof(*numbers);i++)for(int n=0;n<=(int)strlen(numbers[i])+1;n++)test_numbers(numbers[i],n);
 for(int i=0;i<10000;i++){memset(s,0,sizeof(s));int n=random_bits()%60;const char alphabet[]="-0123456789abcdefABCDEFboxO'!";for(int j=0;j<n;j++)s[j]=alphabet[random_bits()%(sizeof(alphabet)-1)];test_numbers(s,(int)(random_bits()%(n+1)));}
 // A bounded byte search at a protected page detects any Rust speculative overread.
 size_t page=(size_t)sysconf(_SC_PAGESIZE);char *map=mmap(NULL,page*2,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANON,-1,0);assert(map!=MAP_FAILED);assert(!mprotect(map+page,page,PROT_NONE));
 for(size_t n=1;n<64;n++){char *p=map+page-n;memset(p,'a',n);OFFSET(xmemscan,p,'b',n);OFFSET(has_non_ascii_len,p,n);OFFSET(memcnt,p,'a',n);p[n-1]=0;char dst[128];CHECK(xstpncpy(dst,p,64)-dst==bridge_xstpncpy(dst,p,64)-dst);OFFSET(xstrchrnul,p,'z');OFFSET(skipdigits,p);OFFSET(has_non_ascii,p);}
 munmap(map,page*2);printf("Text/math production bridges: %llu comparisons passed\n",(unsigned long long)checks);
}

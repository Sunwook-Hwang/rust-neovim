static uint64_t seed=91236875,checks;
static uint64_t random_bits(void) {seed^=seed<<13;seed^=seed>>7;seed^=seed<<17;return seed;}
#define CHECK(x) do {checks++;if(!(x)){fprintf(stderr,"range parser mismatch line %d comparison %llu\n",__LINE__,(unsigned long long)checks);abort();}}while(0)
static void test(const char *s) {
 int a=99,b=99;CHECK(skip_range(s,&a)==bridge_skip_range(s,&b));CHECK(a==b);
 CHECK(skip_range(s,NULL)==bridge_skip_range(s,NULL));
 CHECK(skip_colon_white(s,true)==bridge_skip_colon_white(s,true));CHECK(skip_colon_white(s,false)==bridge_skip_colon_white(s,false));
}
int main(void) {
 const char *cases[]={"","'","'a","/","/abc/","?a\\?b?", "\\?", "\\&", "\\x", ": : 123", "123: *  let", "*\tcall", "123,/ab\\/cd/;?x?let", "::\t\t", "\t ", "'\xff", "'/:let", "1,2s/x/", "let g:x=1", "\xff"};
 for(size_t i=0;i<sizeof(cases)/sizeof(*cases);i++)test(cases[i]);
 for(int c=0;c<256;c++){char s[8]={c,':','\t','*','l',0,0,0};test(s);}
 const char alphabet[]=" \t0123456789.$%'/?-+,;\\*:letabc\n\xff";
 for(int i=0;i<200000;i++){char s[64]={0};size_t n=random_bits()%60;for(size_t j=0;j<n;j++)s[j]=alphabet[random_bits()%(sizeof(alphabet)-1)];test(s);}
 size_t page=sysconf(_SC_PAGESIZE);char *p=mmap(NULL,2*page,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANON,-1,0);assert(p!=MAP_FAILED);assert(!mprotect(p+page,page,PROT_NONE));
 for(int c=0;c<256;c++){p[page-2]=c;p[page-1]=0;test(p+page-2);}test(p+page-1);munmap(p,2*page);
 printf("Ex range production bridge: %llu comparisons passed\n",(unsigned long long)checks);
}

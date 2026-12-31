static size_t checks;
static uint32_t seed=712391;
static uint32_t rng(void) {seed=seed*1664525u+1013904223u;return seed;}
static void eq(int c,int r,const char *what,int code) {
 if(c!=r){fprintf(stderr,"%s code=%x C=%d Rust=%d\n",what,code,c,r);exit(1);}checks++;
}
static void widths(const char *p,int size,ReovimWidthOptions *o) {
 eq(utf_ptr2cells(p),reovim_unicode_ptr2cells(p,o,reovim_unicode_property),"pointer width",(uint8_t)*p);
 for(int n=-1;n<=size;n++)eq(utf_ptr2cells_len(p,n),reovim_unicode_ptr2cells_len(p,n,o,reovim_unicode_property),"bounded width",(uint8_t)*p);
 eq((int)mb_string2cells(p),(int)reovim_string_cells(p,0,false,o,reovim_unicode_property,
     utf8proc_grapheme_break_stateful,p_arshape && !p_tbidi),"string width",(uint8_t)*p);
 for(int n=0;n<=size;n++)eq((int)mb_string2cells_len(p,n),(int)reovim_string_cells(p,n,true,o,
     reovim_unicode_property,utf8proc_grapheme_break_stateful,p_arshape && !p_tbidi),"bounded string",n);
 eq(utf_ambiguous_width(p),reovim_utf_ambiguous(p,reovim_unicode_property),"ambiguous",(uint8_t)*p);
}
int main(void) {
 uint64_t keywords[4];for(int i=0;i<4;i++)keywords[i]=((uint64_t)rng()<<32)|rng();
 cw_interval_T custom[]={{128,200,1},{1000,2000,2},{0x1f000,0x1faff,1},{0x20000,0x2ffff,2}};
 for(int mode=0;mode<8;mode++) {
  p_arshape=!(mode&1);p_tbidi=!!(mode&2);
  p_emoji=mode&1;p_ambw=mode&2?"double":"single";
  cw_table=mode&4?custom:NULL;cw_table_size=cw_table?ARRAY_SIZE(custom):0;
  for(int i=0;i<256;i++)g_chartab[i]=(uint8_t)((rng()&0x10)|(rng()%8));
  ReovimWidthOptions o={g_chartab,cw_table,cw_table_size,*p_ambw=='d',p_emoji};
  for(int c=0;c<=0x10ffff;c++) {
   eq(utf_printable(c),reovim_utf_printable(c),"printable",c);
   eq(vim_isprintc(c),reovim_isprint(c,g_chartab),"isprint",c);
   eq(vim_isprintc(c),bridge_isprint(c),"print router",c);
   eq(cw_value(c),reovim_cw_value(c,cw_table,cw_table_size),"custom width",c);
   eq(utf_char2cells(c),reovim_utf_char2cells(c,&o,reovim_unicode_property),"char width",c);
   eq(utf_class_tab(c,keywords),reovim_utf_class(c,keywords,reovim_unicode_property),"class",c);
   eq(vim_iswordc_tab(c,keywords),reovim_isword(c,keywords,reovim_unicode_property),"keyword",c);
   char a[16]={0},b[16]={0};int len=utf_char2bytes(c,a);
   eq(len,reovim_utf_char2bytes(c,b),"encoded length",c);
   if(memcmp(a,b,16)){fprintf(stderr,"encoding mismatch %x\n",c);return 1;}checks++;
   memcpy(a+len,"\xef\xb8\x8f",3);
   eq(mb_get_class_tab(a,keywords),reovim_mb_class(a,keywords,reovim_unicode_property),"pointer class",c);
   eq(mb_get_class_tab(a,keywords),bridge_mb_class(a,keywords),"class router",c);
   if((c&31)==0)widths(a,len+3,&o);
  }
  const char *strings[]={"á̈̂", "👨‍👩‍👧‍👦", "🇰🇷🇺🇸", "لا", "لأ", "لآ", "لإ", "한글é🙂©️", "\xd8\x80\xe2\x80\x8d\xf0\x9f\x91\xa9"};
  for(size_t i=0;i<ARRAY_SIZE(strings);i++)widths(strings[i],(int)strlen(strings[i]),&o);
  for(int t=0;t<20000;t++) {
   char p[16]={0};for(int i=0;i<12;i++)p[i]=(char)(rng()>>24);
   widths(p,12,&o);
   eq(mb_get_class_tab(p,keywords),reovim_mb_class(p,keywords,reovim_unicode_property),"malformed class",t);
  }
 }
 int legacy[]={-1,INT32_MIN,0x1fffff,0x200000,0x3ffffff,0x4000000,INT32_MAX};
 for(size_t i=0;i<ARRAY_SIZE(legacy);i++) {
  char a[8]={0},b[8]={0};eq(utf_char2bytes(legacy[i],a),reovim_utf_char2bytes(legacy[i],b),"legacy encoding",legacy[i]);
  if(memcmp(a,b,8)){fprintf(stderr,"legacy bytes mismatch\n");return 1;}
 }
 printf("%zu C/Rust Unicode comparisons passed (printability, keywords/classes, custom widths, encoding, selectors)\n",checks);
}

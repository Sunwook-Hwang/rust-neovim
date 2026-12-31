#include <sys/mman.h>
#include <unistd.h>
static uint32_t seed=123456789;
static size_t checks;
static uint32_t random32(void) { seed=seed*1664525u+1013904223u; return seed; }
static void equal(int c,int rust,const char *name) {
 if(c!=rust) { fprintf(stderr,"%s mismatch case=%zu C=%d Rust=%d\n",name,checks,c,rust); exit(1); }
 checks++;
}
static void attrs_equal(HlAttrs c,HlAttrs rust,const char *name) {
 if(memcmp(&c,&rust,sizeof c)) { fprintf(stderr,"%s mismatch case=%zu\n",name,checks); exit(1); }
 checks++;
}
static int color(void) { return random32()%5 == 0 ? -1 : (int)(random32()&0xffffff); }
static HlAttrs attrs(void) {
 return (HlAttrs){.rgb_ae_attr=(int32_t)(random32()&0x3ffff),.cterm_ae_attr=(int32_t)(random32()&0x3ffff),
 .rgb_fg_color=color(),.rgb_bg_color=color(),.rgb_sp_color=color(),
 .cterm_fg_color=(int16_t)(random32()%257),.cterm_bg_color=(int16_t)(random32()%257),
 .hl_blend=(int32_t)(random32()%102)-1,.url=(int32_t)(random32()%8)-1};
}
static void screen(const char *p,int len,bool bounded) {
 int c_first,r_first;
 stored_len=0; stored_hash=0;
 schar_T c=bounded ? utfc_ptrlen2schar(p,len,&c_first) : utfc_ptr2schar(p,&c_first);
 uint64_t hash=stored_hash; size_t bytes=stored_len;
 stored_len=0; stored_hash=0;
 schar_T rust=bounded ? reovim_utfc_ptrlen2schar(p,len,&r_first,utf_iscomposing_first,utf_iscomposing,schar_from_buf)
 : reovim_utfc_ptr2schar(p,&r_first,utf_iscomposing_first,utf_iscomposing,schar_from_buf);
 equal((int)c,(int)rust,"screen char"); equal(c_first,r_first,"first code");
 if(hash!=stored_hash || bytes!=stored_len) { fprintf(stderr,"glyph store mismatch\n");exit(1); }
 checks++;
 stored_len=0; stored_hash=0;
 schar_T bridge=bounded ? bridge_utfc_ptrlen2schar(p,len,&r_first) : bridge_utfc_ptr2schar(p,&r_first);
 equal((int)c,(int)bridge,"C ASCII router"); equal(c_first,r_first,"router first code");
 if(hash!=stored_hash || bytes!=stored_len) { fprintf(stderr,"router glyph mismatch\n");exit(1); }
 checks++;
 if (!bounded) {
  int c_len=utfc_ptr2len(p), r_len;
  stored_len=0; stored_hash=0;
  schar_T fused=reovim_utfc_decode(p,&r_len,&r_first,utf_iscomposing_first,utf_iscomposing,schar_from_buf);
  equal(c_len,r_len,"fused cluster length"); equal((int)c,(int)fused,"fused glyph"); equal(c_first,r_first,"fused first code");
  if(hash!=stored_hash || bytes!=stored_len) { fprintf(stderr,"fused glyph mismatch\n");exit(1); }
  stored_len=0; stored_hash=0;
  fused=bridge_utfc_decode(p,&r_len,&r_first);
  equal(c_len,r_len,"fused router length"); equal((int)c,(int)fused,"fused router glyph"); equal(c_first,r_first,"fused router first");
  if(hash!=stored_hash || bytes!=stored_len) { fprintf(stderr,"fused router glyph mismatch\n");exit(1); }
 }
}
static void line(char *p,int start,int limit,bool wrap,bool tabs,int width,int off1,int off2,OptInt ts,const int32_t *vts) {
 buf_T buf={.b_p_ts=ts,.b_p_vts_array=vts};
 win_T win={.w_buffer=&buf,.w_p_wrap=wrap,.w_view_width=width,.off1=off1,.off2=off2};
 CharsizeArg args={.win=&win,.line=p,.use_tabstop=tabs};
 bool wrapping=wrap && width!=0;
 int width1=wrapping ? width-off1 : 0;
 ReovimLineOptions opts={.use_tabstop=tabs,.wrap=wrapping,.width1=width1,.width2=wrapping?width1+off2:0,.tabstop=ts,.vartabs=vts,.chartab=g_chartab};
 equal(linesize_fast(&args,start,limit),reovim_linesize_fast(p,start,limit,&opts,width_from_code,utf_iscomposing,no_emoji),"line width");
}
static void widths(const char *p, int max) {
 for (int emoji=0;emoji<2;emoji++) {
  p_emoji=emoji;
  equal(c_utf_ptr2cells(p),reovim_utf_ptr2cells(p,emoji,char2cells,utf_char2cells,emoji_like),"UTF width");
  for (int size=-1;size<=max;size++)
   equal(c_utf_ptr2cells_len(p,size),reovim_utf_ptr2cells_len(p,size,emoji,char2cells,utf_char2cells,emoji_like),"bounded UTF width");
 }
}
int main(void) {
 for (int c=0;c<=0x10ffff;c++) {
  char bytes[16]={0}; int len=utf8proc_encode_char(c,(uint8_t *)bytes);
  if (len<0) continue;
  memcpy(bytes+len,"\xef\xb8\x8f",3);
  widths(bytes,len+3);
 }
 for (int t=0;t<100000;t++) {
  char bytes[16]={0}; for(int i=0;i<12;i++) bytes[i]=(char)random32();
  widths(bytes,12);
 }
 widths("\xfc\x80\x80\x80\x80\x80",6);
 widths("\xc0\x80",2);
 _Static_assert(sizeof(HlAttrs)==32,"HlAttrs ABI");
 for(size_t t=0;t<200000;t++) {
  HlAttrs low=attrs(), high=attrs(), result;
  reovim_hl_combine(&low,&high,&result); attrs_equal(c_combine(low,high),result,"combine");
  normal_fg=color(); normal_bg=color(); normal_sp=color(); p_bg=t%2 ? "dark" : "light";
  HlAttrs b=get_colors_force(low), f=get_colors_force(high), rb=low,rf=high;
  reovim_hl_force_colors(&rb,normal_fg,normal_bg,normal_sp,*p_bg=='d');
  reovim_hl_force_colors(&rf,normal_fg,normal_bg,normal_sp,*p_bg=='d');
  attrs_equal(b,rb,"back defaults/inverse"); attrs_equal(f,rf,"front defaults/inverse");
  f.hl_blend=rf.hl_blend=(int)(random32()%101);
  for(int through=0;through<2;through++) {
   reovim_hl_blend(&low,&high,&rb,&rf,through,&result);
   attrs_equal(c_blend(low,high,b,f,through),result,"blend/transparency");
  }
  int ratio=(int)(random32()%101), rgb1=color(),rgb2=color();
  equal(rgb_blend(ratio,rgb1,rgb2),reovim_rgb_blend(ratio,rgb1,rgb2),"rgb blend");
  equal(hl_rgb2cterm_color(rgb1),reovim_rgb2cterm(rgb1),"rgb to terminal");
  equal(hl_cterm2rgb_color((int)(t%300)),reovim_cterm2rgb((int)(t%300)),"terminal to rgb");
  equal(cterm_blend(ratio,(int16_t)(t%256),(int16_t)((t*7)%256)),reovim_cterm_blend(ratio,(int16_t)(t%256),(int16_t)((t*7)%256)),"terminal blend");
 }
 const int32_t tabs[][7]={{0},{1,8},{3,2,4,8},{6,1,2,3,4,5,6}};
 for(int col=-100;col<10000;col+=7) for(int ts=0;ts<20;ts++) for(int v=0;v<5;v++) {
  const int32_t *arr=v==4?NULL:tabs[v];
  equal(tabstop_padding(col,ts,arr),reovim_tabstop_padding(col,ts,arr),"variable tabs");
 }
 for(int width=1;width<90;width+=7) for(int off=-5;off<20;off+=3) for(int col=-5;col<300;col+=3) {
  win_T wp={.w_view_width=width,.off1=2,.off2=off};
  equal(in_win_border(&wp,col),reovim_in_win_border(col,width-2,width-2+off),"window border");
 }
 const char *cases[]={"","ASCII\tcontrols\001","한글🙂é","한","́̈̂a","👨‍👩‍👧‍👦","🇰🇷🇺🇸","👍🏽","❤️","لا","لأ","\xff","\xe2\x82","\xc0\x80","\xfc\x80\x80\x80\x80\x80",
 "á̈̂́̈̂́̈̂́̈̂́̈̂́̈̂́̈̂́̈̂"};
 for(int shape=0;shape<2;shape++) for(int bidi=0;bidi<2;bidi++) {
  p_arshape=shape; p_tbidi=bidi;
  for(size_t i=0;i<sizeof(cases)/sizeof(*cases);i++) {
   const char *p=cases[i]; screen(p,0,false);
   int len=utfc_ptr2len_len(p,31);
   screen(p,len,true);
   for(int width=0;width<30;width+=7) for(int limit=-1;limit<40;limit+=5) {
    for(int a=0;a<256;a++) g_chartab[a]=(uint8_t)(a%3==0 ? 4 : a%3==1 ? 2 : 1);
    line((char *)p,0,limit,true,true,width,2,-1,8,tabs[2]);
   }
  }
 }
 // PREPEND clusters can join invalid leads at the glyph prefix boundary.
 // A continuation invalid only outside that boundary must keep the old prefix.
 for(int count=14;count<=18;count++) for(int tail=0;tail<5;tail++) {
  char p[64]={0}; for(int i=0;i<count;i++) {p[2*i]=(char)0xd8;p[2*i+1]=(char)0x80;}
  p[2*count]=(char)(tail==0?0xc2:tail==1?0xe2:tail==2?0xf0:tail==3?0xf8:0xfc);
  for(int i=1;i<=tail;i++)p[2*count+i]=(char)0x80;
  p[2*count+tail+1]='X'; screen(p,0,false);
 }
 p_arshape=true; p_tbidi=false;
 for(size_t trial=0;trial<100000;trial++) {
  // The upstream next-cluster path can skip the first NUL when malformed
  // leads combine. Keep its selected positions readable for defined C parity.
  char p[71]={0}; for(size_t i=0;i<64;i++) p[i]=(char)(random32()>>24);
  screen(p,0,false); screen(p,utfc_ptr2len_len(p,31),true);
  for(int a=0;a<256;a++) g_chartab[a]=(uint8_t)(random32()%8);
  int start=trial%100==0 ? MAXCOL-3 : (int)(random32()%100)-5;
  line(p,start,(int)(random32()%70)-2,trial%2,trial%3,(int)(random32()%120),3,-2,8,tabs[trial%4]);
  StrCharInfo cur=utf_ptr2StrCharInfo(p);
  if((uint8_t)p[cur.chr.len]>=128) {
   StrCharInfo c=utfc_next_impl(cur),rust=reovim_utfc_next_impl(cur,utf_iscomposing);
   equal((int)(c.ptr-p),(int)(rust.ptr-p),"next cluster offset");
   equal(c.chr.value,rust.chr.value,"next cluster code"); equal(c.chr.len,rust.chr.len,"next cluster length");
  }
 }
 size_t page=(size_t)sysconf(_SC_PAGESIZE);
 char *guard=mmap(NULL,2*page,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANON,-1,0);
 if(guard==MAP_FAILED || mprotect(guard+page,page,PROT_NONE)) return 1;
 for(size_t i=0;i<sizeof(cases)/sizeof(*cases);i++) {
  size_t len=strlen(cases[i])+1; char *p=guard+page-len;memcpy(p,cases[i],len);
  screen(p,0,false); screen(p,utfc_ptr2len_len(p,31),true);
  line(p,0,MAXCOL,true,true,20,2,-1,8,tabs[2]);
 }
 munmap(guard,2*page);
 printf("%zu C/Rust rendering comparisons passed (highlight, blend, glyph bytes, next clusters, tabs, borders, line widths)\n",checks);
 return 0;
}

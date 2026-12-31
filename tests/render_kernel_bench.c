// Isolate the optimized traversal from UI/event-loop measurement noise.
#include <time.h>
static volatile uint64_t sink;
static double now(void) {
 struct timespec ts; clock_gettime(CLOCK_MONOTONIC,&ts);
 return (double)ts.tv_sec*1e3+(double)ts.tv_nsec/1e6;
}
static double measure(int kind, bool rust) {
 const char *glyphs[]={"a\xcc\x81","\xed\x95\x9c","\xf0\x9f\x99\x82","\xe2\x9d\xa4\xef\xb8\x8f"};
 char ascii[513], mixed[513]; memset(ascii,'x',512); ascii[512]=0;
 mixed[0]=0; for(int i=0;i<32;i++) strcat(mixed,"ab\xed\x95\x9c\xf0\x9f\x99\x82" "e\xcc\x81");
 buf_T buf={.b_p_ts=8};win_T win={.w_buffer=&buf,.w_view_width=80};
 CharsizeArg arg={.win=&win,.line=kind==1?ascii:mixed,.use_tabstop=true};
 ReovimLineOptions opts={.use_tabstop=true,.tabstop=8,.chartab=g_chartab};
 uint64_t total=0; double start=now();
 for(int i=0;i<200000;i++) {
  if(kind==0 || kind==3) {
   int first;
   if(kind==3) {
    int len;
    schar_T glyph;
    if(rust) glyph=reovim_utfc_decode(glyphs[i&3],&len,&first,utf_iscomposing_first,utf_iscomposing,schar_from_buf);
    else { len=utfc_ptr2len(glyphs[i&3]); glyph=utfc_ptr2schar(glyphs[i&3],&first); }
    total+=glyph+(uint32_t)len;
   } else {
    total+=rust?reovim_utfc_ptr2schar(glyphs[i&3],&first,utf_iscomposing_first,utf_iscomposing,schar_from_buf)
               :utfc_ptr2schar(glyphs[i&3],&first);
   }
  } else {
   total+=rust?reovim_linesize_fast(arg.line,0,MAXCOL,&opts,width_from_code,utf_iscomposing,no_emoji)
              :linesize_fast(&arg,0,MAXCOL);
  }
 }
 sink=total; return now()-start;
}
int main(void) {
 for(int i=0;i<256;i++)g_chartab[i]=1;
 const char *names[]={"screen_cluster","ascii_line","mixed_line","cluster_length_and_glyph"};
 puts("workload,sample,c_ms,rust_ms");
 for(int kind=0;kind<4;kind++) {
  measure(kind,false);measure(kind,true);
  for(int sample=0;sample<11;sample++) {
   double c,r;
   if(sample&1){r=measure(kind,true);c=measure(kind,false);}
   else {c=measure(kind,false);r=measure(kind,true);}
   printf("%s,%d,%.6f,%.6f\n",names[kind],sample,c,r);
  }
 }
 return 0;
}

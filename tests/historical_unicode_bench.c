// Production Unicode exports; controlled property callback excludes utf8proc own cost.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
typedef struct { int64_t first,last;int8_t width; } Interval;
typedef struct { const unsigned char *chartab;const Interval *intervals;size_t count;bool ambiguous,emoji; } Options;
typedef uint32_t (*Property)(int);
extern bool reovim_utf_printable(int);
extern bool reovim_isprint(int,const unsigned char *);
extern int reovim_cw_value(int,const Interval *,size_t);
extern int reovim_utf_char2cells(int,const Options *,Property);
extern int reovim_utf_class(int,const uint64_t *,Property);
extern bool reovim_utf_ambiguous(const unsigned char *,Property);
extern int reovim_utf_char2bytes(int,unsigned char *);
extern int reovim_unicode_ptr2cells(const unsigned char *,const Options *,Property);
extern int reovim_unicode_ptr2cells_len(const unsigned char *,int,const Options *,Property);
extern bool reovim_isword(int,const uint64_t *,Property);
extern int reovim_mb_class(const unsigned char *,const uint64_t *,Property);
typedef struct { bool tabs,wrap,emoji;int width1,width2;int64_t tabstop;const int *vartabs;const unsigned char *chartab; } LineOptions;
extern int reovim_linesize_unicode(unsigned char *,int,int,const LineOptions *,const Options *,Property,bool (*)(int,int,int *),bool);
extern uint32_t reovim_utfc_decode(const unsigned char *,int *,int *,bool (*)(int),bool (*)(int,int,int *),uint32_t (*)(const unsigned char *,size_t));
static volatile uint64_t callbacks;
static double now(void) {struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
__attribute__((noinline)) static uint32_t property(int c) {callbacks++;return (c>=0x1100?2:1)|(c==169?4:0)|(c>=0x1f000?8:0);}
static void emit(const char *name,double ns,size_t n,uint64_t sum) {printf("{\"case\":\"%s\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%llu}\n",name,ns/n,n,(unsigned long long)sum,(unsigned long long)callbacks);}
__attribute__((noinline)) static bool breaks(int a,int b,int *state) {(void)a;(void)state;callbacks++;return b!=0x301;}
__attribute__((noinline)) static bool compose(int a,int b,int *state) {(void)a;(void)state;callbacks++;return b==0x301;}
__attribute__((noinline)) static bool first_compose(int c) {callbacks++;return c==0x301;}
__attribute__((noinline)) static uint32_t store(const unsigned char *p,size_t len) {callbacks++;uint32_t h=0;for(size_t i=0;i<len;i++)h=h*101+p[i];return h;}
int main(void) {
 const int codes[]={0,32,65,169,0x301,0xac00,0x1f642,0xfeff,-1};
 unsigned char chartab[256];memset(chartab,0x11,sizeof chartab);uint64_t keywords[]={~0ull,~0ull,~0ull,~0ull};
 Interval custom[]={{128,200,1},{1000,2000,2},{0x1f000,0x1faff,1},{0x20000,0x2ffff,2}};
 const char *names[]={"printable","isprint","custom_width","char_cells","class","ambiguous","encode","ptr_cells","bounded_cells","isword","mb_class"};
 for(size_t k=0;k<sizeof(codes)/sizeof(*codes);k++)for(int fn=0;fn<11;fn++) {
  unsigned char bytes[16]={0};reovim_utf_char2bytes(codes[k],bytes);
  Options o={chartab,NULL,0,false,true};size_t n=1000000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++) {
   switch(fn) {
    case 0:sum+=reovim_utf_printable(codes[k]);break;
    case 1:sum+=reovim_isprint(codes[k],chartab);break;
    case 2:sum+=reovim_cw_value(codes[k],custom,4);break;
    case 3:sum+=reovim_utf_char2cells(codes[k],&o,property);break;
    case 4:sum+=reovim_utf_class(codes[k],keywords,property);break;
    case 5:sum+=reovim_utf_ambiguous(bytes,property);break;
    case 6:{unsigned char out[6]={0};int nbytes=reovim_utf_char2bytes(codes[k],out);sum+=nbytes;for(int j=0;j<nbytes;j++)sum+=out[j];break;}
    case 7:sum+=reovim_unicode_ptr2cells(bytes,&o,property);break;
    case 8:sum+=reovim_unicode_ptr2cells_len(bytes,2,&o,property);break;
    case 9:sum+=reovim_isword(codes[k],keywords,property);break;
    default:sum+=reovim_mb_class(bytes,keywords,property);break;
   }
  }
  char name[64];snprintf(name,sizeof name,"%s_%x",names[fn],(unsigned)codes[k]);emit(name,now()-t,n,sum);
 }
 const unsigned char *strings[]={(const unsigned char *)"",(const unsigned char *)"a",(const unsigned char *)"한",(const unsigned char *)"🙂",(const unsigned char *)"\xe2\x82",(const unsigned char *)"\xe2\x82x"};
 const int bounds[]={-1,0,1,2,3,4,16};
 for(size_t k=0;k<6;k++)for(size_t j=0;j<7;j++) {
  Options o={chartab,NULL,0,false,true};size_t n=1000000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_unicode_ptr2cells_len(strings[k],bounds[j],&o,property);
  char name[64];snprintf(name,sizeof name,"bounded_case%zu_size%d",k,bounds[j]);emit(name,now()-t,n,sum);
 }
 unsigned char ascii[257],mixed[257];memset(ascii,'x',256);ascii[256]=0;mixed[0]=0;
 for(int i=0;i<16;i++)strcat((char *)mixed,"ab한🙂é");
 LineOptions line={.tabs=true,.wrap=true,.width1=40,.width2=40,.tabstop=8,.chartab=chartab};
 Options width_options={chartab,NULL,0,false,true};
 for(int kind=0;kind<2;kind++) {
  size_t n=100000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_linesize_unicode(kind?mixed:ascii,0,0x7fffffff,&line,&width_options,property,breaks,false);
  emit(kind?"unicode_line_mixed":"unicode_line_ascii",now()-t,n,sum);
 }
 for(size_t k=0;k<6;k++) {
  size_t n=1000000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++) {int length=0,first=0;sum+=reovim_utfc_decode(strings[k],&length,&first,first_compose,compose,store);sum+=(unsigned)length+(unsigned)first;}
  char name[64];snprintf(name,sizeof name,"fused_glyph_%zu",k);emit(name,now()-t,n,sum);
 }
 for(int mode=0;mode<4;mode++) {
  Options o={chartab,mode&1?custom:NULL,mode&1?4:0,!!(mode&2),!!(mode&2)};
  size_t n=1000000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_utf_char2cells(codes[i%9],&o,property);
  char name[64];snprintf(name,sizeof name,"width_options_%d",mode);emit(name,now()-t,n,sum);
 }
}

// Common historical/current production ABI; native predicates are controlled callbacks.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
typedef struct { bool tabs,wrap,emoji;int width1,width2;int64_t tabstop;const int *vartabs;const unsigned char *chartab; } Options;
extern int reovim_utf_ptr2char(const unsigned char *);
extern int reovim_utf_ptr2len(const unsigned char *);
extern int reovim_utf_ptr2len_len(const unsigned char *,int);
extern int reovim_rgb_blend(int,int,int);
extern int reovim_rgb2cterm(int);
extern int reovim_cterm2rgb(int);
extern int reovim_cterm_blend(int,int16_t,int16_t);
extern int reovim_tabstop_padding(int,int64_t,const int *);
extern bool reovim_in_win_border(int,int,int);
extern uint32_t reovim_utfc_ptr2schar(const unsigned char *,int *,bool (*)(int),bool (*)(int,int,int *),uint32_t (*)(const unsigned char *,size_t));
extern int reovim_linesize_fast(unsigned char *,int,int,const Options *,int (*)(int),bool (*)(int,int,int *),bool (*)(int));
#ifdef HISTORICAL_CURRENT
extern uint32_t reovim_utfc_ptr2schar_direct(const unsigned char *,int *,bool (*)(int),bool (*)(int,int,int *),bool,uint32_t (*)(const unsigned char *,size_t));
#endif
static volatile uint64_t callbacks;
static double now(void) { struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec; }
static void emit(const char *name,double ns,size_t n,uint64_t sum) { printf("{\"case\":\"%s\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%llu}\n",name,ns/n,n,(unsigned long long)sum,(unsigned long long)callbacks); }
__attribute__((noinline)) static bool no(int c) { (void)c;callbacks++;return false; }
__attribute__((noinline)) static bool compose(int a,int b,int *s) { (void)a;(void)s;callbacks++;return b==0x301; }
__attribute__((noinline)) static int width(int c) { callbacks++;return c>=0x1100?2:1; }
__attribute__((noinline)) static uint32_t store(const unsigned char *p,size_t len) { callbacks++;uint32_t h=0;for(size_t i=0;i<len;i++)h=h*101+p[i];return h; }
__attribute__((noinline)) static bool breaks(int a,int b,int *s) { (void)a;(void)s;callbacks++;return b!=0x301; }
static uint32_t native_glyph(const unsigned char *p,int *c) {
#ifdef HISTORICAL_CURRENT
 return reovim_utfc_ptr2schar_direct(p,c,no,breaks,false,store);
#else
 return reovim_utfc_ptr2schar(p,c,no,compose,store);
#endif
}
int main(void) {
 const unsigned char *inputs[]={(const unsigned char *)"a",(const unsigned char *)"",(const unsigned char *)"a한",(const unsigned char *)"한",(const unsigned char *)"🙂",(const unsigned char *)"é",(const unsigned char *)"\xe2",(const unsigned char *)"\xfc\x80\x80\x80\x80\x80"};
 for(size_t k=0;k<8;k++)for(int fn=0;fn<5;fn++) {
  size_t n=3000000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++) {int c=0;if(fn==0)sum+=reovim_utf_ptr2char(inputs[k]);else if(fn==1)sum+=reovim_utf_ptr2len(inputs[k]);else if(fn==2)sum+=reovim_utf_ptr2len_len(inputs[k],2);else if(fn==3)sum+=reovim_utfc_ptr2schar(inputs[k],&c,no,compose,store);else sum+=native_glyph(inputs[k],&c);}
  char name[64];snprintf(name,sizeof name,"decode_%zu_fn%d",k,fn);emit(name,now()-t,n,sum);
 }
 for(int fn=0;fn<4;fn++) {
  size_t n=3000000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++) {int c=(int)(i&0xffffff);if(fn==0)sum+=reovim_rgb_blend((int)(i%101),c,0x123456);else if(fn==1)sum+=reovim_rgb2cterm(c);else if(fn==2)sum+=reovim_cterm2rgb((int)(i%300));else sum+=reovim_cterm_blend((int)(i%101),(int16_t)(i%256),(int16_t)((i*7)%256));}
  char name[64];snprintf(name,sizeof name,"color_%d",fn);emit(name,now()-t,n,sum);
 }
 for(int v=0;v<2;v++) {
  int stops[]={4,2,4,8,16};size_t n=3000000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_tabstop_padding((int)(i%2048),8,v?stops:NULL);
  emit(v?"tab_variable":"tab_fixed",now()-t,n,sum);
 }
 unsigned char ascii[513],mixed[513],chartab[256];memset(ascii,'x',512);ascii[512]=0;memset(chartab,1,256);mixed[0]=0;
 for(int i=0;i<32;i++)strcat((char *)mixed,"ab한🙂é");
 Options o={.tabs=true,.tabstop=8,.chartab=chartab};
 for(int kind=0;kind<2;kind++) {
  size_t n=100000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_linesize_fast(kind?mixed:ascii,0,0x7fffffff,&o,width,compose,no);
  emit(kind?"line_mixed":"line_ascii",now()-t,n,sum);
 }
}

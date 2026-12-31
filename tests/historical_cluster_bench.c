// Actual eac0c3b exports; controlled callbacks exclude native Unicode/interning CPU.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
typedef struct {int64_t first,last;int8_t width;} Interval;
typedef struct {const unsigned char *chartab;const Interval *intervals;size_t count;bool ambiguous,emoji;} Options;
typedef bool (*Break)(int,int,int *);
typedef struct {int value,len;} CharInfo;
typedef struct {const unsigned char *ptr;CharInfo chr;} StrCharInfo;
extern bool reovim_arabic_maycombine(int,bool);
extern bool reovim_arabic_combine(int,int,bool);
extern bool reovim_iscomposing(int,int,int *,Break,bool);
extern bool reovim_composinglike(const unsigned char *,const unsigned char *,int *,Break,bool);
extern int reovim_cluster_len(const unsigned char *,int,bool,Break,bool);
extern uint32_t reovim_utfc_ptr2schar_direct(const unsigned char *,int *,bool (*)(int),Break,bool,uint32_t (*)(const unsigned char *,size_t));
extern uint32_t reovim_utfc_decode_direct(const unsigned char *,int *,int *,bool (*)(int),Break,bool,uint32_t (*)(const unsigned char *,size_t));
extern uint32_t reovim_utfc_ptrlen2schar_direct(const unsigned char *,int,int *,bool (*)(int),Break,bool,uint32_t (*)(const unsigned char *,size_t));
extern StrCharInfo reovim_utfc_next_direct(StrCharInfo,Break,bool);
extern size_t reovim_string_cells(const unsigned char *,size_t,bool,const Options *,uint32_t (*)(int),Break,bool);
static volatile uint64_t callbacks;
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
__attribute__((noinline)) static bool breaks(int a,int b,int *state){(void)a;if(state)(*state)++;callbacks++;return b!=0x301;}
__attribute__((noinline)) static bool first_compose(int c){callbacks++;return c==0x301;}
__attribute__((noinline)) static uint32_t property(int c){callbacks++;return (c>=0x1100?2:1)|(c>=0x1f000?8:0);}
__attribute__((noinline)) static uint32_t store(const unsigned char *p,size_t len){callbacks++;uint32_t h=0;for(size_t i=0;i<len;i++)h=h*101+p[i];return h;}
static void emit(const char *name,double t,size_t n,uint64_t sum){printf("{\"case\":\"%s\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%llu}\n",name,(now()-t)/n,n,(unsigned long long)sum,(unsigned long long)callbacks);}
int main(void){
 unsigned char chartab[256];memset(chartab,0x11,256);Options o={chartab,NULL,0,false,true};
 const unsigned char s[][32]={"","a","é","한","🙂","لاأ","👩‍👩‍👧","\xe2\x82","\xff"};
 const int codes[]={0,65,0x301,0x627,0x622,0x644,0xac00,0x1f642,-1};
 for(int arabic=0;arabic<2;arabic++)for(int k=0;k<9;k++)for(int fn=0;fn<4;fn++){
  uint64_t sum=0;callbacks=0;size_t n=300000;double t=now();
  for(size_t i=0;i<n;i++){int state=0;switch(fn){case 0:sum+=reovim_arabic_maycombine(codes[k],arabic);break;case 1:sum+=reovim_arabic_combine(0x644,codes[k],arabic);break;case 2:sum+=reovim_iscomposing(0x644,codes[k],i&1?&state:NULL,breaks,arabic);sum+=state;break;default:sum+=reovim_composinglike(s[5],s[k],i&1?&state:NULL,breaks,arabic);sum+=state;}}
  char name[80];snprintf(name,80,"compose_fn%d_input%d_arabic%d",fn,k,arabic);emit(name,t,n,sum);
 }
 for(int arabic=0;arabic<2;arabic++)for(int k=0;k<9;k++)for(int fn=0;fn<6;fn++){
  uint64_t sum=0;callbacks=0;size_t n=200000;int len=strlen((const char *)s[k]);double t=now();
  for(size_t i=0;i<n;i++){int first=0,length=0;switch(fn){case 0:sum+=reovim_cluster_len(s[k],len,true,breaks,arabic);break;case 1:sum+=reovim_cluster_len(s[k],0,false,breaks,arabic);break;case 2:sum+=reovim_utfc_ptr2schar_direct(s[k],&first,first_compose,breaks,arabic,store);sum+=(unsigned)first;break;case 3:sum+=reovim_utfc_decode_direct(s[k],&length,&first,first_compose,breaks,arabic,store);sum+=(unsigned)first+length;break;case 4:sum+=reovim_utfc_ptrlen2schar_direct(s[k],len,&first,first_compose,breaks,arabic,store);sum+=(unsigned)first;break;default:sum+=reovim_string_cells(s[k],len,true,&o,property,breaks,arabic);}}
  char name[80];snprintf(name,80,"cluster_fn%d_input%d_arabic%d",fn,k,arabic);emit(name,t,n,sum);
 }
 unsigned char ascii[513],mixed[513];memset(ascii,'a',512);ascii[512]=0;mixed[0]=0;for(int i=0;i<32;i++)strcat((char *)mixed,"ab한🙂é");
 for(int bounded=0;bounded<2;bounded++)for(int k=0;k<2;k++)for(int small=0;small<2;small++){
  const unsigned char *p=k?mixed:ascii;size_t len=small?3:strlen((const char *)p),n=30000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_string_cells(p,len,bounded,&o,property,breaks,false);
  char name[80];snprintf(name,80,"string_%d_bounded%d_small%d",k,bounded,small);emit(name,t,n,sum);
 }
 const unsigned char nexts[][32]={"á한","한🙂","لاأ","🙂한"};const CharInfo firsts[]={{65,1},{0xac00,3},{0x644,2},{0x1f642,4}};
 for(int arabic=0;arabic<2;arabic++)for(int k=0;k<4;k++){
  uint64_t sum=0;callbacks=0;size_t n=300000;double t=now();for(size_t i=0;i<n;i++){StrCharInfo out=reovim_utfc_next_direct((StrCharInfo){nexts[k],firsts[k]},breaks,arabic);sum+=(out.ptr-nexts[k])+(unsigned)out.chr.value+out.chr.len;}
  char name[80];snprintf(name,80,"next_input%d_arabic%d",k,arabic);emit(name,t,n,sum);
 }
}

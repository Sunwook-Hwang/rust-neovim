// Direct production exports: no editor, Lua, regex engine or terminal timing.
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
typedef struct { size_t hash; const unsigned char *key; } Item;
typedef struct { int start,end; bool clear_next; } Delta;
typedef struct { int count,current,incomplete; bool exact,done; } Count;
extern size_t reovim_hash_hash(const unsigned char *);
extern Item *reovim_hash_find(Item *,size_t,const unsigned char *,const unsigned char *);
extern Delta reovim_grid_update(uint32_t *,int *,int *,size_t,const uint32_t *,const int *,const int *,size_t,size_t,bool);
extern int reovim_utfc_ptr2len(const unsigned char *,bool (*)(const unsigned char *,const unsigned char *,int *));
extern void reovim_search_count(Count *,int,void *,bool (*)(void *,bool *,bool *),bool (*)(void *),void (*)(void *),bool (*)(void *));
static volatile uint64_t callbacks;
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC,&t); return t.tv_sec*1e9+t.tv_nsec; }
static void emit(const char *name,double ns,size_t n,uint64_t sum) { printf("{\"case\":\"%s\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%llu}\n",name,ns/n,n,(unsigned long long)sum,(unsigned long long)callbacks); }
__attribute__((noinline)) static bool compose(const unsigned char *a,const unsigned char *b,int *s) { (void)a;(void)b;(void)s; callbacks++;return false; }
__attribute__((noinline)) static bool next(void *p,bool *before,bool *contains) { callbacks++; size_t *left=p; if (!*left)return false; --*left; *before=true;*contains=false;return true; }
__attribute__((noinline)) static bool no(void *p) { (void)p;callbacks++;return false; }
__attribute__((noinline)) static void poll(void *p) { (void)p;callbacks++; }
int main(void) {
  const unsigned char *keys[]={(const unsigned char *)"cursor",(const unsigned char *)"long_dictionary_name_123456789",(const unsigned char *)"한글🙂"};
  for (size_t k=0;k<3;k++)for(int copied=0;copied<2;copied++) {
    Item table[16]={0}; unsigned char tomb=0,copy[128]; size_t hash=reovim_hash_hash(keys[k]); table[hash&15]=(Item){hash,keys[k]};
    strcpy((char *)copy,(const char *)keys[k]);const unsigned char *query=copied?copy:keys[k];
    size_t n=5000000;uint64_t sum=0;callbacks=0;double t=now();
    for(size_t i=0;i<n;i++)sum+=(size_t)(reovim_hash_find(table,15,query,&tomb)-table);
    char name[64];snprintf(name,sizeof name,"hash_find_%zu_%s",strlen((const char *)query),copied?"copied":"same_pointer");emit(name,now()-t,n,sum);
  }
  const unsigned char *text[]={(const unsigned char *)"abc",(const unsigned char *)"한글",(const unsigned char *)"é",(const unsigned char *)"🙂"};
  for(size_t k=0;k<4;k++) {
    size_t n=5000000;uint64_t sum=0;callbacks=0;double t=now();
    for(size_t i=0;i<n;i++)sum+=reovim_utfc_ptr2len(text[k],compose);
    char name[64];snprintf(name,sizeof name,"cluster_%zu",k);emit(name,now()-t,n,sum);
  }
  for(size_t width=40;width<=160;width+=40)for(int mode=0;mode<3;mode++) {
    uint32_t chars[160],src[160];int attrs[160],sa[160],vc[160],sv[160];
    for(size_t j=0;j<width;j++) {chars[j]=src[j]=65;attrs[j]=sa[j]=0;vc[j]=-1;sv[j]=(int)j;if(mode==2&&j%2)chars[j]=src[j]=0;}
    size_t n=500000;uint64_t sum=0;callbacks=0;double t=now();
    for(size_t i=0;i<n;i++) {if(mode==1)src[width/2]=(i&1)?65:66;Delta d=reovim_grid_update(chars,attrs,vc,width,src,sa,sv,0,width,mode==2);sum+=(uint32_t)d.start+d.end+d.clear_next+chars[width/2]+vc[width-1];}
    char name[64];snprintf(name,sizeof name,"grid_%zu_%s",width,mode==0?"unchanged":mode==1?"sparse":"wide_forced");emit(name,now()-t,n,sum);
  }
  for(size_t matches=1;matches<=64;matches*=64) {
    size_t n=100000;uint64_t sum=0;callbacks=0;double t=now();
    for(size_t i=0;i<n;i++) {size_t left=matches;Count state={0};reovim_search_count(&state,0,&left,next,no,poll,no);sum+=state.count+state.current+state.done;}
    char name[64];snprintf(name,sizeof name,"search_count_%zu",matches);emit(name,now()-t,n,sum);
  }
}

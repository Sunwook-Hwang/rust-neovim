// Actual pinned C layouts; production self-cost paths, host callbacks trap if entered.
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "nvim/reovim_value_defs.h"
extern bool reovim_tv_blob_equal(const ReovimValueHost *,const blob_T *,const blob_T *);
extern void reovim_tv_list_reverse(const ReovimValueHost *,list_T *);
extern bool reovim_value_clear_scalar(typval_T *);
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
static void forbidden(void){abort();}
static void emit(const char *name,double t,size_t n,uint64_t sum){printf("{\"case\":\"%s\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":0}\n",name,(now()-t)/n,n,(unsigned long long)sum);}
int main(void){
 ReovimValueHost host={0};
 host.malloc=(__typeof__(host.malloc))forbidden;
 host.calloc=(__typeof__(host.calloc))forbidden;
 host.free=(__typeof__(host.free))forbidden;
 host.clear=(__typeof__(host.clear))forbidden;
 host.deep_copy=(__typeof__(host.deep_copy))forbidden;
 host.func_ref=(__typeof__(host.func_ref))forbidden;
 host.func_unref=(__typeof__(host.func_unref))forbidden;
 host.partial_unref=(__typeof__(host.partial_unref))forbidden;
 host.clear_lua=(__typeof__(host.clear_lua))forbidden;
 host.message=(__typeof__(host.message))forbidden;
 host.number_error=(__typeof__(host.number_error))forbidden;
 host.string_error=(__typeof__(host.string_error))forbidden;
 host.string=(__typeof__(host.string))forbidden;
 host.format_float=(__typeof__(host.format_float))forbidden;
 host.compare_string=(__typeof__(host.compare_string))forbidden;
 host.func_equal=(__typeof__(host.func_equal))forbidden;
 host.lock=(__typeof__(host.lock))forbidden;
 host.mod_op=(__typeof__(host.mod_op))forbidden;
 host.breakcheck=(__typeof__(host.breakcheck))forbidden;
 host.hash_add=(__typeof__(host.hash_add))forbidden;
 host.hash_remove=(__typeof__(host.hash_remove))forbidden;
 host.hash_unlock=(__typeof__(host.hash_unlock))forbidden;
 host.hash_clear=(__typeof__(host.hash_clear))forbidden;
 host.free_watcher=(__typeof__(host.free_watcher))forbidden;
 host.get_callback=(__typeof__(host.get_callback))forbidden;
 host.wrong_func=(__typeof__(host.wrong_func))forbidden;
 host.notify=(__typeof__(host.notify))forbidden;
 host.valid_name=(__typeof__(host.valid_name))forbidden;
 host.readonly=(__typeof__(host.readonly))forbidden;
 host.translate_text=(__typeof__(host.translate_text))forbidden;
 host.convert=(__typeof__(host.convert))forbidden;
 host.check_arg=(__typeof__(host.check_arg))forbidden;
 host.invalid_blob=(__typeof__(host.invalid_blob))forbidden;
 host.set_selfdict=(__typeof__(host.set_selfdict))forbidden;
 unsigned char a[65536],b[65536];memset(a,42,sizeof(a));memset(b,42,sizeof(b));
 const int sizes[]={0,1,4,8,16,32,64,256,4096,65536};
 for(int k=0;k<10;k++)for(int mode=0;mode<5;mode++){
  int len=sizes[k];memcpy(b,a,sizeof(b));if(len&&mode==1)b[0]^=1;if(len&&mode==2)b[len-1]^=1;
  blob_T left={.bv_ga={.ga_data=a,.ga_len=len}},right={.bv_ga={.ga_data=b,.ga_len=mode==3?len+1:len}};
  const blob_T *other=mode==4?&left:&right;size_t n=len>=4096?2000:200000;uint64_t sum=0;double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_tv_blob_equal(&host,&left,other);
  char name[80];snprintf(name,80,"blob_equal_size%d_mode%d",len,mode);emit(name,t,n,sum);
 }
 for(int mode=0;mode<3;mode++){
  uint64_t sum=0;size_t n=200000;blob_T empty={0};double t=now();
  for(size_t i=0;i<n;i++)sum+=reovim_tv_blob_equal(&host,mode==0?NULL:&empty,mode==2?&empty:NULL);
  char name[80];snprintf(name,80,"blob_empty_null%d",mode);emit(name,t,n,sum);
 }
 for(int kind=0;kind<=10;kind++){
  size_t n=200000;uint64_t sum=0;double t=now();for(size_t i=0;i<n;i++){typval_T tv={.v_type=kind,.v_lock=1};sum+=reovim_value_clear_scalar(&tv);sum+=tv.v_type+tv.v_lock;}
  char name[80];snprintf(name,80,"clear_scalar_kind%d",kind);emit(name,t,n,sum);
 }
}

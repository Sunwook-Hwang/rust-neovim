// Actual production f_repeat, pinned C ABI. Allocator cost is identified explicitly.
#include <assert.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "nvim/reovim_expression_defs.h"
extern void reovim_f_repeat(const ReovimExpressionHost *,typval_T *,typval_T *);
static void forbidden(void){abort();}
static unsigned char pool[8388609];
static size_t calls;static int native;
static void *allocate(size_t n){calls++;assert(n<=sizeof(pool));return native?malloc(n):pool;}
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
int main(int argc,char **argv){
 ReovimValueHost v={0};ReovimExpressionHost e={0};
 v.malloc=(__typeof__(v.malloc))forbidden;
 v.calloc=(__typeof__(v.calloc))forbidden;
 v.free=(__typeof__(v.free))forbidden;
 v.clear=(__typeof__(v.clear))forbidden;
 v.deep_copy=(__typeof__(v.deep_copy))forbidden;
 v.func_ref=(__typeof__(v.func_ref))forbidden;
 v.func_unref=(__typeof__(v.func_unref))forbidden;
 v.partial_unref=(__typeof__(v.partial_unref))forbidden;
 v.clear_lua=(__typeof__(v.clear_lua))forbidden;
 v.message=(__typeof__(v.message))forbidden;
 v.number_error=(__typeof__(v.number_error))forbidden;
 v.string_error=(__typeof__(v.string_error))forbidden;
 v.string=(__typeof__(v.string))forbidden;
 v.format_float=(__typeof__(v.format_float))forbidden;
 v.compare_string=(__typeof__(v.compare_string))forbidden;
 v.func_equal=(__typeof__(v.func_equal))forbidden;
 v.lock=(__typeof__(v.lock))forbidden;
 v.mod_op=(__typeof__(v.mod_op))forbidden;
 v.breakcheck=(__typeof__(v.breakcheck))forbidden;
 v.hash_add=(__typeof__(v.hash_add))forbidden;
 v.hash_remove=(__typeof__(v.hash_remove))forbidden;
 v.hash_unlock=(__typeof__(v.hash_unlock))forbidden;
 v.hash_clear=(__typeof__(v.hash_clear))forbidden;
 v.free_watcher=(__typeof__(v.free_watcher))forbidden;
 v.get_callback=(__typeof__(v.get_callback))forbidden;
 v.wrong_func=(__typeof__(v.wrong_func))forbidden;
 v.notify=(__typeof__(v.notify))forbidden;
 v.valid_name=(__typeof__(v.valid_name))forbidden;
 v.readonly=(__typeof__(v.readonly))forbidden;
 v.translate_text=(__typeof__(v.translate_text))forbidden;
 v.convert=(__typeof__(v.convert))forbidden;
 v.check_arg=(__typeof__(v.check_arg))forbidden;
 v.invalid_blob=(__typeof__(v.invalid_blob))forbidden;
 v.set_selfdict=(__typeof__(v.set_selfdict))forbidden;
 e.argument_error=(__typeof__(e.argument_error))forbidden;
 e.prefix_error=(__typeof__(e.prefix_error))forbidden;
 e.float_check=(__typeof__(e.float_check))forbidden;
 e.internal_error=(__typeof__(e.internal_error))forbidden;
 e.realloc=(__typeof__(e.realloc))forbidden;
 e.string_alloc=(__typeof__(e.string_alloc))forbidden;
 e.breaks=(__typeof__(e.breaks))forbidden;
 e.chartab=(__typeof__(e.chartab))forbidden;
 e.head_off=(__typeof__(e.head_off))forbidden;
 e.line_count=(__typeof__(e.line_count))forbidden;
 e.line_position=(__typeof__(e.line_position))forbidden;
 e.copy_id=(__typeof__(e.copy_id))forbidden;
 e.encode_write=(__typeof__(e.encode_write))forbidden;
 e.strnicmp=(__typeof__(e.strnicmp))forbidden;
 e.prefix_compare=(__typeof__(e.prefix_compare))forbidden;
 e.init_seed=(__typeof__(e.init_seed))forbidden;
 e.lua_copy=(__typeof__(e.lua_copy))forbidden;
 e.lua_string=(__typeof__(e.lua_string))forbidden;
 e.callback_format=(__typeof__(e.callback_format))forbidden;
 e.callback_call=(__typeof__(e.callback_call))forbidden;
 e.encode_echo=(__typeof__(e.encode_echo))forbidden;
 e.fixed_check=(__typeof__(e.fixed_check))forbidden;
 e.get_var=(__typeof__(e.get_var))forbidden;
 e.prepare_var=(__typeof__(e.prepare_var))forbidden;
 e.restore_var=(__typeof__(e.restore_var))forbidden;
 e.evaluate=(__typeof__(e.evaluate))forbidden;
 e.do_cmdline=(__typeof__(e.do_cmdline))forbidden;
 e.partial_name=(__typeof__(e.partial_name))forbidden;
 v.malloc=allocate;v.empty="";e.value=&v;
 const int units[]={0,1,8,127,128,256,4096};const int repeats[]={-1,0,1,2,3,16,128};
 const char *patterns[]={"x","한글🙂é"};size_t checks=0;
 for(native=0;native<2;native++)for(int kind=0;kind<2;kind++)for(int u=0;u<7;u++)for(int k=0;k<7;k++){
  int n=repeats[k];size_t plen=strlen(patterns[kind]),slen=units[u]*plen,len=n>0?slen*n:0;
  char *input=malloc(slen+1);for(size_t j=0;j<slen;j++)input[j]=patterns[kind][j%plen];input[slen]=0;
  typval_T args[3]={{.v_type=VAR_STRING,.vval.v_string=input},{.v_type=VAR_NUMBER,.vval.v_number=n},{.v_type=VAR_UNKNOWN}},ret={.v_type=VAR_NUMBER};
  if(argc>1){
   // Poison storage so underfilled output and missed terminators cannot pass.
   memset(pool,0xa5,sizeof(pool));calls=0;reovim_f_repeat(&e,args,&ret);
   assert(ret.v_type==VAR_STRING);assert(calls==(len>0));
   if(len){assert(ret.vval.v_string[len]==0);for(size_t j=0;j<len;j++){assert(ret.vval.v_string[j]==input[j%slen]);checks++;}if(native)free(ret.vval.v_string);}else assert(ret.vval.v_string==NULL);
  }else{
   size_t count=len>=65536?50:len>=4096?500:20000;uint64_t sum=0;calls=0;double t=now();
   for(size_t j=0;j<count;j++){reovim_f_repeat(&e,args,&ret);if(len){sum+=(unsigned char)ret.vval.v_string[0]+(unsigned char)ret.vval.v_string[len-1]+(ret.vval.v_string[len]==0);if(native)free(ret.vval.v_string);}else sum+=ret.v_type==VAR_STRING;}
   printf("{\"case\":\"repeat_native%d_kind%d_units%d_n%d\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%zu}\n",native,kind,units[u],n,(now()-t)/count,count,(unsigned long long)sum,calls);
  }
  free(input);
 }
 if(argc>1)printf("%zu bytewise repeat checks passed, including controlled/native allocation, empty/negative/non-power repeats and Unicode\n",checks);
}

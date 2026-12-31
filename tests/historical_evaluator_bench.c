// Production evaluator numeric parser, actual C ABI and initialized host tables.
#include <assert.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <sys/mman.h>
#include <unistd.h>
#include "nvim/reovim_evaluator_defs.h"
extern int reovim_eval_number(const ReovimEvaluatorHost *,char **,typval_T *,bool,bool);
extern int reovim_get_name_len(const ReovimEvaluatorHost *,const char **,char **,bool,bool);
static void forbidden(void){abort();}
static size_t callbacks;
static int prefix(const char *a,const char *b,size_t n){callbacks++;return strncasecmp(a,b,n);}
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
int main(int argc,char **argv){
 ReovimValueHost v={0};ReovimExpressionHost e={0};ReovimEvaluatorHost h={0};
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
 h.scope_dict=(__typeof__(h.scope_dict))forbidden;
 h.scope_item=(__typeof__(h.scope_item))forbidden;
 h.script_dict=(__typeof__(h.script_dict))forbidden;
 h.resolve_context=(__typeof__(h.resolve_context))forbidden;
 h.new_script=(__typeof__(h.new_script))forbidden;
 h.autoload=(__typeof__(h.autoload))forbidden;
 h.scoped_var=(__typeof__(h.scoped_var))forbidden;
 h.variable_slot=(__typeof__(h.variable_slot))forbidden;
 h.function_exists=(__typeof__(h.function_exists))forbidden;
 h.search_direction=(__typeof__(h.search_direction))forbidden;
 h.redraw_some=(__typeof__(h.redraw_some))forbidden;
 h.eval7=(__typeof__(h.eval7))forbidden;
 h.command_sourcing=(__typeof__(h.command_sourcing))forbidden;
 h.command_fill=(__typeof__(h.command_fill))forbidden;
 h.command_restore=(__typeof__(h.command_restore))forbidden;
 h.command_next=(__typeof__(h.command_next))forbidden;
 h.command_skip=(__typeof__(h.command_skip))forbidden;
 h.ends_command=(__typeof__(h.ends_command))forbidden;
 h.next_command=(__typeof__(h.next_command))forbidden;
 h.aborting=(__typeof__(h.aborting))forbidden;
 h.isalnum=(__typeof__(h.isalnum))forbidden;
 h.getenv=(__typeof__(h.getenv))forbidden;
 h.expand_env=(__typeof__(h.expand_env))forbidden;
 h.skip_lua_name=(__typeof__(h.skip_lua_name))forbidden;
 h.simple_lua=(__typeof__(h.simple_lua))forbidden;
 h.simple_func=(__typeof__(h.simple_func))forbidden;
 h.call_func=(__typeof__(h.call_func))forbidden;
 h.compare_string=(__typeof__(h.compare_string))forbidden;
 h.regex_compile=(__typeof__(h.regex_compile))forbidden;
 h.regex_exec=(__typeof__(h.regex_exec))forbidden;
 h.regex_free=(__typeof__(h.regex_free))forbidden;
 h.function_name=(__typeof__(h.function_name))forbidden;
 h.function_unref=(__typeof__(h.function_unref))forbidden;
 h.eval_string=(__typeof__(h.eval_string))forbidden;
 h.interp_expr=(__typeof__(h.interp_expr))forbidden;
 h.script_name_prefix=(__typeof__(h.script_name_prefix))forbidden;
 h.gc=NULL;
 h.cursor_line=(__typeof__(h.cursor_line))forbidden;
 h.lua_name_check=(__typeof__(h.lua_name_check))forbidden;
 h.lua_partial=(__typeof__(h.lua_partial))forbidden;
 h.is_lua_partial=(__typeof__(h.is_lua_partial))forbidden;
 h.func_tv=(__typeof__(h.func_tv))forbidden;
 h.lua_callback=(__typeof__(h.lua_callback))forbidden;
 h.scriptlocal_name=(__typeof__(h.scriptlocal_name))forbidden;
 h.lua_table=(__typeof__(h.lua_table))forbidden;
 h.lua_register_table=(__typeof__(h.lua_register_table))forbidden;
 h.builtin=(__typeof__(h.builtin))forbidden;
 h.format_values=(__typeof__(h.format_values))forbidden;
 h.submatch_string=(__typeof__(h.submatch_string))forbidden;
 h.submatch_list=(__typeof__(h.submatch_list))forbidden;
 h.substitute=(__typeof__(h.substitute))forbidden;
 h.secure=(__typeof__(h.secure))forbidden;
 h.escape_remove=(__typeof__(h.escape_remove))forbidden;
 h.environment_exists=(__typeof__(h.environment_exists))forbidden;
 h.eval_option=(__typeof__(h.eval_option))forbidden;
 h.lua_exists=(__typeof__(h.lua_exists))forbidden;
 h.command_exists=(__typeof__(h.command_exists))forbidden;
 h.autocmd_supported=(__typeof__(h.autocmd_supported))forbidden;
 h.autocmd_exists=(__typeof__(h.autocmd_exists))forbidden;
 h.var_exists=(__typeof__(h.var_exists))forbidden;
 h.lua_eval=(__typeof__(h.lua_eval))forbidden;
 h.function_error=(__typeof__(h.function_error))forbidden;
 h.translate_function=(__typeof__(h.translate_function))forbidden;
 h.func_call=(__typeof__(h.func_call))forbidden;
 h.buffer_number=(__typeof__(h.buffer_number))forbidden;
 h.find_buffer=(__typeof__(h.find_buffer))forbidden;
 h.buffer_loaded=(__typeof__(h.buffer_loaded))forbidden;
 h.byte_index=(__typeof__(h.byte_index))forbidden;
 h.function_completion=(__typeof__(h.function_completion))forbidden;
 h.variable_completion=(__typeof__(h.variable_completion))forbidden;
 h.command_lock=(__typeof__(h.command_lock))forbidden;
 h.item_lock=(__typeof__(h.item_lock))forbidden;
 h.option_find=(__typeof__(h.option_find))forbidden;
 h.option_tty=(__typeof__(h.option_tty))forbidden;
 h.option_type=(__typeof__(h.option_type))forbidden;
 h.option_func=(__typeof__(h.option_func))forbidden;
 h.bool_check=(__typeof__(h.bool_check))forbidden;
 h.two_string_error=(__typeof__(h.two_string_error))forbidden;
 h.option_set=(__typeof__(h.option_set))forbidden;
 h.option_free=(__typeof__(h.option_free))forbidden;
 h.value_buffer=(__typeof__(h.value_buffer))forbidden;
 h.find_tab=(__typeof__(h.find_tab))forbidden;
 h.find_window=(__typeof__(h.find_window))forbidden;
 h.first_tab_window=(__typeof__(h.first_tab_window))forbidden;
 h.valid_tab=(__typeof__(h.valid_tab))forbidden;
 h.goto_tab=(__typeof__(h.goto_tab))forbidden;
 h.prepare_buffer=(__typeof__(h.prepare_buffer))forbidden;
 h.restore_buffer=(__typeof__(h.restore_buffer))forbidden;
 h.switch_window=(__typeof__(h.switch_window))forbidden;
 h.restore_window=(__typeof__(h.restore_window))forbidden;
 h.set_var=(__typeof__(h.set_var))forbidden;
 h.buffer_window_options=(__typeof__(h.buffer_window_options))forbidden;
 h.target_item=(__typeof__(h.target_item))forbidden;
 h.target_dict=(__typeof__(h.target_dict))forbidden;
 h.encode_list_buffer=(__typeof__(h.encode_list_buffer))forbidden;
 h.json_decode=(__typeof__(h.json_decode))forbidden;
 h.packer_init=(__typeof__(h.packer_init))forbidden;
 h.encode_mpack=(__typeof__(h.encode_mpack))forbidden;
 h.format_index=(__typeof__(h.format_index))forbidden;
 h.parser_init=(__typeof__(h.parser_init))forbidden;
 h.unpack_value=(__typeof__(h.unpack_value))forbidden;
 h.parse_value=(__typeof__(h.parse_value))forbidden;
 h.parser_error_free=(__typeof__(h.parser_error_free))forbidden;
 h.list_reader_init=(__typeof__(h.list_reader_init))forbidden;
 h.list_read=(__typeof__(h.list_read))forbidden;
 h.alloc_block=(__typeof__(h.alloc_block))forbidden;
 h.free_block=(__typeof__(h.free_block))forbidden;
 h.printable_function=(__typeof__(h.printable_function))forbidden;
 h.function_arity=(__typeof__(h.function_arity))forbidden;
 h.save_function=(__typeof__(h.save_function))forbidden;
 h.find_function=(__typeof__(h.find_function))forbidden;
 h.translated_exists=(__typeof__(h.translated_exists))forbidden;
 h.function_ref=(__typeof__(h.function_ref))forbidden;
 h.get_buffer_line=(__typeof__(h.get_buffer_line))forbidden;
 h.check_buffer_arg=(__typeof__(h.check_buffer_arg))forbidden;
 h.check_lnum_arg=(__typeof__(h.check_lnum_arg))forbidden;
 h.encode_string=(__typeof__(h.encode_string))forbidden;
 e.value=&v;e.prefix_compare=prefix;e.strnicmp=prefix;h.expression=&e;
 char long19[20],long128[129],long512[513];memset(long19,'1',19);long19[19]=0;memset(long128,'1',128);long128[128]=0;memset(long512,'1',512);long512[512]=0;
 const char *inputs[]={"0","1","9","0+1","0x0","0x123","0b0101","0o17","0123","1'234","0'12","1.25","0.5","1.25e+3","1.2e","1.2e+","1.2e3x","1..2","0.0.1","0한글","1🙂","9223372036854775807","9223372036854775808",long19,long128,long512};
 for(int k=0;k<26;k++)for(int eval=0;eval<2;eval++)for(int want=0;want<2;want++){
  char input[600];strcpy(input,inputs[k]);char *p=input;typval_T ret;memset(&ret,0x42,sizeof(ret));ret.v_type=VAR_UNKNOWN;
  if(argc>1){int ok=reovim_eval_number(&h,&p,&ret,eval,want);unsigned char *bytes=(unsigned char *)&ret;
   printf("%d,%d,%d,%d,%td,",k,eval,want,ok,p-input);for(size_t j=0;j<sizeof(ret);j++)printf("%02x",bytes[j]);puts("");
  }else{
   size_t n=20000;uint64_t sum=0;callbacks=0;double t=now();
   for(size_t j=0;j<n;j++){p=input;int ok=reovim_eval_number(&h,&p,&ret,eval,want);uint64_t bits;memcpy(&bits,&ret.vval,sizeof(bits));sum+=(uint64_t)ok+(p-input)+ret.v_type+(eval?bits:0);}
   printf("{\"case\":\"number_input%d_evaluate%d_want_string%d\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%zu}\n",k,eval,want,(now()-t)/n,n,(unsigned long long)sum,callbacks);
  }
 }
 const char *names[]={"v:val","v:key","v:valx","v:keyx","v:val#x","v:val:foo","v:key+","v:key  ","g:name","name","s:name","<SID>name",long512,"v:","v:v","v:va","v:k","v:ke"};
 for(int k=0;k<18;k++)for(int eval=0;eval<2;eval++){
  size_t page=sysconf(_SC_PAGESIZE);char *guard=NULL;const char *input=names[k];
  if(argc>1){guard=mmap(NULL,page*2,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANON,-1,0);assert(guard!=MAP_FAILED);assert(mprotect(guard+page,page,PROT_NONE)==0);input=guard+page-strlen(names[k])-1;memcpy((char *)input,names[k],strlen(names[k])+1);}
  const char *p=input;char *alias=NULL;
  if(argc>1){int len=reovim_get_name_len(&h,&p,&alias,eval,false);assert(alias==NULL);printf("name%d,%d,%d,%td\n",k,eval,len,p-input);}
  else{size_t n=20000;uint64_t sum=0;callbacks=0;double t=now();
   for(size_t j=0;j<n;j++){p=input;sum+=reovim_get_name_len(&h,&p,&alias,eval,false)+(p-input)+(alias==NULL);}
   printf("{\"case\":\"name_input%d_evaluate%d\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%zu}\n",k,eval,(now()-t)/n,n,(unsigned long long)sum,callbacks);
  }
  if(guard)munmap(guard,page*2);
 }
}

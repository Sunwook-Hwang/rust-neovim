#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/api/private/helpers.h"
#include "nvim/api/private/validate.h"
#include "nvim/os/time.h"
#include "nvim/api/private/converter.h"
#include "nvim/api/private/dispatch.h"
#include "nvim/eval/typval_defs.h"
// Actual production entry points dynamically resolved in the tested editor.
double api_final_direct_bench(int mode,int size,int variant,int loops,uint64_t *checksum){
 assert(size>=0&&size<=10000&&loops>0);uint64_t sum=0;
 if(mode==0){
  const char *unit=variant==0?"abc\r\n":variant==1?"한🙂é\r\n":"a\000b\r\n";
  size_t width=variant==1?strlen(unit):5;char *text=malloc((size_t)size*width+1);assert(text);
  for(int i=0;i<size;i++)memcpy(text+(size_t)i*width,unit,width);text[(size_t)size*width]=0;
  String input={.data=text,.size=(size_t)size*width};uint64_t start=os_hrtime();
  for(int i=0;i<loops;i++){Array a=string_to_array(input,true,NULL);sum+=a.size;for(size_t j=0;j<a.size;j++)sum+=a.items[j].data.string.size;api_free_array(a);}
  double ns=(double)(os_hrtime()-start)/loops;free(text);*checksum=sum;return ns;
 }
 if(mode==2){
  char *text=malloc((size_t)size+1);assert(text);memset(text,'a',(size_t)size);text[size]=0;
  if(variant==1&&size)text[size/2]=0;
  uint64_t start=os_hrtime();for(int i=0;i<loops;i++){String value=cstrn_as_string(text,(size_t)size);sum+=value.size;}
  double ns=(double)(os_hrtime()-start)/loops;free(text);*checksum=sum;return ns;
 }
 if(mode==3){
  typval_T tv=TV_INITIAL_VALUE;
  if(variant==0){tv.v_type=VAR_NUMBER;tv.vval.v_number=size;}
  else if(variant==1){tv.v_type=VAR_FLOAT;tv.vval.v_float=size+0.5;}
  else if(variant==2){tv.v_type=VAR_BOOL;tv.vval.v_bool=size&1;}
  else {tv.v_type=VAR_SPECIAL;tv.vval.v_special=kSpecialVarNull;}
  uint64_t start=os_hrtime();for(int i=0;i<loops;i++){Object value=vim_to_object(&tv,NULL,false);sum+=value.type;api_free_object(value);}
  double ns=(double)(os_hrtime()-start)/loops;*checksum=sum;return ns;
 }
 if(mode==4){
  char *key=malloc((size_t)size+1);assert(key);memset(key,'a',(size_t)size);key[size]=0;if(variant&&size)key[size/2]=0;
  KeyValuePair item={.key={.data=key,.size=(size_t)size},.value=INTEGER_OBJ(7)};Dict source={.size=1,.capacity=1,.items=&item};
  uint64_t start=os_hrtime();for(int i=0;i<loops;i++){Dict value=copy_dict(source,NULL);sum+=value.items[0].key.size;api_free_dict(value);}
  double ns=(double)(os_hrtime()-start)/loops;free(key);*checksum=sum;return ns;
 }
 if(mode==5){
  char *name=malloc((size_t)size+1);assert(name);memset(name,'z',(size_t)size);name[size]=0;if(variant&&size)name[size/2]=0;
  Error err=ERROR_INIT;uint64_t start=os_hrtime();for(int i=0;i<loops;i++){MsgpackRpcRequestHandler handler=msgpack_rpc_get_handler_for(name,(size_t)size,&err);assert(handler.fn==NULL&&err.type!=kErrorTypeNone);sum+=strlen(err.msg);api_clear_error(&err);}
  double ns=(double)(os_hrtime()-start)/loops;free(name);*checksum=sum;return ns;
 }
 Object *items=calloc((size_t)size+1,sizeof(*items));assert(items);
 for(int i=0;i<size;i++)items[i]=STRING_OBJ(cstr_as_string("hello"));
 if(variant&&size)items[size-1]=INTEGER_OBJ(7);
 Array a={.size=(size_t)size,.capacity=(size_t)size,.items=items};Error err=ERROR_INIT;uint64_t start=os_hrtime();
 for(int i=0;i<loops;i++){bool ok=check_string_array(a,"replacement",true,&err);sum+=ok?1:strlen(err.msg);api_clear_error(&err);}
 double ns=(double)(os_hrtime()-start)/loops;free(items);*checksum=sum;return ns;
}

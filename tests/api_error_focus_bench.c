#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/api/private/helpers.h"
#include "nvim/api/private/validate.h"
#include "nvim/os/time.h"
// Production validation functions and production error cleanup; no semantic model timing.
double api_error_focus_bench(int mode,int size,int variant,int loops,uint64_t *checksum) {
  assert(size>=0 && size<=4096 && loops>0);
  char *name=malloc((size_t)size+1);assert(name);memset(name,'x',(size_t)size);name[size]=0;
  if(mode==5) {
    if(variant && size>1) { name[0]=0; name[size-1]='\n'; }
    Object items[128];for(int i=0;i<128;i++)items[i]=STRING_OBJ(((String){.data=name,.size=(size_t)size}));
    Array input={.size=128,.capacity=128,.items=items};Error err=ERROR_INIT;
    uint64_t sum=0,start=os_hrtime();
    for(int i=0;i<loops;i++) {
      bool ok=check_string_array(input,"replacement",true,&err);
      assert(ok==!(variant && size>1));
      sum+=ok ? 1 : strlen(err.msg);api_clear_error(&err);
    }
    double ns=(double)(os_hrtime()-start)/loops;free(name);*checksum=sum;return ns;
  }
  if(variant && size) name[size/2]=' ';
  Error err=ERROR_INIT;uint64_t sum=0,expected=0,start=os_hrtime();
  for(int i=0;i<loops;i++) {
    if(mode==0) api_err_exp(&err,name,"String",variant ? NULL : "Integer");
    else if(mode==1) api_err_invalid(&err,name,variant ? "" : "한🙂",0,true);
    else if(mode==2) api_err_invalid(&err,name,NULL,variant ? INT64_MIN : 42,false);
    else if(mode==3) api_err_required(&err,name);
    else api_err_conflict(&err,"first",name);
    assert(err.type==kErrorTypeValidation);
    uint64_t hash=0;for(const unsigned char *p=(const unsigned char *)err.msg;*p;p++)hash=hash*31+*p;
    if(i==0)expected=hash;assert(hash==expected);sum+=hash;api_clear_error(&err);
  }
  double ns=(double)(os_hrtime()-start)/loops;free(name);*checksum=sum;return ns;
}

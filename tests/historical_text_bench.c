// Production text/path exports; callbacks use bounded static output, excluding allocator CPU.
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
extern unsigned char *skipwhite(const unsigned char *),*skipwhite_len(const unsigned char *,size_t),*skipdigits(const unsigned char *),*skipbin(const unsigned char *),*skiphex(const unsigned char *),*skiptodigit(const unsigned char *),*skiptobin(const unsigned char *),*skiptohex(const unsigned char *),*skiptowhite(const unsigned char *);
extern unsigned char *reovim_text_skip_escaped(const unsigned char *);
extern void reovim_text_utflen(const unsigned char *,size_t,size_t *,size_t *);
extern intptr_t reovim_text_utf_index(const unsigned char *,size_t,size_t,bool);
extern int reovim_text_clusters(const unsigned char *,int,bool,bool (*)(int,int,int *),bool);
extern unsigned char *reovim_text_reverse_clusters(const unsigned char *,bool (*)(int,int,int *),bool,unsigned char *(*)(size_t));
extern unsigned char *reovim_text_escape(const unsigned char *,const unsigned char *,char,bool,bool (*)(const unsigned char *),bool (*)(int,int,int *),bool,unsigned char *(*)(size_t));
extern void reovim_text_str2nr(const unsigned char *,int *,int *,int,int64_t *,uint64_t *,int,bool,bool *);
extern int reovim_text_format_type(const unsigned char *);
extern int reovim_text_format_uint(const unsigned char **,uint32_t *,uint32_t,bool);
extern unsigned char *reovim_path_tail(const unsigned char *,uint32_t,int (*)(int));
extern void reovim_path_shorten_dir(unsigned char *,int,uint32_t,int (*)(int),bool (*)(int,int,int *),bool);
extern unsigned char *reovim_ex_range(const unsigned char *,int *,int);
extern unsigned char *reovim_ex_colon_white(const unsigned char *,bool);
static volatile uint64_t callbacks;static unsigned char output[4096];
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
__attribute__((noinline)) static bool breaks(int a,int b,int *s){(void)a;(void)s;callbacks++;return b!=0x301;}
__attribute__((noinline)) static unsigned char *alloc(size_t n){callbacks++;if(n>sizeof(output))__builtin_trap();return output;}
__attribute__((noinline)) static bool remove_slash(const unsigned char *p){callbacks++;return p[1]!=0;}
__attribute__((noinline)) static int alpha(int c){callbacks++;return (c>='A'&&c<='Z')||(c>='a'&&c<='z');}
static uint64_t digest(const unsigned char *p){uint64_t n=0;while(*p)n=n*101+*p++;return n;}
int main(void){
 unsigned char inputs[12][1024]={"","12345"," \\ a\tb", "ab한🙂é", "한🙂é", "-9223372036854775809","0xAB'CD","C:\\folder\\한글\\file.txt","/some/very/long/path/file","\xe2\x82","","/a\\/b/+2 : print"};
 memset(inputs[0],'a',512);inputs[0][512]=0;
 const char *names[]={"skipwhite","skipwhite_len","skipdigits","skipbin","skiphex","skiptodigit","skiptobin","skiptohex","skiptowhite","skip_escaped","utflen","utf_index","clusters","reverse","escape","str2nr","format_type","format_uint","path_tail","path_shorten","ex_range","ex_colon"};
 for(int k=0;k<12;k++)for(int fn=0;fn<22;fn++){
  const unsigned char *p=inputs[k];size_t len=strlen((const char *)p),n=len>100?10000:100000;uint64_t sum=0;callbacks=0;double t=now();
  for(size_t i=0;i<n;i++){
   switch(fn){
    case 0:sum+=skipwhite(p)-p;break;case 1:sum+=skipwhite_len(p,len)-p;break;
    case 2:sum+=skipdigits(p)-p;break;case 3:sum+=skipbin(p)-p;break;case 4:sum+=skiphex(p)-p;break;case 5:sum+=skiptodigit(p)-p;break;case 6:sum+=skiptobin(p)-p;break;case 7:sum+=skiptohex(p)-p;break;case 8:sum+=skiptowhite(p)-p;break;case 9:sum+=reovim_text_skip_escaped(p)-p;break;
    case 10:{size_t a=0,b=0;reovim_text_utflen(p,len,&a,&b);sum+=a+b;break;}
    case 11:sum+=(uint64_t)reovim_text_utf_index(p,len,(i%4)?len/2:1,i&1);break;
    case 12:sum+=reovim_text_clusters(p,(int)(len/2),i&1,breaks,false);break;
    case 13:sum+=digest(reovim_text_reverse_clusters(p,breaks,false,alloc));break;
    case 14:sum+=digest(reovim_text_escape(p,(const unsigned char *)"a\\",'\\',i&1,remove_slash,breaks,false,alloc));break;
    case 15:{int pre=0,l=0;int64_t a=0;uint64_t b=0;bool overflow=false;reovim_text_str2nr(p,&pre,&l,31,&a,&b,0,i&1,&overflow);sum+=(uint64_t)a+b+pre+l+overflow;break;}
    case 16:sum+=reovim_text_format_type(p);break;
    case 17:{const unsigned char *begin=(const unsigned char *)"123456",*q=begin;uint32_t value=0;sum+=reovim_text_format_uint(&q,&value,100000,i&1)+value+(q-begin);break;}
    case 18:sum+=reovim_path_tail(p,i&1?3:0,alpha)-p;break;
    case 19:{unsigned char buffer[1024];memcpy(buffer,p,len+1);reovim_path_shorten_dir(buffer,1,i&1?3:0,alpha,breaks,false);sum+=digest(buffer);break;}
    case 20:{int ctx=123;sum+=reovim_ex_range(p,i&1?&ctx:NULL,-1)-p;sum+=(unsigned)ctx;break;}
    default:sum+=reovim_ex_colon_white(p,i&1)-p;
   }
  }
  char name[80];snprintf(name,80,"%s_input%d",names[fn],k);printf("{\"case\":\"%s\",\"ns\":%.6f,\"iterations\":%zu,\"checksum\":%llu,\"callbacks\":%llu}\n",name,(now()-t)/n,n,(unsigned long long)sum,(unsigned long long)callbacks);
 }
}

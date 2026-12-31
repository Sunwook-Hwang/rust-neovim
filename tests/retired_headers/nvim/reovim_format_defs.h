#pragma once
#include <stdarg.h>
#include <stdint.h>
#include "nvim/reovim_text_defs.h"
typedef struct ReovimValueHost ReovimValueHost;
extern const ReovimValueHost reovim_value_host;
typedef struct ReovimMbyteHost ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
typedef struct ReovimAllocationHost ReovimAllocationHost;
extern const ReovimAllocationHost reovim_allocation_host;
typedef union ReovimFormatArgument { int64_t signed_value; uint64_t unsigned_value; double float_value; const void *pointer; } ReovimFormatArgument;
typedef struct ReovimFormatContext { va_list start, current; } ReovimFormatContext;
typedef struct ReovimFormatHost {
 uint8_t _unused;
} ReovimFormatHost;
extern const ReovimFormatHost reovim_format_host;
extern int reovim_vsnprintf_typval(char *,size_t,const char *,void *,typval_T *,const ReovimFormatHost *);
extern void reovim_format_select(void *,const char **,int *,int *,const char *,const ReovimFormatHost *);
extern int reovim_kv_do_printf(StringBuilder *,const char *,void *,const ReovimFormatHost *);
extern String reovim_arena_printf(Arena *,const char *,void *,const ReovimFormatHost *);
extern int reovim_snprintf_add(char *,size_t,const char *,void *,const ReovimFormatHost *);
extern size_t reovim_snprintf_safelen(char *,size_t,const char *,void *,const ReovimFormatHost *);

#pragma once
#include "nvim/reovim_garray_defs.h"
extern uint32_t reovim_mh_find_bucket(void *,const void *,size_t,unsigned,bool,const ReovimArrayHost *);
extern uint32_t reovim_mh_get(void *,const void *,size_t,unsigned,const ReovimArrayHost *);
extern uint32_t reovim_mh_get_u32(const void *,uint32_t);
extern void reovim_mh_rehash(void *,size_t,unsigned,const ReovimArrayHost *);
extern uint32_t reovim_mh_put(void *,const void *,size_t,unsigned,MHPutStatus *,const ReovimArrayHost *);
extern uint32_t reovim_mh_delete(void *,void *,size_t,unsigned,const ReovimArrayHost *);
extern void *reovim_map_ref(void *,const void *,size_t,unsigned,size_t,void *,const ReovimArrayHost *);
extern void *reovim_map_put_ref(void *,const void *,size_t,unsigned,size_t,const void *,void *,bool *,const ReovimArrayHost *);
extern void reovim_map_del(void *,void *,size_t,unsigned,size_t,void *,void *,const ReovimArrayHost *);

extern bool reovim_set_put(void *,const void *,size_t,unsigned,void *,const ReovimArrayHost *);
extern bool reovim_set_has(void *,const void *,size_t,unsigned,const ReovimArrayHost *);
extern const void *reovim_map_get(void *,const void *,size_t,unsigned,size_t,const void *,const ReovimArrayHost *);
extern void reovim_set_destroy(void *,const ReovimArrayHost *);
extern void reovim_map_destroy(void *,const ReovimArrayHost *);

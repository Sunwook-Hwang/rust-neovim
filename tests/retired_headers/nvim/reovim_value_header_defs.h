#pragma once
#ifdef NDEBUG
#define REOVIM_VALUE_HEADER_DEBUG false
#else
#define REOVIM_VALUE_HEADER_DEBUG true
#endif
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/eval/typval_defs.h"
extern void reovim_header_list_ref(list_T *list);
extern void reovim_header_list_result(typval_T *value,list_T *list);
extern VarLockStatus reovim_header_list_locked(const list_T *list);
extern void reovim_header_list_lock(list_T *list,VarLockStatus lock,bool debug);
extern void reovim_header_list_set_copyid(list_T *list,int copyid);
extern int reovim_header_list_length(const list_T *list);
extern int reovim_header_list_copyid(const list_T *list);
extern list_T * reovim_header_list_copy(const list_T *list);
extern int reovim_header_list_index(const list_T *list,int index);
extern bool reovim_header_list_watched(const list_T *list);
extern listitem_T * reovim_header_list_first(const list_T *list);
extern listitem_T * reovim_header_list_last(const list_T *list);
extern void reovim_header_dict_result(typval_T *value,dict_T *dict);
extern long reovim_header_dict_length(const dict_T *dict);
extern bool reovim_header_dict_watched(const dict_T *dict);
extern void reovim_header_blob_result(typval_T *value,blob_T *blob);
extern int reovim_header_blob_length(const blob_T *blob);
extern uint8_t reovim_header_blob_get(const blob_T *blob,int index);
extern void reovim_header_blob_set(blob_T *blob,int index,uint8_t byte);
extern void reovim_header_initialize(typval_T *value);
extern bool reovim_header_checked_float(const typval_T *value,float_T *output,void (*error)(void));
extern DictWatcher * reovim_header_watcher_node(QUEUE *node);
extern bool reovim_header_is_function(typval_T value);
extern size_t reovim_header_string_length(const typval_T *, bool debug);

#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimMbyteHost ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
typedef struct ReovimDateTimeHost {
 const ReovimEvaluatorHost *evaluator;
 const ReovimMbyteHost *mbyte;
 size_t tm_size,dst_offset;
} ReovimDateTimeHost;
extern const ReovimDateTimeHost reovim_datetime_host;
extern void reovim_f_strftime(const ReovimDateTimeHost *,typval_T *,typval_T *,void *);
extern void reovim_f_strptime(const ReovimDateTimeHost *,typval_T *,typval_T *,void *);

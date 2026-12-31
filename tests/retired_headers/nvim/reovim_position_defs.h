#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimPositionHost {
 const ReovimEvaluatorHost *evaluator;
 pos_T *result;
 void *const *current_window;
 const bool *visual_active;
 const pos_T *visual;
 size_t offsets[5],mark_number;
 char * (*line)(void *,linenr_T);
 int    (*line_length)(void *,linenr_T);
 const void * (*mark)(void *,void *,int);
 
} ReovimPositionHost;
extern const ReovimPositionHost reovim_position_host;
extern pos_T *reovim_var2fpos(const ReovimPositionHost *,const typval_T *,bool,int *,bool,win_T *);

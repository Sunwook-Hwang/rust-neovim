#pragma once
#include "nvim/reovim_buffer_builtin_defs.h"
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimPromptHost {
 const ReovimEvaluatorHost *evaluator;
 void **buffer,**window;
 size_t offsets[7];
 bool (*is_prompt)(void *);
 char *(*line)(void *,linenr_T);
 int (*append)(linenr_T,char *,colnr_T,bool);
 void (*appended)(linenr_T,linenr_T),(*clear_undo)(void *);
 const ReovimBufferBuiltinHost *lookup;
 const char *(*text)(void *);
} ReovimPromptHost;
extern const ReovimPromptHost reovim_prompt_host;
extern char *reovim_prompt_input(const ReovimPromptHost *host, buf_T *buf);
extern void reovim_prompt_submit(const ReovimPromptHost *host);
extern bool reovim_prompt_interrupt(const ReovimPromptHost *host);

extern void reovim_f_prompt_getprompt(const ReovimPromptHost *,typval_T *,typval_T *);
extern void reovim_f_prompt_getinput(const ReovimPromptHost *,typval_T *,typval_T *);

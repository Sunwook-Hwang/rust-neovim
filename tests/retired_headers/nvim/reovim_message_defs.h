#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimMessageHost {
 const ReovimEvaluatorHost *evaluator;
 int *did_emsg;
 const int *called_emsg;
 const bool *force_abort,*did_output;
 int *highlight,commands[5];
 bool *skip_verbose;
} ReovimMessageHost;
extern const ReovimMessageHost reovim_message_host;
extern void reovim_message_echo(const ReovimMessageHost *host, exarg_T *eap);
extern void reovim_message_execute(const ReovimMessageHost *host, exarg_T *eap);
extern void reovim_message_highlight(const ReovimMessageHost *host, exarg_T *eap);
extern int reovim_message_highlight_id(const ReovimMessageHost *host);
extern void reovim_message_last_set(const ReovimMessageHost *host, sctx_T script_ctx);

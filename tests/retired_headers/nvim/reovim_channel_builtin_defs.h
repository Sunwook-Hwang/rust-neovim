#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimSystemHost ReovimSystemHost;
extern const ReovimSystemHost reovim_system_host;
#include "nvim/channel_defs.h"
#include "nvim/os/pty_proc.h"
typedef struct ReovimChannelBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 const ReovimSystemHost *system;
 bool unix;
 size_t offsets[7];
 int parts[5],pty_type;
 Callback *print_callback;
} ReovimChannelBuiltinHost;
extern const ReovimChannelBuiltinHost reovim_channel_builtin_host;
extern void reovim_f_chanclose(const ReovimChannelBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_chansend(const ReovimChannelBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_jobpid(const ReovimChannelBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_jobresize(const ReovimChannelBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_jobstop(const ReovimChannelBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_sockconnect(const ReovimChannelBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_stdioopen(const ReovimChannelBuiltinHost *,typval_T *,typval_T *);

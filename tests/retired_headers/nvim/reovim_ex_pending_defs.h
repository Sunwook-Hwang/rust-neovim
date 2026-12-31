#pragma once
#include "nvim/reovim_ex_lifecycle_defs.h"
typedef struct ReovimExPendingHost {
 const ReovimExLifecycleHost *lifecycle;
 const char *(*interrupt_message)(void);
 bool (*errors_throw)(void);
 char *(*return_command)(void *);
 void (*format)(char *,size_t,const char *,const char *);
} ReovimExPendingHost;
extern const ReovimExPendingHost reovim_ex_pending_host;
extern bool reovim_cause_errthrow(const char *,bool,bool,bool,bool *,const ReovimExPendingHost *);
extern void reovim_report_pending(int,int,void *,const ReovimExPendingHost *);
extern void reovim_report_make_pending(int,void *,const ReovimExPendingHost *);
extern void reovim_report_resume_pending(int,void *,const ReovimExPendingHost *);
extern void reovim_report_discard_pending(int,void *,const ReovimExPendingHost *);

#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct ReovimCaptureHost {
 const ReovimEvaluatorHost *evaluator;
 int *message_silent,*error_silent;
 bool *error_no_redirect,*redirect_off;
 garray_T **capture;
 int *column;
} ReovimCaptureHost;
extern const ReovimCaptureHost reovim_capture_host;
extern void reovim_execute_common(const ReovimCaptureHost *,typval_T *,typval_T *,int);
extern void reovim_f_execute(const ReovimCaptureHost *,typval_T *,typval_T *);

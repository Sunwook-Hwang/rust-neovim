#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_options_defs.h"
typedef struct ReovimInputBufferHost ReovimInputBufferHost;
extern const ReovimInputBufferHost reovim_input_buffer_host;
typedef struct ReovimEvaluatorInputHost {
 const ReovimEvaluatorHost *evaluator;
 const ReovimOptionHost *options;
 const ReovimInputBufferHost *buffer;
 garray_T *saved;
 bool *secret;
 int *stars;
 const OptInt *verbose;
 int *row;
 const int *rows;
 int *lines_left,*scroll;
 const int *command_row,*mouse_row;
} ReovimEvaluatorInputHost;
extern const ReovimEvaluatorInputHost reovim_evaluator_input_host;
extern void reovim_f_input(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);
extern void reovim_f_inputdialog(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);
extern void reovim_f_inputsecret(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);
extern void reovim_f_inputlist(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);
extern void reovim_f_inputsave(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);
extern void reovim_f_inputrestore(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);
extern void reovim_f_feedkeys(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);
extern void reovim_f_fnameescape(const ReovimEvaluatorInputHost *,typval_T *,typval_T *);

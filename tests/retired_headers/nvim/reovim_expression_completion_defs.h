#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef struct {
 const ReovimEvaluatorHost *evaluator;
 size_t context_offset,pattern_offset;
 int commands[3],contexts[7],expression_commands[5];
} ReovimExpressionCompletionHost;
extern const ReovimExpressionCompletionHost reovim_expression_completion_host;
extern void reovim_expression_context(const ReovimExpressionCompletionHost *,expand_T *,char *,cmdidx_T);

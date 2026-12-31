#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_builtin_defs.h"
#include "nvim/reovim_text_defs.h"
typedef struct ReovimMbyteHost ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
#include "nvim/normal_defs.h"
#include "nvim/register_defs.h"
typedef struct ReovimRegionBuiltinHost {
 const ReovimEvaluatorHost *evaluator;const ReovimBuiltinHost *builtins;const ReovimTextHost *text;const ReovimMbyteHost *mbyte;
 buf_T **buffer;win_T *const *window;TriState *virtual_mode;const char *const *selection;
 size_t offsets[3];
} ReovimRegionBuiltinHost;

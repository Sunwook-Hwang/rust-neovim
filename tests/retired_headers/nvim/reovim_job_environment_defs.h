#pragma once
#include "nvim/reovim_environment_defs.h"
typedef struct ReovimJobEnvironmentHost {
 const ReovimEvaluatorHost *evaluator;const ReovimEnvironmentHost *environment;
 const char *const *ignored,*const *required;const int *truecolor;bool microsoft;
} ReovimJobEnvironmentHost;

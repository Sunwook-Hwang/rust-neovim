#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/event/loop.h"
#include "nvim/event/defs.h"
typedef struct ReovimWaitBuiltinHost {
 const ReovimEvaluatorHost *evaluator;
 Loop *loop_pointer;
 MultiQueue *const *events;
 const bool *closing;
 size_t watcher_size,watcher_events;
 const int *called_emsg;
 bool *got_int;
} ReovimWaitBuiltinHost;

#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/channel_defs.h"
#include "nvim/event/proc.h"
typedef struct ReovimJobWaitHost {
 const ReovimEvaluatorHost *evaluator;
 size_t offsets[4];int process_type;MultiQueue *const *main_events;
} ReovimJobWaitHost;

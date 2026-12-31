#pragma once
typedef struct ReovimInputBufferHost ReovimInputBufferHost;
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/event/defs.h"
typedef struct {
 const ReovimInputBufferHost *buffers;
 const ReovimValueHost *values;
 const ReovimEvaluatorHost *evaluator;
 MultiQueue *const *events;
 const int *typeahead_length, *typeahead_change, *redraw;
 const bool *wait_return;
 const int *mode;
 const bool *interrupted;
 const TriState *virtual_operation;
 const bool *visual_active, *visual_select;
 const int *visual_mode;
 const bool *finish_operation;
 const int *restart_visual_select;
 const bool *ex_mode;
 const int *motion_force, *restart_edit;
 buf_T *const *buffer;
 size_t terminal_offset;
 char *previous_mode;
 const int *global_busy;
 const bool *debug_mode;
 bool *was_safe;
 int event_key, mode_changed_event, safe_state_event;
 unsigned virtual_all, virtual_block, virtual_insert;
 void (*log_safe_transition)(bool), (*log_safe_reset)(const char *);
 void (*log_key_name)(const char *);
} ReovimStateHost;
extern const ReovimStateHost reovim_state_host;

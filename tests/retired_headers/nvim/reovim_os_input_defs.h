#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "nvim/reovim_input_buffer_defs.h"
#include "nvim/reovim_input_state_defs.h"
#include "nvim/event/rstream.h"
typedef struct { int count, code, grid, column, row; uint64_t time; } ReovimMouseClicks;
typedef struct {
 const ReovimInputBufferHost *buffers;
 const ReovimStateHost *state;
 RStream *stream;
 const bool *stream_closed;
 bool *used_stdin;
 Loop *loop_state;
 char *buffer;
 size_t capacity;
 char **read, **write;
 bool *eof, *blocking;
 int *hold_time, *hold_changed;
 const int64_t *hold_option;
 const int *mapped_control_c;
 size_t buffer_mapped_offset;
 bool *interrupt_control_c;
 const bool *silent;
 bool *hold_triggered;
 int hold_events[2];
 int *breakcheck_counter;
 uint64_t *current_ui;
 ReovimMouseClicks *mouse_state;
 const int64_t *mouse_time;
 int mouse_ranges[3][2], mouse_move, mouse_clicks[5];
 uint8_t click_modifiers[3];
 int input_flags;
 uint8_t key_bytes[5];
 const int *columns, *rows;
 const int *profiling;
 MultiQueue *const *blocking_events;
 int *event_index;
 uint8_t event_key[3];
 uint64_t *profile_input_wait,*profile_total_wait;
} ReovimOsInputHost;
extern const ReovimOsInputHost reovim_os_input_host;

extern uint64_t reovim_profile_input_wait_time,reovim_profile_wait_time;

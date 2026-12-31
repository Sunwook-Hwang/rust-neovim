#pragma once
#include <stddef.h>
#include <stdbool.h>
#include <stdint.h>
#include <uv.h>
#include "nvim/reovim_allocation_defs.h"
typedef struct {
 const ReovimAllocationHost *allocation;
 size_t loop_uv;
 size_t loop_events;
 size_t handle_data;
 size_t time_events;
 int run_default;
 bool exitfree;
} ReovimEventRuntimeHost;
extern const ReovimEventRuntimeHost reovim_event_runtime_host;

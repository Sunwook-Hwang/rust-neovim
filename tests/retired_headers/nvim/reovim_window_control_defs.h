#pragma once
#include "nvim/reovim_window_defs.h"
#include "nvim/reovim_command_boundary_defs.h"
typedef struct ReovimWindowControlHost {
 const ReovimWindowHost *windows;
 const ReovimCommandBoundaryHost *commandline;
} ReovimWindowControlHost;
extern const ReovimWindowControlHost reovim_window_control_host;

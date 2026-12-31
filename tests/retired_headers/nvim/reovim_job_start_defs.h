#pragma once
typedef struct ReovimSystemHost ReovimSystemHost;
extern const ReovimSystemHost reovim_system_host;
#include "nvim/reovim_job_environment_defs.h"
typedef struct ReovimJobStartHost {
 const ReovimEvaluatorHost *evaluator;const ReovimSystemHost *system;const ReovimJobEnvironmentHost *environment;
 buf_T *const *buffer;win_T *const *window;size_t offsets[13];bool microsoft;int events[2];
 char *name_buffer;size_t name_size;char *io;size_t io_size;
} ReovimJobStartHost;

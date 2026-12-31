#pragma once
#include "nvim/api/private/dispatch.h"
#ifndef REOVIM_FWD_API_HELPERS_HOST
#define REOVIM_FWD_API_HELPERS_HOST
typedef struct ReovimApiHelpersHost ReovimApiHelpersHost;
extern const ReovimApiHelpersHost reovim_api_helpers_host;
#endif
typedef struct { const ReovimApiHelpersHost *helpers;const MsgpackRpcRequestHandler *methods;size_t method_count;const uint8_t *positions;const uint16_t (*ranges)[128][2];size_t lengths; } ReovimApiDispatchHost;
extern const ReovimApiDispatchHost reovim_api_dispatch_host;
MsgpackRpcRequestHandler reovim_api_dispatch_native(const char *,size_t,Error *);

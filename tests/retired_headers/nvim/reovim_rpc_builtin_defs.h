#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/reovim_provider_defs.h"
typedef struct ReovimAllocationHost ReovimAllocationHost;
extern const ReovimAllocationHost reovim_allocation_host;
#include "nvim/api/private/dispatch.h"
#include "nvim/channel_defs.h"
typedef struct ReovimRpcBuiltinHost {
 const ReovimEvaluatorHost *evaluator;const ReovimProviderHost *provider;const ReovimAllocationHost *allocation;
 uint64_t internal_id;
} ReovimRpcBuiltinHost;

typedef struct ReovimServerBuiltinHost {
 const ReovimRpcBuiltinHost *rpc;
} ReovimServerBuiltinHost;

#pragma once
#include "nvim/reovim_allocation_defs.h"
#include "nvim/reovim_event_runtime_defs.h"
#include "nvim/reovim_packer_defs.h"
#ifndef REOVIM_FWD_UNPACKER_HOST
#define REOVIM_FWD_UNPACKER_HOST
typedef struct ReovimUnpackerHost ReovimUnpackerHost;
extern const ReovimUnpackerHost reovim_unpacker_host;
#endif
#include "nvim/reovim_rstream_defs.h"
#include "nvim/reovim_wstream_defs.h"
#include "nvim/channel.h"
typedef Dict ReovimRpcDict;
typedef struct {
 const ReovimWStreamHost *wstream;
 Loop *main_loop;
} ReovimRpcChannelHost;
extern const ReovimRpcChannelHost reovim_rpc_channel_host;

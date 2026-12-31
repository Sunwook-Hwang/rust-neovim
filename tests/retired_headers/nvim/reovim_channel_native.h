#pragma once
#include "nvim/channel.h"
Channel *reovim_channel_find_native(uint64_t);
void reovim_channel_incref_native(Channel *);
void reovim_channel_decref_native(Channel *);
bool reovim_channel_close_native(uint64_t,ChannelPart,const char **);
void reovim_channel_info_changed_native(Channel *,bool);
void reovim_channel_each_native(void (*)(Channel *,void *),void *);
void reovim_channel_from_connection_native(SocketWatcher *);
void reovim_channel_reader_free_native(CallbackReader *);
void reovim_channel_create_event_native(Channel *,const char *);
void reovim_channel_terminal_alloc_native(buf_T *,Channel *);
bool reovim_channel_job_running_native(uint64_t);
size_t reovim_channel_send_native(uint64_t,char *,size_t,bool,const char **);
Dict reovim_channel_info_native(uint64_t,Arena *);
Array reovim_channel_all_info_native(Arena *);
Channel *reovim_channel_job_start_native(char **,const char *,CallbackReader,CallbackReader,Callback,bool,bool,bool,bool,ChannelStdinMode,const char *,uint16_t,uint16_t,dict_T *,varnumber_T *);
uint64_t reovim_channel_from_stdio_native(bool,CallbackReader,const char **);

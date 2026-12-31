#pragma once
struct ReovimExtmarkHost;
#include "nvim/reovim_register_controller_defs.h"
#ifndef REOVIM_FWD_STORAGE_CHANGE_HOSTS
#define REOVIM_FWD_STORAGE_CHANGE_HOSTS
typedef struct ReovimStorageChangeHost ReovimStorageChangeHost;
typedef struct ReovimStorageNotifyHost ReovimStorageNotifyHost;
typedef struct ReovimStorageOpenHost ReovimStorageOpenHost;
extern const ReovimStorageChangeHost reovim_storage_change_host;
extern const ReovimStorageNotifyHost reovim_storage_notify_host;
extern const ReovimStorageOpenHost reovim_storage_open_host;
#endif
#include "nvim/reovim_mark_defs.h"
typedef struct ReovimInsertTextHost ReovimInsertTextHost;
typedef unsigned char ReovimRegisterPutHost;  // address token (batch 24 z1)
extern const ReovimRegisterPutHost reovim_register_put_host;
void reovim_do_put(int,yankreg_T *,Direction,int,int,const ReovimRegisterPutHost *);

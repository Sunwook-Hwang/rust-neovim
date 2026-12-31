#pragma once
#include "nvim/reovim_ex_operation_defs.h"
#include "nvim/reovim_ex_setting_defs.h"
typedef struct {
 const ReovimExRangeHost *range;
 const ReovimExOperationHost *operations;
 const ReovimExSettingHost *settings;
 const size_t *offsets;
 const int *ids;
 char **shada;
 bool *recovery;
 const int *autowrite;
 const bool *exmode;
 char *const *cpoptions;
 uint8_t alternate_read;
 bool *pressed_return;
 int (*shada_write)(const char *,bool);
 bool (*changed)(buf_T *,int);
 void (*recover)(bool);
 void (*bang)(int,exarg_T *,bool,bool,bool);
 int (*save)(int32_t,int32_t);
 int (*check_name)(void);
 buf_T *(*alternate)(char *,char *,int32_t);
 char *(*line)(int32_t);
 int (*save_delete)(int32_t,int32_t);
 int (*delete)(int32_t);
 void (*deleted_mark)(int32_t,int);
 int (*compare_name)(const char *,const char *);
 bool (*other_file)(char *);
 bool (*can_change)(int);
 bool (*prompt)(buf_T *);
 void (*edit)(exarg_T *,win_T *);
} ReovimExFileHost;
extern const ReovimExFileHost reovim_ex_file_host;
extern bool reovim_ex_other_file(int,char *,const ReovimExFileHost *);
extern bool reovim_get_pressedreturn(const ReovimExFileHost *);
extern void reovim_set_pressedreturn(bool,const ReovimExFileHost *);
extern void reovim_ex_shada(exarg_T *,const ReovimExFileHost *);
extern void reovim_ex_recover(exarg_T *,const ReovimExFileHost *);
extern void reovim_ex_read(exarg_T *,const ReovimExFileHost *);
extern void reovim_ex_edit(exarg_T *,const ReovimExFileHost *);
extern void reovim_ex_swapname(exarg_T *,const ReovimExFileHost *);

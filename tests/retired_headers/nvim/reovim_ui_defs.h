#pragma once
#include "nvim/ui_defs.h"
#include "nvim/memory_defs.h"
#include "nvim/reovim_window_defs.h"
struct ReovimLuaRuntimeHost;
struct ReovimMessageCoreHost;
typedef Dict ReovimUiDict;
typedef struct ReovimUiHost {
 const struct ReovimCursorShapeHost *shape;
 RemoteUI **clients;
 size_t *count;
 bool *extensions;
 const struct ReovimLuaRuntimeHost *lua_runtime;
 const struct ReovimMessageCoreHost *messages;
} ReovimUiHost;
extern const ReovimUiHost reovim_ui_host;

void reovim_do_autocmd_uienter_all(const ReovimUiHost *);
void reovim_free_ui_event_callback(void *,const ReovimUiHost *);
size_t reovim_ui_active(const ReovimUiHost *);
bool reovim_ui_can_attach_more(const ReovimUiHost *);
bool reovim_ui_has(int,const ReovimUiHost *);
void reovim_ui_check_cursor_grid(int,const ReovimUiHost *);
int reovim_ui_current_col(const ReovimUiHost *);
int reovim_ui_current_row(const ReovimUiHost *);
void reovim_ui_cursor_goto(int,int,const ReovimUiHost *);
void reovim_ui_cursor_shape(const ReovimUiHost *);
void reovim_ui_busy_start(const ReovimUiHost *);
void reovim_ui_busy_stop(const ReovimUiHost *);
void reovim_ui_default_colors_set(const ReovimUiHost *);
void reovim_ui_may_set_default_colors(const ReovimUiHost *);
void reovim_ui_mode_info_set(const ReovimUiHost *);
void reovim_ui_init(const ReovimUiHost *);
void reovim_ui_refresh_event(void **,const ReovimUiHost *);
void reovim_ui_schedule_refresh(const ReovimUiHost *);
void reovim_ui_attach_error(uint32_t,const char *,const char *,const ReovimUiHost *);

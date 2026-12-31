#pragma once
#include "nvim/ui_defs.h"
#include "nvim/reovim_highlight_group_boundary_defs.h"
#ifndef REOVIM_FWD_DECOR_PROVIDER_HOST
#define REOVIM_FWD_DECOR_PROVIDER_HOST
typedef struct ReovimDecorProviderHost ReovimDecorProviderHost;
extern const ReovimDecorProviderHost reovim_decor_provider_host;
#endif
typedef struct {
 uint64_t masks[32];
 bool (*convert_cterm)(Dict(highlight_cterm) *,Dict,Error *);
 void (*error)(Error *,int,const char *,const char *);
} ReovimHighlightDictionaryHost;
typedef struct ReovimHighlightCoreHost {
 const ReovimAllocationHost *allocation;const ReovimArrayHost *arrays;
 const ReovimHighlightGroupBoundaryHost *groups;const ReovimDecorProviderHost *providers;
 const ReovimHighlightDictionaryHost *dictionary;
 Set(HlEntry) *entries;Map(uint64_t,int) *combine,*blend,*through;Set(cstr_t) *urls;
 Map(ColorKey,ColorItem) *namespace_colors;PMap(int) *namespace_attrs;
 bool *active,*recursive;int *namespace_recursive;
 int *attributes,*last_attributes,**active_attributes;const char *const *names;
 int count,max_entries,constants[6];const int *ns_fast;int *ns_win;const int *ns_global;
 int *ns_active;bool *need_changed;void **current_window;const OptInt *popup_blend;
 bool *redraw_popup;size_t window_offsets[13];
 void (*define)(int,HlAttrs,HlAttrs,Array);
 void (*remote_define)(void *,Integer,HlAttrs,HlAttrs,Array);
 void (*remote_group)(void *,String,Integer);
 void (*invalid_attribute)(Error *,Integer);
 bool (*convert_definition)(void *,Dict,Error *);
 const char *too_many_text;
} ReovimHighlightCoreHost;
extern const ReovimHighlightCoreHost reovim_highlight_core_host;
void reovim_hlcore_hl_inspect_impl(Array *arr,int attr,Arena *arena,const ReovimHighlightCoreHost *host);
size_t reovim_hlcore_hl_inspect_size(int attr,const ReovimHighlightCoreHost *host);
Array reovim_hlcore_hl_inspect(int attr,Arena *arena,const ReovimHighlightCoreHost *host);
int reovim_hlcore_object_to_color(Object val,char *key,bool rgb,Error *err,const ReovimHighlightCoreHost *host);
HlAttrs reovim_hlcore_dict2hlattrs(Dict(highlight) *dict,bool use_rgb,int *link_id,HlAttrs *base,Error *err,const ReovimHighlightCoreHost *host);
void reovim_hlcore_hlattrs2dict(Dict *hl,Dict *hl_attrs,HlAttrs ae,bool use_rgb,bool short_keys,const ReovimHighlightCoreHost *host);
Dict reovim_hlcore_hl_get_attr_by_id(Integer attr_id,Boolean rgb,Arena *arena,Error *err,const ReovimHighlightCoreHost *host);
HlAttrs reovim_hlcore_syn_attr2entry(int attr,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_blend_attrs(int back_attr,int front_attr,bool *through,const ReovimHighlightCoreHost *host);
HlAttrs reovim_hlcore_get_colors_force(HlAttrs attrs,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_combine_attr(int char_attr,int prim_attr,const ReovimHighlightCoreHost *host);
void reovim_hlcore_hl_invalidate_blends(const ReovimHighlightCoreHost *host);
void reovim_hlcore_clear_hl_tables(bool reinit,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_get_term_attr(HlAttrs *aep,const ReovimHighlightCoreHost *host);
const char * reovim_hlcore_hl_get_url(uint32_t index,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_add_url(int attr,const char *url,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_get_underline(const ReovimHighlightCoreHost *host);
int reovim_hlcore_win_bg_attr(win_T *wp,const ReovimHighlightCoreHost *host);
void reovim_hlcore_update_ns_hl(int ns_id,const ReovimHighlightCoreHost *host);
void reovim_hlcore_update_window_hl(win_T *wp,bool invalid,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_apply_winblend(int winbl,int attr,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_get_ui_attr(int ns_id,int idx,int final_id,bool optional,const ReovimHighlightCoreHost *host);
bool reovim_hlcore_hl_ns_get_attrs(int ns_id,int hl_id,bool *optional,HlAttrs *attrs,const ReovimHighlightCoreHost *host);
bool reovim_hlcore_win_check_ns_hl(win_T *wp,const ReovimHighlightCoreHost *host);
bool reovim_hlcore_hl_check_ns(const ReovimHighlightCoreHost *host);
int reovim_hlcore_ns_get_hl(NS *ns_hl,int hl_id,bool link,bool nodefault,const ReovimHighlightCoreHost *host);
void reovim_hlcore_ns_hl_def(NS ns_id,int hl_id,HlAttrs attrs,int link_id,Dict(highlight) *dict,const ReovimHighlightCoreHost *host);
int reovim_hlcore_hl_get_syn_attr(int ns_id,int idx,HlAttrs at_en,const ReovimHighlightCoreHost *host);
void reovim_hlcore_ui_send_all_hls(RemoteUI *ui,const ReovimHighlightCoreHost *host);
int reovim_hlcore_get_attr_entry(HlEntry entry,const ReovimHighlightCoreHost *host);
bool reovim_hlcore_highlight_use_hlstate(const ReovimHighlightCoreHost *host);
void reovim_hlcore_highlight_init(const ReovimHighlightCoreHost *host);

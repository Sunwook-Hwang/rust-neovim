#pragma once
#include "nvim/autocmd.h"
typedef struct {

} ReovimAutocmdMetadataHost;
extern const ReovimAutocmdMetadataHost reovim_autocmd_metadata_host;
event_T reovim_autocmd_event_parse(const char *start, char **end,const ReovimAutocmdMetadataHost *);
event_T reovim_autocmd_event_string(String str,const ReovimAutocmdMetadataHost *);
const char *reovim_autocmd_event_name(event_T event,const ReovimAutocmdMetadataHost *);
bool reovim_autocmd_event_ignored(event_T event, char *ei,const ReovimAutocmdMetadataHost *);
int reovim_autocmd_check_ignored(char *ei,const ReovimAutocmdMetadataHost *);
size_t reovim_autocmd_pattern_span(const char *pat, const char **start,const ReovimAutocmdMetadataHost *);
bool reovim_autocmd_local_pattern(const char *pat, int patlen,const ReovimAutocmdMetadataHost *);
int reovim_autocmd_local_number(const char *pat, int patlen,const ReovimAutocmdMetadataHost *);
void reovim_autocmd_normalize(char *dest, const char *pat, int patlen, int buflocal_nr,const ReovimAutocmdMetadataHost *);
bool reovim_autocmd_flag(bool *flag, char **cmd_ptr, char *pattern, int len,const ReovimAutocmdMetadataHost *);
bool reovim_autocmd_nomodeline(char **argp,const ReovimAutocmdMetadataHost *);
bool reovim_autocmd_supported(const char *const event,const ReovimAutocmdMetadataHost *);

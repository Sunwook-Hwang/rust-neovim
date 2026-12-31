#pragma once
#include "nvim/grid_defs.h"
#include "nvim/buffer_defs.h"
#ifndef REOVIM_FWD_DECORATION_HOST
#define REOVIM_FWD_DECORATION_HOST
typedef struct ReovimDecorationHost ReovimDecorationHost;
extern const ReovimDecorationHost reovim_decoration_host;
#endif
#include "nvim/reovim_options_defs.h"
#include "nvim/reovim_regex_defs.h"
#include "nvim/reovim_shaping_indent_defs.h"
#include "nvim/reovim_highlight_core_defs.h"
struct ReovimUiHost;
typedef struct ReovimGridHost {
 size_t *size;schar_T **chars;sattr_T **attrs;colnr_T **vcols;void **scratch;
 ScreenGrid **grid;int *row,*col,*max,*first,*last,*clear,*bg,*clear_attr,*flags;
 const bool *full_screen;const unsigned *debug;unsigned invalid,nodelta;
 const bool *exmode;int rightleft,wrap,inc_vcol;ScreenGrid *default_grid;
 const ReovimAllocationHost *allocation;
 uint32_t (*glyph_insert)(const char *,size_t);const char *(*glyph_at)(uint32_t);
 size_t (*glyph_count)(void);void (*glyph_clear)(void);
 void (*scroll)(int64_t,int64_t,int64_t,int64_t,int64_t,int64_t,int64_t);
 
 const int *arabic,*bidi;const ReovimOptionHost *options;const ReovimRegexHost *regex;const ReovimArabicHost *arabic_host;bool (*first_break)(int,int);int *last_handle;const ReovimHighlightCoreHost *highlight;
 const ReovimWindowHost *windows;size_t win_offsets[11],config_offsets[10],line_size;
 const bool *resizing;void (*resize)(int64_t,int64_t,int64_t);
 ScreenGrid *message_grid;void (*glyph_destroy)(void);
 int **default_hl;int border_hl[2];const ReovimDecorationHost *decoration;
 const struct ReovimUiHost *ui;
} ReovimGridHost;
extern const ReovimGridHost reovim_grid_host;
schar_T reovim_grid_schar_from_char(int c,const ReovimGridHost *host);
void reovim_grid_linecopy(ScreenGrid *grid,int to,int from,int col,int width,const ReovimGridHost *host);
void reovim_grid_grid_del_lines(ScreenGrid *grid,int row,int line_count,int end,int col,int width,const ReovimGridHost *host);
void reovim_grid_grid_ins_lines(ScreenGrid *grid,int row,int line_count,int end,int col,int width,const ReovimGridHost *host);
void reovim_grid_grid_free(ScreenGrid *grid,const ReovimGridHost *host);
void reovim_grid_grid_alloc(ScreenGrid *grid,int rows,int columns,bool copy,bool valid,const ReovimGridHost *host);
void reovim_grid_grid_put_linebuf(ScreenGrid *grid,int row,int coloff,int col,int endcol,int clear_width,int bg_attr,int clear_attr,colnr_T last_vcol,int flags,const ReovimGridHost *host);
int reovim_grid_grid_char_needs_redraw(ScreenGrid *grid,int col,size_t off_to,int cols,const ReovimGridHost *host);
void reovim_grid_grid_clear(GridView *grid,int start_row,int end_row,int start_col,int end_col,int attr,const ReovimGridHost *host);
void reovim_grid_grid_line_flush_if_valid_row(const ReovimGridHost *host);
void reovim_grid_grid_line_flush(const ReovimGridHost *host);
void reovim_grid_linebuf_mirror(int *firstp,int *lastp,int *clearp,int width,const ReovimGridHost *host);
void reovim_grid_grid_line_mirror(int width,const ReovimGridHost *host);
void reovim_grid_grid_line_cursor_goto(int col,const ReovimGridHost *host);
void reovim_grid_grid_line_clear_end(int start_col,int end_col,int bg_attr,int clear_attr,const ReovimGridHost *host);
int reovim_grid_grid_line_fill(int start_col,int end_col,schar_T sc,int attr,const ReovimGridHost *host);
void reovim_grid_grid_line_put_schar(int col,schar_T schar,int attr,const ReovimGridHost *host);
schar_T reovim_grid_grid_line_getchar(int col,int *attr,const ReovimGridHost *host);
void reovim_grid_screengrid_line_start(ScreenGrid *grid,int row,int col,const ReovimGridHost *host);
void reovim_grid_grid_line_start(GridView *view,int row,const ReovimGridHost *host);
schar_T reovim_grid_grid_getchar(ScreenGrid *grid,int row,int col,int *attrp,const ReovimGridHost *host);
bool reovim_grid_grid_invalid_row(ScreenGrid *grid,int row,const ReovimGridHost *host);
void reovim_grid_grid_invalidate(ScreenGrid *grid,const ReovimGridHost *host);
void reovim_grid_grid_clear_line(ScreenGrid *grid,size_t off,int width,bool valid,const ReovimGridHost *host);
void reovim_grid_schar_get_first_two_codepoints(schar_T sc,int *c0,int *c1,const ReovimGridHost *host);
bool reovim_grid_schar_in_arabic_block(schar_T sc,const ReovimGridHost *host);
char reovim_grid_schar_get_ascii(schar_T sc,const ReovimGridHost *host);
int reovim_grid_schar_get_first_codepoint(schar_T sc,const ReovimGridHost *host);
char reovim_grid_schar_get_first_byte(schar_T sc,const ReovimGridHost *host);
size_t reovim_grid_schar_len(schar_T sc,const ReovimGridHost *host);
size_t reovim_grid_schar_get_adv(char **buf_out,schar_T sc,const ReovimGridHost *host);
size_t reovim_grid_schar_get(char *buf_out,schar_T sc,const ReovimGridHost *host);
bool reovim_grid_schar_high(schar_T sc,const ReovimGridHost *host);
void reovim_grid_schar_cache_clear(const ReovimGridHost *host);
bool reovim_grid_schar_cache_clear_if_full(const ReovimGridHost *host);
schar_T reovim_grid_schar_from_buf(const char *buf,size_t len,const ReovimGridHost *host);
schar_T reovim_grid_schar_from_str(const char *str,const ReovimGridHost *host);
ScreenGrid * reovim_grid_grid_adjust(GridView *grid,int *row_off,int *col_off,const ReovimGridHost *host);
void reovim_grid_grid_assign_handle(ScreenGrid *grid,const ReovimGridHost *host);
int reovim_grid_grid_line_puts(int col,const char *text,int textlen,int attr,const ReovimGridHost *host);
void reovim_grid_line_do_arabic_shape(schar_T *buf,int cols,const ReovimGridHost *host);
int reovim_grid_schar_cells(schar_T sc,const ReovimGridHost *host);
win_T * reovim_grid_get_win_by_grid_handle(handle_T handle,const ReovimGridHost *host);
void reovim_grid_grid_draw_border(ScreenGrid *grid,WinConfig *config,int *adj,int winbl,int *hl_attr,const ReovimGridHost *host);
int reovim_grid_get_bordertext_col(int total_col,int text_width,AlignTextPos align,const ReovimGridHost *host);
void reovim_grid_grid_draw_bordertext(VirtText vt,int col,int winbl,const int *hl_attr,BorderTextType bt,int overflow,const ReovimGridHost *host);
void reovim_grid_win_grid_alloc(win_T *wp,const ReovimGridHost *host);
void reovim_grid_grid_free_all_mem(const ReovimGridHost *host);

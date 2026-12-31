// Call four production rendering entries directly; native callbacks are controlled stubs.
#include "nvim/reovim_ui_defs.h"
#include "nvim/drawline.h"
#include "nvim/reovim_drawline_defs.h"
/* NATIVE_LINE_VARS */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
extern int reovim_line_putchar(void *, const char **, schar_T *, int, int, const ReovimLineHost *);
extern void reovim_win_line_start(void *, void *, const ReovimLineHost *);
extern void reovim_draw_col_fill(void *, schar_T, int, sattr_T, const ReovimLineHost *);
extern void reovim_ui_call_event(char *, Array, const ReovimUiHost *);
static volatile uint64_t log_calls;
static __attribute__((noinline)) void log_event(const char *name) { (void)name; log_calls++; }
static volatile uint64_t cells_calls, length_calls, cell_calls;
static void unused(void) { assert(0); }
static __attribute__((noinline)) int cells(const char *s) { (void)s; cells_calls++; return 1; }
static __attribute__((noinline)) int length(const char *s) { (void)s; length_calls++; return 1; }
static __attribute__((noinline)) schar_T cell(const char *s, int *character) {
  cell_calls++; *character=(unsigned char)*s;
  schar_T result=0; memcpy(&result,s,1); return result;
}
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC,&t); return t.tv_sec+t.tv_nsec/1e9; }
int main(void) {
  ReovimLineHost h={0};
/* LINE_CALLBACKS */
  h.text_cells=cells;h.cluster_length=length;h.cluster_cell=cell;
  const char input[]="abcdefgh";
  uint64_t checksum=0;
  const uint64_t iterations=10000000;
  double start=now();
  for(uint64_t i=0;i<iterations;i++) {
    const char *source=input+(i&7);
    schar_T destination[2]={1,0};
    int width=reovim_line_putchar(NULL,&source,destination,(i&1)+1,0,&h);
    assert(width==1 && source==input+(i&7)+1);
    checksum+=destination[0]+destination[1];
  }
  printf("{\"iterations\":%llu,\"ns_per_call\":%.6f,\"text_cells_calls\":%llu,\"cluster_length_calls\":%llu,\"cluster_cell_calls\":%llu,\"checksum\":%llu}\n",
    (unsigned long long)iterations,(now()-start)*1e9/iterations,
    (unsigned long long)cells_calls,(unsigned long long)length_calls,
    (unsigned long long)cell_calls,(unsigned long long)checksum);
  schar_T chars[160]={0};sattr_T attrs[160]={0};
  schar_T *char_pointer=chars;sattr_T *attr_pointer=attrs;
  h.chars=&char_pointer;h.attrs=&attr_pointer;
  winlinevars_T line={0};
  for(int width=-1;width<=0;width++) {
    line.off=3;reovim_draw_col_fill(&line,65,width,3,&h);
    assert(line.off==3 && chars[3]==0 && attrs[3]==0);
  }
  const int widths[]={1,2,4,40,160};

  for(int case_index=0;case_index<5;case_index++) {
    uint64_t fill_checksum=0;int width=widths[case_index];
    start=now();
    for(uint64_t i=0;i<iterations;i++) {
      line.off=0;
      reovim_draw_col_fill(&line,65,width,3,&h);
      assert(line.off==width && chars[width-1]==65 && attrs[width-1]==3);
      fill_checksum+=chars[width-1]+attrs[width-1]+line.off;
    }
    printf("{\"fill_%d_ns_per_call\":%.6f,\"fill_%d_checksum\":%llu}\n",
      width,(now()-start)*1e9/iterations,width,(unsigned long long)fill_checksum);
  }
  ReovimUiHost ui={0};
/* UI_CALLBACKS */
  size_t client_count=0;uint32_t callback_count=0;
  int text_lock=5,expression_lock=6;
  ui.count=&client_count;ui.callback_count=&callback_count;
  ui.text_lock=&text_lock;ui.expression_lock=&expression_lock;ui.log_event=log_event;
  Object category={.type=kObjectTypeString,.data.string={.data="completion",.size=10}};
  Array args={.size=1,.capacity=1,.items=&category};
  start=now();
  for(uint64_t i=0;i<iterations;i++) reovim_ui_call_event("msg_show",args,&ui);
  assert(text_lock==5 && expression_lock==6 && log_calls==iterations);
  printf("{\"ui_event_ns_per_call\":%.6f,\"ui_event_log_calls\":%llu}\n",
    (now()-start)*1e9/iterations,(unsigned long long)log_calls);

  ReovimWindowHost wh={0};
/* WINDOW_CALLBACKS */
  wh.win_view_width=0;h.windows=&wh;
  colnr_T virtual_columns[160];colnr_T *column_pointer=virtual_columns;
  h.virtual_columns=&column_pointer;
  const int row_widths[]={40,120,160};
  for(int j=0;j<3;j++) {
    int width=row_widths[j];uint64_t row_checksum=0;
    start=now();
    for(uint64_t i=0;i<iterations;i++) {
      line.col=5;line.off=7;line.need_lbr=true;
      reovim_win_line_start(&width,&line,&h);
      assert(line.col==0 && line.off==0 && !line.need_lbr);
      assert(chars[width-1]==32 && attrs[width-1]==0 && virtual_columns[width-1]==-1);
      row_checksum+=chars[width-1];
    }
    printf("{\"row_%d_ns_per_call\":%.6f,\"row_%d_checksum\":%llu}\n",
      width,(now()-start)*1e9/iterations,width,(unsigned long long)row_checksum);
  }

}

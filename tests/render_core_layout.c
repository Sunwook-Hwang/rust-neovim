#include "nvim/drawline.h"
#include "nvim/reovim_screen_defs.h"
#include "nvim/reovim_statusline_defs.h"
#include "nvim/reovim_ui_defs.h"
#include "nvim/reovim_compositor_defs.h"

/* NATIVE_LINE_VARS */

/* NATIVE_HIGHLIGHT_GROUP */
/* NATIVE_UI_CALLBACK */

#include <assert.h>
#include <stddef.h>
#include <stdio.h>
static size_t checks, failures;
extern size_t reovim_render_layout_updaterows(size_t *, size_t);
static void check_updaterows(void) {
 const size_t expected[] = { sizeof(ReovimUpdateRows), _Alignof(ReovimUpdateRows), offsetof(ReovimUpdateRows, index), offsetof(ReovimUpdateRows, row), offsetof(ReovimUpdateRows, start_row), offsetof(ReovimUpdateRows, line), offsetof(ReovimUpdateRows, modified_top), offsetof(ReovimUpdateRows, modified_bottom), offsetof(ReovimUpdateRows, top_end), offsetof(ReovimUpdateRows, middle_start), offsetof(ReovimUpdateRows, middle_end), offsetof(ReovimUpdateRows, bottom_start), offsetof(ReovimUpdateRows, bottom_scroll_start), offsetof(ReovimUpdateRows, syntax_last), offsetof(ReovimUpdateRows, did_update), offsetof(ReovimUpdateRows, scrolled_down), offsetof(ReovimUpdateRows, scrolled_for_modification), offsetof(ReovimUpdateRows, top_to_modification), offsetof(ReovimUpdateRows, eof), offsetof(ReovimUpdateRows, did_line) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_updaterows(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"UpdateRows layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_render_layout_foldinfo(size_t *, size_t);
static void check_foldinfo(void) {
 const size_t expected[] = { sizeof(foldinfo_T), _Alignof(foldinfo_T), offsetof(foldinfo_T, fi_lnum), offsetof(foldinfo_T, fi_level), offsetof(foldinfo_T, fi_low_level), offsetof(foldinfo_T, fi_lines) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_foldinfo(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"FoldInfo layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_render_layout_windowline(size_t *, size_t);
static void check_windowline(void) {
 const size_t expected[] = { sizeof(wline_T), _Alignof(wline_T), offsetof(wline_T, wl_lnum), offsetof(wline_T, wl_size), offsetof(wline_T, wl_valid), offsetof(wline_T, wl_folded), offsetof(wline_T, wl_foldend), offsetof(wline_T, wl_lastlnum) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_windowline(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"WindowLine layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_render_layout_spellvars(size_t *, size_t);
static void check_spellvars(void) {
 const size_t expected[] = { sizeof(spellvars_T), _Alignof(spellvars_T), offsetof(spellvars_T, spv_has_spell), offsetof(spellvars_T, spv_unchanged), offsetof(spellvars_T, spv_checked_col), offsetof(spellvars_T, spv_checked_lnum), offsetof(spellvars_T, spv_cap_col), offsetof(spellvars_T, spv_capcol_lnum) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_spellvars(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"SpellVars layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_render_layout_windowextmark(size_t *, size_t);
static void check_windowextmark(void) {
 const size_t expected[] = { sizeof(WinExtmark), _Alignof(WinExtmark), offsetof(WinExtmark, ns_id), offsetof(WinExtmark, mark_id), offsetof(WinExtmark, win_row), offsetof(WinExtmark, win_col) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_windowextmark(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"WindowExtmark layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_render_layout_grid(size_t *, size_t);
static void check_grid(void) {
 const size_t expected[] = { sizeof(ScreenGrid), _Alignof(ScreenGrid), offsetof(ScreenGrid, handle), offsetof(ScreenGrid, chars), offsetof(ScreenGrid, attrs), offsetof(ScreenGrid, vcols), offsetof(ScreenGrid, line_offset), offsetof(ScreenGrid, dirty_col), offsetof(ScreenGrid, rows), offsetof(ScreenGrid, cols), offsetof(ScreenGrid, valid), offsetof(ScreenGrid, throttled), offsetof(ScreenGrid, blending), offsetof(ScreenGrid, mouse_enabled), offsetof(ScreenGrid, zindex), offsetof(ScreenGrid, comp_row), offsetof(ScreenGrid, comp_col), offsetof(ScreenGrid, comp_width), offsetof(ScreenGrid, comp_height), offsetof(ScreenGrid, comp_index), offsetof(ScreenGrid, comp_disabled), offsetof(ScreenGrid, pending_comp_index_update) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_grid(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"Grid layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_render_layout_linevars(size_t *, size_t);
static void check_linevars(void) {
 const size_t expected[] = { sizeof(winlinevars_T), _Alignof(winlinevars_T), offsetof(winlinevars_T, lnum), offsetof(winlinevars_T, foldinfo), offsetof(winlinevars_T, startrow), offsetof(winlinevars_T, row), offsetof(winlinevars_T, vcol), offsetof(winlinevars_T, col), offsetof(winlinevars_T, boguscols), offsetof(winlinevars_T, old_boguscols), offsetof(winlinevars_T, vcol_off_co), offsetof(winlinevars_T, off), offsetof(winlinevars_T, cul_attr), offsetof(winlinevars_T, line_attr), offsetof(winlinevars_T, line_attr_lowprio), offsetof(winlinevars_T, sign_num_attr), offsetof(winlinevars_T, prev_num_attr), offsetof(winlinevars_T, sign_cul_attr), offsetof(winlinevars_T, fromcol), offsetof(winlinevars_T, tocol), offsetof(winlinevars_T, vcol_sbr), offsetof(winlinevars_T, need_showbreak), offsetof(winlinevars_T, char_attr), offsetof(winlinevars_T, n_extra), offsetof(winlinevars_T, n_attr), offsetof(winlinevars_T, p_extra), offsetof(winlinevars_T, extra_attr), offsetof(winlinevars_T, sc_extra), offsetof(winlinevars_T, sc_final), offsetof(winlinevars_T, extra_for_extmark), offsetof(winlinevars_T, extra), offsetof(winlinevars_T, diff_hlf), offsetof(winlinevars_T, n_virt_lines), offsetof(winlinevars_T, n_virt_below), offsetof(winlinevars_T, filler_lines), offsetof(winlinevars_T, filler_todo), offsetof(winlinevars_T, sattrs), offsetof(winlinevars_T, need_lbr), offsetof(winlinevars_T, virt_inline), offsetof(winlinevars_T, virt_inline_i), offsetof(winlinevars_T, virt_inline_hl_mode), offsetof(winlinevars_T, reset_extra_attr), offsetof(winlinevars_T, skip_cells), offsetof(winlinevars_T, skipped_cells), offsetof(winlinevars_T, color_cols) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_linevars(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"LineVars layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_render_layout_group(size_t *, size_t);
static void check_group(void) {
 const size_t expected[] = { sizeof(HlGroup), _Alignof(HlGroup), offsetof(HlGroup, sg_name), offsetof(HlGroup, sg_name_u), offsetof(HlGroup, sg_cleared), offsetof(HlGroup, sg_attr), offsetof(HlGroup, sg_link), offsetof(HlGroup, sg_deflink), offsetof(HlGroup, sg_set), offsetof(HlGroup, sg_deflink_sctx), offsetof(HlGroup, sg_script_ctx), offsetof(HlGroup, sg_cterm), offsetof(HlGroup, sg_cterm_fg), offsetof(HlGroup, sg_cterm_bg), offsetof(HlGroup, sg_cterm_bold), offsetof(HlGroup, sg_gui), offsetof(HlGroup, sg_rgb_fg), offsetof(HlGroup, sg_rgb_bg), offsetof(HlGroup, sg_rgb_sp), offsetof(HlGroup, sg_rgb_fg_idx), offsetof(HlGroup, sg_rgb_bg_idx), offsetof(HlGroup, sg_rgb_sp_idx), offsetof(HlGroup, sg_blend), offsetof(HlGroup, sg_parent) };
 size_t actual[sizeof(expected) / sizeof(expected[0])];
 assert(reovim_render_layout_group(actual, sizeof(actual)/sizeof(actual[0])) == sizeof(actual)/sizeof(actual[0]));
 for(size_t i=0;i<sizeof(actual)/sizeof(actual[0]);i++) {
 if(actual[i] != expected[i]) { fprintf(stderr,"Group layout index %zu: Rust %zu != C %zu\n", i, actual[i], expected[i]); failures++; }
 checks++;
 }
}
extern size_t reovim_ui_event_callback_layout(size_t *, size_t);
static void check_ui_callback(void) {
 const size_t expected[] = { sizeof(UIEventCallback), _Alignof(UIEventCallback), offsetof(UIEventCallback, cb), offsetof(UIEventCallback, errors), offsetof(UIEventCallback, ext_widgets) };
 size_t actual[5];
 assert(reovim_ui_event_callback_layout(actual, 5) == 5);
 for(size_t i=0;i<5;i++) { if(actual[i]!=expected[i]) { fprintf(stderr,"UI callback ABI index %zu mismatch\n",i); failures++; } checks++; }
}
int main(void) {
 check_updaterows();
 check_foldinfo();
 check_windowline();
 check_spellvars();
 check_windowextmark();
 check_ui_callback();
 check_grid();
 check_linevars();
 check_group();
 printf("Render core ABI: %zu checks, %zu failures\n",checks,failures); return failures != 0;
}

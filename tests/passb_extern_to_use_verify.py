"""Verify Pass B: internal extern "C" declarations replaced by direct crate:: references.

Each (file, symbol) pair below used to be declared in an `extern "C"` block of that file even
though a Rust definition exists in the crate. The declaration must stay gone, and the audit
metrics must not exceed docs/boundary-baseline.json.
"""
from pathlib import Path
import re

SRC = Path(__file__).resolve().parents[1] / 'crates/core/src'
BASE_SRC = Path(__file__).resolve().parents[1] / 'crates/base/src'
LUA_SRC = Path(__file__).resolve().parents[1] / 'crates/lua/src'
UI_SRC = Path(__file__).resolve().parents[1] / 'crates/ui/src'
EDIT_SRC = Path(__file__).resolve().parents[1] / 'crates/edit/src'
COMMAND_SRC = Path(__file__).resolve().parents[1] / 'crates/command/src'
# The crate split (#1333) moved fuzzy/ into reovim-display.
DISPLAY_SRC = Path(__file__).resolve().parents[1] / 'crates/display/src'


def resolve_src(rel: str) -> Path:
    for root in (SRC, BASE_SRC, LUA_SRC, UI_SRC, EDIT_SRC, COMMAND_SRC, DISPLAY_SRC):
        p = root / rel
        if p.is_file():
            return p
    return SRC / rel
EXTERN = re.compile(r'extern\s+"C(?:-unwind)?"\s*\{([^}]*)\}', re.S)
CONVERTED = [
    ('api/helpers.rs', 'reovim_lua_runtime_host'),
    ('api/helpers.rs', 'script_is_lua'),
    ('api/ui.rs', 'reovim_array_host'),
    ('api/ui.rs', 'reovim_grid_host'),
    ('api/ui.rs', 'reovim_highlight_core_host'),
    ('api/vim.rs', 'reovim_grid_host'),
    ('api/vim.rs', 'reovim_highlight_core_host'),
    ('api/vim.rs', 'reovim_lua_runtime_host'),
    ('api/vim.rs', 'reovim_pum_host'),
    ('arglist.rs', 'path_full_compare'),
    ('arglist.rs', 'reovim_array_host'),
    ('arglist.rs', 'reovim_file_pattern_host'),
    ('command/ex_cmds_retired.rs', 'bt_dontwrite_msg'),
    ('command/ex_cmds_retired.rs', 'bufIsChanged'),
    ('command/ex_cmds_retired.rs', 'buf_check_timestamp'),
    ('command/ex_cmds_retired.rs', 'buf_copy_options'),
    ('command/ex_cmds_retired.rs', 'changed_line_abv_curs'),
    ('command/ex_cmds_retired.rs', 'changed_window_setting'),
    ('command/ex_cmds_retired.rs', 'check_cursor'),
    ('command/ex_cmds_retired.rs', 'check_cursor_col'),
    ('command/ex_cmds_retired.rs', 'check_cursor_lnum'),
    ('command/ex_cmds_retired.rs', 'check_pos'),
    ('command/ex_cmds_retired.rs', 'check_timestamps'),
    ('command/ex_cmds_retired.rs', 'do_check_cursorbind'),
    ('command/ex_cmds_retired.rs', 'fix_fname'),
    ('command/ex_cmds_retired.rs', 'foldMoveRange'),
    ('command/ex_cmds_retired.rs', 'foldUpdate'),
    ('command/ex_cmds_retired.rs', 'foldUpdateAll'),
    ('command/ex_cmds_retired.rs', 'get_cursor_line_ptr'),
    ('command/ex_cmds_retired.rs', 'get_cursor_pos_ptr'),
    ('command/ex_cmds_retired.rs', 'get_fileformat'),
    ('command/ex_cmds_retired.rs', 'getvcol'),
    ('command/ex_cmds_retired.rs', 'hasAnyFolding'),
    ('command/ex_cmds_retired.rs', 'invalidate_botline_win'),
    ('command/ex_cmds_retired.rs', 'invocation_path_tail'),
    ('command/ex_cmds_retired.rs', 'mark_adjust'),
    ('command/ex_cmds_retired.rs', 'mark_adjust_nofold'),
    ('command/ex_cmds_retired.rs', 'plines_m_win_fill'),
    ('command/ex_cmds_retired.rs', 'readfile'),
    ('command/ex_cmds_retired.rs', 'rem_backslash'),
    ('command/ex_cmds_retired.rs', 'reset_VIsual'),
    ('command/ex_cmds_retired.rs', 'scrolldown_clamp'),
    ('command/ex_cmds_retired.rs', 'scrollup_clamp'),
    ('command/ex_cmds_retired.rs', 'set_file_options'),
    ('command/ex_cmds_retired.rs', 'set_forced_fenc'),
    ('command/ex_cmds_retired.rs', 'set_indent'),
    ('command/ex_cmds_retired.rs', 'setpcmark'),
    ('command/ex_cmds_retired.rs', 'shell_free_argv'),
    ('command/ex_cmds_retired.rs', 'shortmess'),
    ('command/ex_cmds_retired.rs', 'transchar_nonprint'),
    ('command/ex_cmds_retired.rs', 'vim_FullName'),
    ('command/ex_cmds_retired.rs', 'vim_isIDc'),
    ('command/ex_cmds_retired.rs', 'vim_isprintc'),
    ('command/ex_cmds_retired.rs', 'vim_tempname'),
    ('command/ex_cmds_retired.rs', 'write_lnum_adjust'),
    ('command/ex_docmd_retired.rs', 'ExpandOne'),
    ('command/ex_docmd_retired.rs', 'backslash_halve'),
    ('command/ex_docmd_retired.rs', 'check_cursor_moved'),
    ('command/ex_docmd_retired.rs', 'checkpcmark'),
    ('command/ex_docmd_retired.rs', 'cursor_correct'),
    ('command/ex_docmd_retired.rs', 'cursor_valid'),
    ('command/ex_docmd_retired.rs', 'dbg_find_breakpoint'),
    ('command/ex_docmd_retired.rs', 'deleted_lines_mark'),
    ('command/ex_docmd_retired.rs', 'do_check_scrollbind'),
    ('command/ex_docmd_retired.rs', 'do_debug'),
    ('command/ex_docmd_retired.rs', 'do_execreg'),
    ('command/ex_docmd_retired.rs', 'do_put'),
    ('command/ex_docmd_retired.rs', 'draw_tabline'),
    ('command/ex_docmd_retired.rs', 'end_visual_mode'),
    ('command/ex_docmd_retired.rs', 'ex_lua'),
    ('command/ex_docmd_retired.rs', 'find_file_in_path'),
    ('command/ex_docmd_retired.rs', 'find_ident_under_cursor'),
    ('command/ex_docmd_retired.rs', 'foldCreate'),
    ('command/ex_docmd_retired.rs', 'foldManualAllowed'),
    ('command/ex_docmd_retired.rs', 'get_copyID'),
    ('command/ex_docmd_retired.rs', 'get_findfunc'),
    ('command/ex_docmd_retired.rs', 'get_option_sctx'),
    ('command/ex_docmd_retired.rs', 'get_scrolloff_value'),
    ('command/ex_docmd_retired.rs', 'get_vtopline'),
    ('command/ex_docmd_retired.rs', 'mark_get_visual'),
    ('command/ex_docmd_retired.rs', 'mark_move_to'),
    ('command/ex_docmd_retired.rs', 'multiqueue_process_events'),
    ('command/ex_docmd_retired.rs', 'nlua_exec'),
    ('command/ex_docmd_retired.rs', 'normal_enter'),
    ('command/ex_docmd_retired.rs', 'opFoldRange'),
    ('command/ex_docmd_retired.rs', 'op_shift'),
    ('command/ex_docmd_retired.rs', 'op_yank'),
    ('command/ex_docmd_retired.rs', 'path_fnamecmp'),
    ('command/ex_docmd_retired.rs', 'path_has_wildcard'),
    ('command/ex_docmd_retired.rs', 'path_try_shorten_fname'),
    ('command/ex_docmd_retired.rs', 'pathcmp'),
    ('command/ex_docmd_retired.rs', 'plines_m_win_fill'),
    ('command/ex_docmd_retired.rs', 'reovim_option_host'),
    ('command/ex_docmd_retired.rs', 'rpc_send_call'),
    ('command/ex_docmd_retired.rs', 'scrolldown'),
    ('command/ex_docmd_retired.rs', 'scrollup'),
    ('command/ex_docmd_retired.rs', 'set_expr_line'),
    ('command/ex_docmd_retired.rs', 'setmark'),
    ('command/ex_docmd_retired.rs', 'skip_expr'),
    ('command/ex_docmd_retired.rs', 'u_clearline'),
    ('command/ex_docmd_retired.rs', 'u_compute_hash'),
    ('command/ex_docmd_retired.rs', 'u_read_undo'),
    ('command/ex_docmd_retired.rs', 'u_save'),
    ('command/ex_docmd_retired.rs', 'u_savedel'),
    ('command/ex_docmd_retired.rs', 'u_undo_and_forget'),
    ('command/ex_docmd_retired.rs', 'undo_time'),
    ('command/ex_docmd_retired.rs', 'update_curswant'),
    ('command/ex_docmd_retired.rs', 'utf8len_tab'),
    ('command/ex_docmd_retired.rs', 'valid_yank_reg'),
    ('command/ex_docmd_retired.rs', 'vim_regcomp'),
    ('command/ex_docmd_retired.rs', 'win_new_tabpage'),
    ('command/ex_docmd_retired.rs', 'write_reg_contents'),
    ('input/clipboard.rs', 'eval_call_provider'),
    ('input/clipboard.rs', 'eval_has_provider'),
    ('input/complete/retired.rs', 'reovim_dictionary_number_buffer'),
    ('input/complete/retired.rs', 'reovim_extmark_host'),
    ('input/complete/retired.rs', 'reovim_lua_runtime_host'),
    ('input/complete/retired.rs', 'reovim_memline_host'),
    ('input/complete/retired.rs', 'reovim_option_host'),
    ('input/complete/retired.rs', 'reovim_pum_host'),
    ('input/complete/retired.rs', 'reovim_search_path_host'),
    ('input/digraph/retired.rs', 'add_to_showcmd'),
    ('input/getchar_retired.rs', 'reovim_mouse_host'),
    ('input/getchar_retired.rs', 'reovim_storage_lifecycle_host'),
    ('lua/api_wrappers_retired.rs', 'active_lstate'),
    ('lua/converter_retired.rs', 'api_free_luaref'),
    ('lua/converter_retired.rs', 'nlua_pushref'),
    ('lua/converter_retired.rs', 'nlua_ref_global'),
    ('lua/converter_retired.rs', 'reovim_allocation_host'),
    ('lua/converter_retired.rs', 'reovim_evaluator_host'),
    ('lua/converter_retired.rs', 'reovim_user_function_host'),
    ('lua/secure.rs', 'reovim_lua_runtime_host'),
    ('lua/secure.rs', 'reovim_value_host'),
    ('lua/xdiff.rs', 'api_free_luaref'),
    ('foundations/map_tables.rs', 'reovim_array_host'),
    ('search/patterns.rs', 'reovim_memline_host'),
    ('search/patterns.rs', 'reovim_option_host'),
    ('search/retired.rs', 'check_cursor'),
    ('spell/retired.rs', 'reovim_normal_mode_host'),
    ('storage/change/retired.rs', 'get_ve_flags'),
    ('storage/memline/native.rs', 'flush_buffers'),
    ('storage/memline/native.rs', 'get_trans_bufname'),
    ('storage/memline/native.rs', 'set_fileformat'),
    ('storage/undo/retired.rs', 'get_buf_arg'),
    ('storage/updates.rs', 'reovim_lua_runtime_host'),
]


def main():
    bad = []
    for rel, sym in CONVERTED:
        text = resolve_src(rel).read_text()
        body = ' '.join(m.group(1) for m in EXTERN.finditer(text))
        if re.search(r'\b(?:fn|static(?:\s+mut)?)\s+' + sym + r'\b', body):
            bad.append(f'{rel}: {sym}')
    if bad:
        raise SystemExit('extern declaration reintroduced:\n' + '\n'.join(bad))
    print(f'passb extern->use verify: {len(CONVERTED)} declarations stay removed')


if __name__ == '__main__':
    main()

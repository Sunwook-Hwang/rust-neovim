"""Pass C (options): exports of `options.rs` and `options/*.rs` that nothing outside
Rust names no longer carry `#[unsafe(no_mangle)]` / `#[unsafe(export_name)]`, the option
callback tables (`options_table.rs`, `ex_cmds_defs.rs`) reach `did_set_*` / `expand_set_*` /
`ex_set` through `use crate::...` instead of `extern "C"`, and the functions made by the
`export!` / `option_cb!` / `option_safe!` / `string_callback!` macros are not exported either.

Exports still named by Rust `extern` blocks (command/**, allocation, message), the Windows
path driver or `tests/spell_output_fixture.c` stay exported.

Every `extern "C"` left in the generated tables must resolve to an exported symbol and no C
object may `nm -u` a removed name; `build.rs` reruns codegen on `src/` changes so a stale
`options_table.rs` cannot hide a dropped export (the #506 link break).

Run after `make build`."""
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
LIB = ROOT / 'build/reovim/rust/release/libreovim_core.a'
OPTIONS = ROOT / 'crates/options/src/options'

UNEXPORTED = """
    buf_copy_options check_blending check_chars_options check_ff_value check_redraw
    check_string_option csh_like_shell did_set_ambiwidth did_set_arabic did_set_autochdir
    did_set_background did_set_backspace did_set_backupcopy did_set_backupext_or_patchmode
    did_set_binary did_set_breakat did_set_breakindentopt did_set_bufhidden did_set_buflisted
    did_set_buftype did_set_chars_option did_set_cinoptions did_set_cmdheight
    did_set_colorcolumn did_set_comments did_set_commentstring did_set_complete
    did_set_completeitemalign did_set_completeopt did_set_concealcursor did_set_cpoptions
    did_set_cursorlineopt did_set_diff did_set_diffanchors did_set_diffopt did_set_display
    did_set_emoji did_set_encoding did_set_eof_eol_fixeol_bomb did_set_equalalways
    did_set_eventignore did_set_fileformat did_set_filetype_or_syntax did_set_foldexpr
    did_set_foldignore did_set_foldlevel did_set_foldmarker did_set_foldmethod
    did_set_foldminlines did_set_foldnestmax did_set_formatoptions did_set_guicursor
    did_set_helpfile did_set_helpheight did_set_helplang did_set_highlight did_set_hlsearch
    did_set_iconstring did_set_ignorecase did_set_iminsert did_set_inccommand did_set_iskeyword
    did_set_isopt did_set_keymap did_set_keymodel did_set_langnoremap did_set_langremap
    did_set_laststatus did_set_lines_or_columns did_set_lisp did_set_lispoptions
    did_set_matchpairs did_set_messagesopt did_set_mkspellmem did_set_modifiable
    did_set_modified did_set_mouse did_set_mousescroll did_set_number_relativenumber
    did_set_numberwidth did_set_optexpr did_set_paste did_set_previewwindow did_set_pumblend
    did_set_pumborder did_set_readonly did_set_rulerformat did_set_scrollback did_set_scrollbind
    did_set_selection did_set_sessionoptions did_set_shada did_set_shellpipe_redir
    did_set_shiftwidth_tabstop did_set_shortmess did_set_showbreak did_set_showcmdloc
    did_set_showtabline did_set_signcolumn did_set_smoothscroll did_set_spell
    did_set_spellcapcheck did_set_spellfile did_set_spelllang did_set_spelloptions
    did_set_spellsuggest did_set_statuscolumn did_set_statusline did_set_str_generic
    did_set_swapfile did_set_tabline did_set_tagcase did_set_textwidth did_set_title
    did_set_title_icon did_set_titlelen did_set_titlestring did_set_undofile did_set_undolevels
    did_set_updatecount did_set_varsofttabstop did_set_vartabstop did_set_verbosefile
    did_set_virtualedit did_set_whichwrap did_set_wildchar did_set_wildmode did_set_winbar
    did_set_winblend did_set_winborder did_set_window did_set_winheight did_set_winhighlight
    did_set_winwidth did_set_wrap did_set_xhistory didset_window_options do_set ex_set
    expand_set_chars_option expand_set_concealcursor expand_set_cpoptions expand_set_diffopt
    expand_set_encoding expand_set_eventignore expand_set_formatoptions expand_set_mouse
    expand_set_shortmess expand_set_str_generic expand_set_whichwrap expand_set_winhighlight
    find_option find_option_len fish_like_shell free_string_option get_bkc_flags get_equalprg
    get_fileformat get_fillchars_name get_findfunc get_flp_value get_listchars_name get_option
    get_option_flags get_option_sctx get_option_value get_option_varp_scope_from
    get_scrolloff_value  get_sidescrolloff_value get_varp_from get_varp_scope
    get_varp_scope_from get_ve_flags is_option_hidden is_tty_option magic_isset makefoldset
    makeset option_has_scope option_has_type option_scope_idx option_was_set optval_copy
    optval_equal optval_free optval_from_varp redraw_titles reovim_buffer_option_callback
    reovim_buffer_option_operations reovim_dependent_option_fields
    reovim_dependent_option_indices reovim_option_completion_state reovim_option_host
    reovim_option_initial_host reovim_option_lifecycle_host reovim_option_terminal_name
    reovim_paste_strings reset_modifiable reset_option_was_set set_fileformat
    set_helplang_default set_iminsert_global set_imsearch_global set_init_1 set_init_2
    set_init_3 set_init_tablocal set_option_value set_options_bin set_title_defaults shortmess
    skip_to_option_part valid_name was_set_insecurely win_copy_options
""".split()

# The last five kept exports (copy_option_part, option_set_callback_func,
# set_option_direct, set_option_value_give_err, get_showbreak_value) lost their
# C callers in later merges (#531, #547) and are no longer exported.
KEPT = []

LIBM = set('acos asin atan ceil cos cosh exp floor log log10 round sin sinh sqrt tan tanh trunc'.split())


def exported_symbols():
    out = subprocess.run([nm_tool(), '-g', '--defined-only', str(LIB)], capture_output=True, text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in out.splitlines()
            if len(line.split()) >= 3 and line.split()[1] in 'TDSBR'}


def macro_functions():
    names = set()
    for path in [OPTIONS.with_suffix('.rs'), *sorted(OPTIONS.glob('*.rs'))]:
        text = path.read_text()
        assert not re.search(r'#\[unsafe\((no_mangle|export_name)', text), path
        names.update(re.findall(
            r'^\s*(?:export|option_cb|option_safe|string_callback)!\s*\(\s*(?:extern "[^"]+"\s*)?(\w+)',
            text, re.M))
    return names


def main():
    if not LIB.exists():
        sys.exit(f'missing {LIB}; run make build first')
    syms = exported_symbols()
    macros = macro_functions()
    still = sorted(n for n in set(UNEXPORTED) | macros if n in syms)
    lost = sorted(n for n in KEPT if n not in syms)
    removed = set(UNEXPORTED) | macros
    tables = list((ROOT / 'build/reovim/rust/release/build').glob('reovim-options*/**/out/options_table.rs'))
    if not tables:
        sys.exit('missing generated options_table.rs; run make build first')
    out = max(tables, key=lambda p: p.stat().st_mtime).parent
    # #506 -> #510: every `extern "C"` the generated tables still declare must link,
    # i.e. be exported by libreovim_core.a (libm aside); a stale table fails here.
    externed = set()
    for table in out.glob('*.rs'):
        for block in re.findall(r'extern "C" \{(.*?)\n\}', table.read_text(), re.S):
            externed.update(re.findall(r'(?:fn|static(?: mut)?) (\w+)', block))
    unresolved = sorted(externed - syms - LIBM)
    # C objects (`nm -u`) must not reference a symbol this pass stopped exporting.
    objects = [str(p) for p in (ROOT / 'build/reovim/src/nvim/CMakeFiles/nvim_bin.dir').rglob('*.o')]
    undefined = set()
    if objects:
        text = subprocess.run(['nm', '-u', *objects], capture_output=True, text=True).stdout
        undefined = {line.strip().lstrip('_') if sys.platform == 'darwin' else line.strip()
                     for line in text.splitlines() if line.strip() and not line.endswith(':')}
    c_refs = sorted(undefined & removed)
    build_rs = (ROOT / 'crates/core/build.rs').read_text()
    if 'cargo:rerun-if-changed=src"' not in build_rs:
        sys.exit('crates/core/build.rs must rerun codegen when src/ changes')
    for label, names in (('still exported', still), ('lost export', lost),
                         ('generated-table extern not exported', unresolved),
                         ('C object references removed export', c_refs)):
        if names:
            sys.exit(f'{label}: {names[:20]} ({len(names)})')
    print(f'ok: {len(UNEXPORTED)} + {len(macros)} macro exports absent, {len(KEPT)} kept present, '
          f'{len(externed)} generated-table externs link, {len(objects)} C objects clean')


if __name__ == '__main__':
    main()

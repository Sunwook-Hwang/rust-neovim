"""Verify Pass C, quadrant 3 group c2: internal event/foundation exports lose their export attribute.

Scope (under crates/core/src): event/**, foundations/**, grapheme.rs, hashtab.rs, render.rs,
os_pty/retired.rs (plus version*, unicode.rs and os_time.rs, which needed no change). Only
event/{channel,libuv_proc,libuv_proc_retired,multiqueue,packer,unpacker,watchers}.rs,
grapheme.rs, hashtab.rs, os_pty/retired.rs and render.rs lose exports.

The UNEXPORTED names are named by no compiled C object, LuaJIT FFI declaration, test, `extern`
block or generated table, and are only reached through Rust paths. They are now ordinary Rust
items. The DELETED wrappers and layout probe were reached by nothing at all once un-exported.
Every other export of the scope is still referenced from outside Rust and must remain.

(a) Source: no UNEXPORTED name carries a direct export attribute, and the macro that defines it
    carries none. No DELETED name is still defined.
(b) Archive (when build/reovim is present): UNEXPORTED and DELETED names are absent from the
    defined global symbols of libreovim_core.a, and every KEPT name is present.
"""
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import nm_tool  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/core/src'
ARCHIVE = ROOT / 'build/reovim/rust/release/libreovim_core.a'
EXPORT_ATTR = re.compile(r'#\[unsafe\((?:no_mangle|export_name\s*=)')

# UNEXPORTED: module -> names whose export attribute was removed (still called from Rust)
# DELETED: module -> exported wrappers/probes that nothing referenced; removed outright
# KEPT: module -> exports that stay (named by C objects, tests, Lua FFI, extern blocks or
# generators). foundations/map_retired.rs includes the concat!-named typed map entry points.
UNEXPORTED = {
    'grapheme.rs': '''
        reovim_prop_is_emojilike reovim_utf_eat_space reovim_utf_byte2len
        reovim_utf_iscomposing_legacy
    '''.split(),
    'os_pty/retired.rs': '''
        reovim_unix_pty_spawn
    '''.split(),
}

DELETED = {
    'event/libuv_proc_retired.rs': '''
        reovim_server_host
    '''.split(),
    'event/channel.rs': '''
        reovim_channel_channel_destroy reovim_channel_free_channel_event
        reovim_channel_channel_destroy_early reovim_channel_close_cb
        reovim_channel_buffer_to_tv_list reovim_channel_on_channel_output
        reovim_channel_schedule_channel_event reovim_channel_on_channel_event
        reovim_channel_channel_proc_exit_cb reovim_channel_channel_proc_state_cb
        reovim_channel_channel_callback_call reovim_channel_term_read_pause
        reovim_channel_term_write reovim_channel_term_resize reovim_channel_term_resume
        reovim_channel_term_delayed_free reovim_channel_term_close
        reovim_channel_channel_teardown reovim_channel_channel_free_all_mem
        reovim_channel_channel_close reovim_channel_channel_init
        reovim_channel_channel_alloc reovim_channel_channel_create_event
        reovim_channel_channel_incref reovim_channel_channel_decref
        reovim_channel_callback_reader_free reovim_channel_callback_reader_start
        reovim_channel_channel_job_start reovim_channel_channel_connect
        reovim_channel_channel_from_connection reovim_channel_channel_from_stdio
        reovim_channel_channel_send reovim_channel_on_channel_data
        reovim_channel_on_job_stderr reovim_channel_channel_reader_callbacks
        reovim_channel_channel_terminal_alloc reovim_channel_channel_info_changed
        reovim_channel_channel_job_running reovim_channel_channel_info
        reovim_channel_channel_all_info
        reovim_channel_set_info_event reovim_channel_int64_t_cmp
    '''.split(),
    'event/libuv_proc.rs': '''
        reovim_event_libuv_proc_close_cb reovim_event_libuv_proc_exit_cb
        reovim_event_libuv_proc_libuv_proc_spawn reovim_event_libuv_proc_libuv_proc_close
        reovim_event_libuv_proc_init
    '''.split(),
    'os_pty.rs': '''
        reovim_pty_proc_init
    '''.split(),
    'event/multiqueue.rs': '''
        reovim__multiqueue_new reovim_multiqueue_replace_parent
        reovim_multiqueueitem_get_event reovim_multiqueue_remove reovim_multiqueue_push
        reovim_multiqueue_node_data reovim_multiqueue_oneshot_event
        reovim_multiqueue_new reovim_multiqueue_new_child reovim_multiqueue_free
        reovim_multiqueue_get reovim_multiqueue_put_event reovim_multiqueue_move_events
        reovim_multiqueue_process_events reovim_multiqueue_purge_events
        reovim_multiqueue_empty reovim_multiqueue_size reovim_event_create_oneshot
    '''.split(),
    'event/packer.rs': '''
        reovim_rpc_mpack_w8 reovim_rpc_flush_string_buffer reovim_rpc_mpack_ext
        reovim_rpc_mpack_integer
        reovim_rpc_mpack_check_buffer reovim_rpc_mpack_uint64 reovim_rpc_mpack_float8
        reovim_rpc_mpack_bin reovim_rpc_mpack_handle reovim_rpc_mpack_object_inner
        reovim_rpc_mpack_str reovim_rpc_mpack_raw reovim_rpc_mpack_object_array reovim_rpc_mpack_object
    '''.split(),
    'event/unpacker.rs': '''
        reovim_unpacker_init reovim_unpacker_advance
        reovim_unpack reovim_unpacker_teardown reovim_unpacker_api_parse_enter reovim_unpacker_parse_header
        reovim_unpacker_parse_redraw reovim_unpack_uint_or_sint
        reovim_unpack_string reovim_unpack_array reovim_unpack_integer
        reovim_unpack_skip reovim_unpacker_push_additional_data
        reovim_unpack_keydict
    '''.split(),
    'grapheme.rs': '''
        reovim_utf_iscomposing_first
        reovim_always_break reovim_always_break_two
    '''.split(),
    'hashtab.rs': '''
        reovim_foundations_hashtab_layout
    '''.split(),
    'render.rs': '''
        reovim_utf_cells
    '''.split(),
}

# Symbols that later main PRs (#507, #509) un-exported on their own are no longer listed.
KEPT = {  # #518 un-exported the internal event/channel/rpc/unpacker entries; they are no longer listed here
    'event/channel.rs': '''
        reovim_channel_find_native reovim_channel_incref_native reovim_channel_decref_native
        reovim_channel_close_native reovim_channel_info_changed_native
        reovim_channel_each_native reovim_channel_from_connection_native
        reovim_channel_reader_free_native reovim_channel_create_event_native
        reovim_channel_terminal_alloc_native reovim_channel_job_running_native
        reovim_channel_send_native reovim_channel_info_native reovim_channel_all_info_native
    '''.split(),
    'event/channel_retired.rs': '''
           
           
           
          
    '''.split(),
    'event/libuv_proc.rs': '''
        reovim_event_libuv_proc_libuv_proc_stdio
    '''.split(),
    'event/libuv_proc_retired.rs': '''
           
         
    '''.split(),
    'event/loop_state.rs': '''
        loop_schedule_fast loop_schedule_deferred loop_on_put
        loop_purge loop_size
    '''.split(),
    'event/multiqueue.rs': '''
        multiqueue_new multiqueue_new_child multiqueue_free multiqueue_get
        multiqueue_put_event multiqueue_move_events multiqueue_process_events
        multiqueue_purge_events multiqueue_empty multiqueue_replace_parent multiqueue_size
        event_create_oneshot reovim_event_multiqueue_layout
    '''.split(),
    'event/packer_retired.rs': '''
         mpack_check_buffer mpack_uint64 mpack_integer mpack_float8
        mpack_str mpack_bin mpack_raw mpack_ext mpack_handle mpack_object mpack_object_array
        mpack_object_inner packer_string_buffer packer_take_string
    '''.split(),
    'event/proc.rs': '''
        proc_spawn proc_close_streams proc_wait proc_stop proc_free
        exit_on_closed_chan reovim_event_proc_children_kill_cb reovim_event_proc_decref
    '''.split(),
    'event/rpc_channel_retired.rs': '''
           rpc_send_call 
    '''.split(),
    'event/rstream.rs': '''
        rstream_init_fd rstream_init_stream rstream_init rstream_start_inner
        rstream_stop_inner rstream_start rstream_stop rstream_consume
        rstream_may_close reovim_event_rstream_alloc_cb reovim_event_rstream_read_cb
        reovim_event_rstream_fread_idle_cb
    '''.split(),
    'event/server.rs': '''
        server_init server_teardown server_address_new server_owns_pipe_address server_start
        server_stop server_address_list
    '''.split(),
    'event/stream.rs': '''
        stream_set_blocking stream_init stream_may_close stream_close_handle
    '''.split(),
    'event/unpacker_retired.rs': '''
          unpack 
           
         
    '''.split(),
    'event/wstream.rs': '''
        wstream_init_fd wstream_init_stream wstream_init wstream_set_write_cb
    '''.split(),
    'foundations/cmdhist_retired.rs': '''
        reovim_input_host get_hislen get_histentry set_histentry get_hisidx get_hisnum
        hist_char2type get_history_arg init_history add_to_history clr_history f_histadd
        f_histdel f_histget f_histnr ex_history hist_iter hist_get_array
    '''.split(),
    'foundations/garray_retired.rs': '''
        reovim_array_host ga_clear ga_clear_strings ga_init ga_set_growsize ga_grow
        ga_remove_duplicate_strings ga_concat_strings ga_concat ga_concat_len ga_append
        ga_append_via_ptr
    '''.split(),
    'foundations/hashtab_retired.rs': '''
        hash_removed reovim_hash_host _hash_key_removed
    '''.split(),
    'foundations/map_retired.rs': '''
        mh_find_bucket_int mh_get_int mh_rehash_int mh_put_int
        mh_delete_int map_ref_int_int map_put_ref_int_int map_del_int_int map_ref_int_ptr_t
        map_put_ref_int_ptr_t map_del_int_ptr_t map_ref_int_String map_put_ref_int_String
        map_del_int_String mh_find_bucket_ptr_t mh_get_ptr_t mh_rehash_ptr_t mh_put_ptr_t
        mh_delete_ptr_t map_ref_ptr_t_ptr_t map_put_ref_ptr_t_ptr_t map_del_ptr_t_ptr_t
        mh_find_bucket_cstr_t mh_get_cstr_t mh_rehash_cstr_t mh_put_cstr_t mh_delete_cstr_t
        map_ref_cstr_t_ptr_t map_put_ref_cstr_t_ptr_t map_del_cstr_t_ptr_t
        map_ref_cstr_t_int map_put_ref_cstr_t_int map_del_cstr_t_int mh_find_bucket_String
        mh_get_String mh_rehash_String mh_put_String mh_delete_String map_ref_String_int
        map_put_ref_String_int map_del_String_int mh_find_bucket_uint32_t mh_get_uint32_t
        mh_rehash_uint32_t mh_put_uint32_t mh_delete_uint32_t map_ref_uint32_t_ptr_t
        map_put_ref_uint32_t_ptr_t map_del_uint32_t_ptr_t map_ref_uint32_t_uint32_t
        map_put_ref_uint32_t_uint32_t map_del_uint32_t_uint32_t mh_find_bucket_uint64_t
        mh_get_uint64_t mh_rehash_uint64_t mh_put_uint64_t mh_delete_uint64_t
        map_ref_uint64_t_ptr_t map_put_ref_uint64_t_ptr_t map_del_uint64_t_ptr_t
        map_ref_uint64_t_ssize_t map_put_ref_uint64_t_ssize_t map_del_uint64_t_ssize_t
        map_ref_uint64_t_uint64_t map_put_ref_uint64_t_uint64_t map_del_uint64_t_uint64_t
        map_ref_uint64_t_int map_put_ref_uint64_t_int map_del_uint64_t_int
        map_ref_uint64_t_MTDamagePair map_put_ref_uint64_t_MTDamagePair
        map_del_uint64_t_MTDamagePair mh_find_bucket_int64_t mh_get_int64_t
        mh_rehash_int64_t mh_put_int64_t mh_delete_int64_t map_ref_int64_t_ptr_t
        map_put_ref_int64_t_ptr_t map_del_int64_t_ptr_t map_ref_int64_t_int64_t
        map_put_ref_int64_t_int64_t map_del_int64_t_int64_t mh_find_bucket_HlEntry
        mh_get_HlEntry mh_rehash_HlEntry mh_put_HlEntry mh_delete_HlEntry
        mh_find_bucket_ColorKey mh_get_ColorKey mh_rehash_ColorKey mh_put_ColorKey
        mh_delete_ColorKey map_ref_ColorKey_ColorItem map_put_ref_ColorKey_ColorItem
        map_del_ColorKey_ColorItem
    '''.split(),
    'memory_retired.rs': '''
        mem_malloc mem_free mem_calloc mem_realloc reovim_allocation_host
        try_malloc verbose_try_malloc xmalloc xfree
        xcalloc xrealloc xmallocz xmemdupz xmemcpyz xstpcpy xstrdup xstrdupnul xmemrchr
        xstrndup xmemdup strequal strnequal time_to_bytes mergesort_list arena_finish
        alloc_block arena_alloc_block arena_alloc free_block arena_mem_free arena_allocz
        arena_memdupz arena_strdup
    '''.split(),
    'foundations/state_retired.rs': '''
        reovim_state_host state_enter state_handle_k_event virtual_active get_real_state
        get_mode may_trigger_modechanged may_trigger_safestate state_no_longer_safe
        get_was_safe_state
    '''.split(),
    'hashtab.rs': '''
    '''.split(),
    'marktree/retired.rs': '''
    '''.split(),
    'os_pty/retired.rs': '''
        reovim_unix_pty
    '''.split(),
    'os_time.rs': '''
        os_hrtime os_realtime
    '''.split(),
    'runtime/retired.rs': '''
        exestack script_items
        did_set_runtimepackpath do_source
        ex_finish
        ex_options ex_packadd ex_packloadall ex_runtime ex_scriptencoding ex_scriptnames
        ex_source f_getscriptinfo f_getstacktrace
        script_is_lua
    '''.split(),
    'terminal/retired.rs': '''
        terminal_open
    '''.split(),
    'tui/retired.rs': '''
        reovim_tinput_layout
    '''.split(),
    'version/retired.rs': '''
        Versions longVersion version_buildtype min_vim_version
        highest_patch ex_version
        ex_intro
    '''.split(),
}

# (module, struct) -> host fields replaced by direct calls or module consts
HOST_FIELDS_REMOVED = {
    ('compositor.rs', 'CompositorHost'): '''
        debug_compositor debug_invalid space braille_space reserve_layers cursor_event raw_event
        scroll_event resize_event flush sleep separator_highlight invalid_position check_size
        resized
    '''.split(),
    ('cursor.rs', 'CursorHost'): 'inserted any_fold redraw'.split(),
    ('decoration.rs', 'DecorationHost'): '''
        arena_string reserve_sign sign_meta reserve_slot reserve_index visible_namespace
        has_folding splice_lines put_dict text_array arena_array
    '''.split(),
    ('decoration.rs', 'ProviderHost'): 'no_ref buf_handle to_bool free_object free_array reserve'.split(),
    ('event/runtime.rs', 'Host'): '''
        loop_thread_events loop_fast_events children_size children_capacity children_items
        children_watcher children_kill_timer poll_timer exit_delay_timer async_handle mutex
        recursive closing uv_data handle_loop time_uv time_data time_cb time_close_cb
        time_blockable signal_uv signal_data signal_cb signal_close_cb signal_events
        signal_number report_hang run_once run_nowait busy
    '''.split(),
    ('fold.rs', 'ControlHost'): '''
        minimum cursor_line update changed_window screen_lines nofold_error
    '''.split(),
    ('fold.rs', 'QueryHost'): 'diff_line redraw'.split(),
    ('fold.rs', 'MutationHost'): '''
        create_markers parse_markers delete_markers update_engine redraw_window redraw_buffer
        cursor_column changed_lines mark_cursor not_valid forward
    '''.split(),
    ('statusline.rs', 'StatusHost'): '''
        fill_active fill_inactive fill_vertical active_highlight inactive_highlight
        separator_highlight statuscolumn_option local_option buffer_fullname invalid_option
        maximum_status_width list_tab_character buffer_memline_flags error_script_id
        home_replace atoi ruler_event quickfix_name translate_message uppercase autocmd_window
        make_dict tabline_event
    '''.split(),
    ('event/packer.rs', 'Host'): 'no_ref ext_shift'.split(),
}

# In-scope `extern` declarations of Neovim core symbols that Rust already defines, now
# imported with `use` (file -> symbols). No in-scope extern block may declare them again.
EXTERN_TO_USE = {
    'cursor/mouse/retired.rs': ['may_start_select'],
    'event/lifecycle.rs': ['timer_teardown'],
    'event/lifecycle/leave.rs': ['profile_dump'],
    'event/libuv_proc_retired.rs': '''
        log_uv_handles
    '''.split(),
    'fold/retired.rs': ['syn_get_foldlevel', 'eval_foldexpr'],
}
EXTERN_BLOCK = re.compile(r'(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s*\{([^}]*)\}', re.S)


def macro_body(text, name):
    start = text.index(f'macro_rules! {name}')
    depth, i = 0, text.index('{', start)
    while True:
        depth += {'{': 1, '}': -1}.get(text[i], 0)
        i += 1
        if depth == 0:
            return text[start:i]


def direct_export(name):
    return (r'#\[unsafe\((?:no_mangle|export_name\s*=\s*"' + name + r'")\)\]'
            r'(?:\s*(?://[^\n]*|#\[[^\]]*\]))*\s*(?:pub(?:\([^)]*\))?\s+)?'
            r'(?:unsafe\s+)?(?:extern\s+"C(?:-unwind)?"\s+)?(?:fn|static(?:\s+mut)?)\s+'
            + name + r'\b')


def resolve_src(rel):
    candidates = [rel, rel.replace('/', '_')]
    if rel.startswith('foundations/'):
        candidates.append(rel.removeprefix('foundations/'))
    # events/display/features/runtime/eval: where the crate split (#1333) moved the remaining files.
    for base in (SRC, ROOT / 'crates/base/src', ROOT / 'crates/state/src', ROOT / 'crates/storage/src',
                 ROOT / 'crates/edit/src', ROOT / 'crates/ui/src', ROOT / 'crates/events/src',
                 ROOT / 'crates/display/src', ROOT / 'crates/features/src', ROOT / 'crates/runtime/src',
                 ROOT / 'crates/eval/src'):
        for cand in candidates:
            p = base / cand
            if p.is_file():
                return p
    return SRC / rel


def check_source():
    for rel, names in UNEXPORTED.items():
        text = resolve_src(rel).read_text()
        for name in names:
            assert not re.search(direct_export(name), text), f'{rel}: {name} is still exported'
            call = re.search(r'\b(\w+)!\(\s*' + name + r'\s*,', text)
            if call:
                body = macro_body(text, call.group(1))
                assert not EXPORT_ATTR.search(body), f'{rel}: {call.group(1)}! still exports {name}'
            else:
                assert re.search(r'\b(?:fn|static)\s+' + name + r'\b', text), \
                    f'{rel}: {name} is no longer defined'
    for rel, names in DELETED.items():
        text = resolve_src(rel).read_text()
        for name in names:
            assert not re.search(r'\b' + name + r'\b', text), f'{rel}: {name} is still defined'


def check_host_fields():
    for (rel, struct), fields in HOST_FIELDS_REMOVED.items():
        text = resolve_src(rel).read_text()
        if f'pub struct {struct} {{' not in text:
            continue
        start = text.index(f'pub struct {struct} {{')
        body = text[start:text.index('\n}', start)]
        for field in fields:
            assert not re.search(r'\bpub ' + field + r':', body), f'{rel}: {struct}.{field} is back'


def check_extern_to_use():
    for rel, names in EXTERN_TO_USE.items():
        text = resolve_src(rel).read_text()
        declared = {m.group(1) for block in EXTERN_BLOCK.finditer(text)
                    for m in re.finditer(r'\bfn\s+(\w+)\s*\(', block.group(1))}
        for name in names:
            assert name not in declared, f'{rel}: {name} is declared in an extern block again'
            assert re.search(r'\buse\b[^;]*\b' + name + r'\b', text), f'{rel}: {name} is not imported'


def defined_symbols():
    # nm exits non-zero on symbol-less archive members; their stdout is still complete.
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    return {line.split()[-1][len(prefix):] for line in nm.splitlines()
            if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}


def main():
    unexported = [n for names in UNEXPORTED.values() for n in names]
    deleted = [n for names in DELETED.values() for n in names]
    kept = [n for names in KEPT.values() for n in names]
    assert len(unexported) == 5 and len(set(unexported)) == 5, len(unexported)
    assert len(deleted) == 100 and len(set(deleted)) == 100, len(deleted)
    assert len(kept) == 283 and len(set(kept)) == 283, len(kept)
    assert not set(kept) & (set(unexported) | set(deleted))
    check_source()
    check_host_fields()
    check_extern_to_use()
    if not ARCHIVE.exists():
        print(f'source ok ({len(unexported)} un-exported, {len(deleted)} deleted, host fields gone, '
              f'{sum(map(len, EXTERN_TO_USE.values()))} extern declarations imported); '
              'no archive, skipped nm check')
        return
    defined = defined_symbols()
    still = sorted(n for n in unexported + deleted if n in defined)
    assert not still, f'still exported by libreovim_core.a: {still}'
    missing = sorted(n for n in kept if n not in defined)
    assert not missing, f'no longer exported by libreovim_core.a: {missing}'
    print(f'ok: {len(unexported)} un-exported, {len(deleted)} deleted, '
          f'{len(kept)} kept exports present')


if __name__ == '__main__':
    main()

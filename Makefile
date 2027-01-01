# Third-party C dependencies (libuv, LuaJIT, tree-sitter + bundled parsers) built from deps/.
# Homebrew's copies are newer and change behaviour (#122 LuaJIT dialect, #124 libuv socket paths).
DEPS_BUILD ?= $(CURDIR)/build/deps
# `override`: an inherited PREFIX_PATH (or CMAKE_PREFIX_PATH/DEPS_PREFIX) must not bring Homebrew back.
override PREFIX_PATH := $(DEPS_BUILD)/usr
CONFIG ?= $(HOME)/.config/nvim/init.lua
RVIM_BIN ?= $(if $(wildcard build/reovim/bin/nvim),build/reovim/bin/nvim,$(if $(wildcard build/reovim-verify/bin/nvim),build/reovim-verify/bin/nvim,target/release/rvi))
ORACLE_NVIM ?= $(HOME)/.local/opt/nvim-0.12.6/bin/nvim
UNAME_S := $(shell uname -s)

.PHONY: setup deps build build-verify build-profile build-pgo rvi-bin rvi-bin-verify rvi-bin-profile rvi-test test verify verify-render run promote release release-pgo
setup:
	python3 scripts/setup.py

deps:
	python3 scripts/setup.py
	test -f "$(DEPS_BUILD)/.built" || { cmake -S deps -B "$(DEPS_BUILD)" -G Ninja -DCMAKE_BUILD_TYPE=Release && cmake --build "$(DEPS_BUILD)" && touch "$(DEPS_BUILD)/.built"; }

define STAGE_REOVIM
	mkdir -p "$(1)/bin" "$(1)/lib/nvim/parser" "$(1)/runtime/doc" "$(1)/runtime/lua/jit"
	install -m 755 "target/$(2)/rvi" "$(1)/bin/nvim"
	install -m 755 "target/$(2)/rvim-pty-helper" "$(1)/bin/rvim-pty-helper"
	if [ -d "$(PREFIX_PATH)/lib/nvim/parser" ]; then cp -R "$(PREFIX_PATH)/lib/nvim/parser/." "$(1)/lib/nvim/parser/"; fi
	if [ -d "$(PREFIX_PATH)/share/luajit-2.1/jit" ]; then cp -R "$(PREFIX_PATH)/share/luajit-2.1/jit/." "$(1)/runtime/lua/jit/"; fi
	cp -R runtime/doc/. "$(1)/runtime/doc/"
	VIMRUNTIME="$(CURDIR)/runtime" "$(1)/bin/nvim" --clean -i NONE --headless -c "helptags $(1)/runtime/doc" -c "qa!"
endef

build: deps
	python3 scripts/setup.py
	REOVIM_DEPS_PREFIX="$(PREFIX_PATH)" PREFIX_PATH="$(PREFIX_PATH)" \
		cargo build --offline --locked --release -p rvi -p rvim-pty-helper
	$(call STAGE_REOVIM,build/reovim,release)

build-verify: deps
	python3 scripts/setup.py
	REOVIM_DEPS_PREFIX="$(PREFIX_PATH)" PREFIX_PATH="$(PREFIX_PATH)" \
		cargo build --offline --locked --profile verify -p rvi -p rvim-pty-helper
	$(call STAGE_REOVIM,build/reovim-verify,verify)

build-profile: deps
	python3 scripts/setup.py
	REOVIM_DEPS_PREFIX="$(PREFIX_PATH)" PREFIX_PATH="$(PREFIX_PATH)" \
	CARGO_PROFILE_RELEASE_STRIP=none CARGO_PROFILE_RELEASE_DEBUG=line-tables-only REOVIM_PROFILE_SYMBOLS=1 \
		cargo build --offline --locked --release -p rvi -p rvim-pty-helper
	$(call STAGE_REOVIM,build/reovim-profile,release)
ifeq ($(UNAME_S),Darwin)
	dsymutil build/reovim-profile/bin/nvim
endif

build-pgo: deps
	python3 scripts/build_pgo.py --prefix-path "$(PREFIX_PATH)"

rvi-bin: deps
	REOVIM_DEPS_PREFIX="$(PREFIX_PATH)" \
	PREFIX_PATH="$(PREFIX_PATH)" \
	cargo build --offline --locked --release -p rvi -p rvim-pty-helper

rvi-bin-verify: deps
	REOVIM_DEPS_PREFIX="$(PREFIX_PATH)" \
	PREFIX_PATH="$(PREFIX_PATH)" \
	cargo build --offline --locked --profile verify -p rvi -p rvim-pty-helper

rvi-bin-profile: deps
	REOVIM_DEPS_PREFIX="$(PREFIX_PATH)" \
	PREFIX_PATH="$(PREFIX_PATH)" \
	CARGO_PROFILE_RELEASE_STRIP=none \
	CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
	REOVIM_PROFILE_SYMBOLS=1 \
	cargo build --offline --locked --release -p rvi -p rvim-pty-helper
ifeq ($(UNAME_S),Darwin)
	dsymutil target/release/rvi
endif

rvi-test:
	python3 tests/rvi_standalone_smoke.py
	python3 tests/rvi_parity_verify.py

# No test may launch the system opener: tests/fake_opener shadows `open`/`xdg-open`/`wslview`
# and records each call; tests/check_no_real_opener.py fails the run if any test reached one.
# Tests that look up `nvim` in PATH must find the pinned 0.12.6 oracle, not another installed nvim.
test: export PATH := $(CURDIR)/tests/fake_opener:$(dir $(ORACLE_NVIM)):$(PATH)
# No test may read or write the user's config, data, state (nvim.log, swap, shada) or cache: an
# editor started with the environment of the run finds only these directories, empty at the start of
# each run and removed at its end. Tests that need fresh ones still set their own. NVIM_LOG_FILE is
# inherited from an editor whose :terminal runs make; empty means the default below XDG_STATE_HOME.
# tests/user_dirs_untouched_verify.py checks this for every runner of these commands.
test: export XDG_CONFIG_HOME := $(CURDIR)/build/test-xdg/config
test: export XDG_DATA_HOME := $(CURDIR)/build/test-xdg/data
test: export XDG_STATE_HOME := $(CURDIR)/build/test-xdg/state
test: export XDG_CACHE_HOME := $(CURDIR)/build/test-xdg/cache
test: export NVIM_LOG_FILE :=
# Every yank goes to the clipboard of the machine: this directory takes its place.
test: export __RVIM_TEST_CLIPBOARD := $(CURDIR)/build/test-xdg/clipboard
# Checks below read target/release/rvi; build it first so a stale binary is never verified.
test: rvi-bin
	rm -f build/test-opener-calls.log; rm -rf build/test-xdg
	cargo test --offline --locked
	cargo test --offline --locked -p reovim-base
	cargo test --offline --locked -p reovim-storage --test live_files
	cargo test --offline --locked -p reovim-clipboard
	cargo test --offline --locked -p reovim-state --lib
	cargo test --offline --locked -p reovim-text --lib
	cargo test --offline --locked -p reovim-ui --lib
	cargo test --offline --locked -p reovim-expr --lib --test regex_held
	cargo test --offline --locked -p reovim-features --lib
	cargo test --offline --locked -p reovim-review
	cargo fmt --check
	cargo clippy --offline --locked --all-targets -- -D warnings
	cargo clippy --offline --locked -p reovim-base --all-targets -- -D warnings
	cargo clippy --offline --locked -p reovim-review --all-targets -- -D warnings
	python3 tests/third_party_versions_parity.py "$(RVIM_BIN)"
	python3 tests/contract_output_parents.py
	python3 scripts/crate_split.py --check
	python3 tests/crate_split_lever_verify.py
	python3 tests/test_repo_paths_guard.py
	python3 tests/base_l0_cycle_break_verify.py
	python3 tests/base_l0_hash_sha256_verify.py
	python3 tests/base_l0_allocation_verify.py
	python3 tests/base_l0_codec_verify.py
	python3 tests/base_l0_text_verify.py
	python3 tests/base_l0_maps_verify.py
	python3 tests/base_l0_keycodes_format_verify.py
	python3 tests/base_l0_paths_uv_verify.py
	python3 tests/storage_l2_bootstrap_verify.py
	python3 tests/storage_l2_leaves_verify.py
	python3 tests/text_l3_bootstrap_verify.py
	python3 tests/text_l3_cache_search_verify.py
	python3 tests/base_l0_garray_hashtab_verify.py
	python3 tests/base_l0_keycodes_verify.py
	python3 tests/storage_l2_memfile_verify.py
	python3 tests/base_l0_logging_pty_verify.py
	python3 tests/state_l1_bootstrap_verify.py
	python3 tests/base_l0_env_fs_leaves_verify.py
	python3 tests/base_l0_os_shell_argv_verify.py
	python3 tests/storage_l2_diff_engine_verify.py
	python3 tests/storage_l2_fileio_read_lines_verify.py
	python3 tests/storage_l2_fileio_read_decode_verify.py
	python3 tests/text_l3_spell_trees_verify.py
	python3 tests/text_l3_spell_chars_phonetic_verify.py
	python3 tests/text_l3_spell_write_lookup_verify.py
	python3 tests/text_l3_spell_dictionary_verify.py
	python3 tests/text_l3_spell_affix_verify.py
	python3 tests/text_l3_spell_wordfile_verify.py
	python3 tests/text_l3_spell_file_read_verify.py
	python3 tests/text_l3_spell_builder_sug_verify.py
	python3 tests/text_l3_spell_suggest_core_verify.py
	python3 tests/text_l3_spell_suggest_drive_verify.py
	python3 tests/text_l3_spell_cmd_wl_verify.py
	python3 tests/storage_l2_fs_buffered_verify.py
	python3 tests/storage_l2_fs_descriptors_verify.py
	python3 tests/text_l3_spell_lang_debug_verify.py
	python3 tests/text_l3_spell_navigation_verify.py
	python3 tests/text_l3_spell_sugcmd_verify.py
	python3 tests/text_l3_regex_engine_verify.py
	python3 tests/text_l3_spell_output_verify.py
	python3 tests/storage_l2_memline_core_verify.py
	python3 tests/storage_l2_fileio_stream_verify.py
	python3 tests/storage_l2_paths_core_verify.py
	python3 tests/storage_l2_file_search_verify.py
	python3 tests/upstream_sync_verify.py
	python3 tests/runtime_oracle_drift_verify.py
	python3 tests/vim_syntax_generated_verify.py target/release/rvi
	python3 tests/runtime_v0126_parity.py "$(RVIM_BIN)"
	python3 tests/core_v0126_parity.py "$(RVIM_BIN)"
	python3 tests/nvim_version_parity.py "$(RVIM_BIN)"
	python3 tests/embedded_lua_runtime_identity_verify.py
	python3 tests/netrw_dirhist_quote_parity.py "$(RVIM_BIN)"
	python3 tests/excmd_global_subst_parity.py "$(RVIM_BIN)"
	python3 tests/substitute_interrupt_pty.py "$(RVIM_BIN)"
	python3 tests/clipboard_rs067_put_parity.py "$(RVIM_BIN)"
	python3 tests/clipboard_screens.py "$(RVIM_BIN)"
	python3 tests/sign_define_unplace_parity.py "$(RVIM_BIN)"
	python3 tests/virt_text_render_parity.py "$(RVIM_BIN)"
	python3 tests/spell_load_slice_parity.py "$(RVIM_BIN)"
	python3 tests/matchfuzzy_combining_parity_bug45.py "$(RVIM_BIN)"
	python3 tests/syntax_load_state_parity_bug46.py "$(RVIM_BIN)"
	python3 tests/syntax_clear_invariants_parity_bugs_50_51.py "$(RVIM_BIN)"
	python3 tests/undofile_large_headers_parity_bug52.py "$(RVIM_BIN)"
	python3 tests/complete_infercase_parity_bug53.py "$(RVIM_BIN)"
	python3 tests/options_facade_and_path_flags_parity_bugs_56_57.py "$(RVIM_BIN)"
	python3 tests/flash_harness_v2_verify.py
	python3 tests/perf_v3_verify.py
	python3 tests/benchmarks/v051/bench.py --self-test
	python3 tests/benchmarks/v051/readme.py --check
	python3 tests/port_mpack_verify.py
	python3 tests/port_xdiff_verify.py
	python3 tests/boundary_audit_contract.py
	python3 tests/value_payload_owner_contract.py
	python3 tests/crate_split_lua_cycle_contract.py
	python3 tests/crate_split_r2_facade_contract.py
	python3 tests/crate_split_lua_pure_move_contract.py
	python3 tests/crate_split_runtime_lsp_cycle_contract.py
	python3 tests/crate_split_runtime_pure_move_contract.py
	python3 tests/crate_split_ui_bootstrap_contract.py
	python3 tests/crate_split_events_autocmd_contract.py
	python3 tests/crate_split_events_rpc_channel_contract.py
	python3 tests/crate_split_features_quickfix_contract.py
	python3 tests/crate_split_features_tag_contract.py
	python3 tests/crate_split_ui_final_decouple_contract.py
	python3 tests/crate_split_ui_pure_move_contract.py
	python3 tests/ui_l6_root_matches_verify.py
	python3 tests/ui_l6_root_syntax_verify.py
	python3 tests/ui_l6_root_signs_verify.py
	python3 tests/runtime_l8_root_shada_verify.py
	python3 tests/ui_l6_root_menu_verify.py
	python3 tests/crate_split_edit_move_contract.py
	python3 tests/crate_split_eval_move_contract.py
	python3 tests/crate_split_command_move_contract.py
	python3 tests/crate_split_c1_api_types_guard.py
	python3 tests/crate_split_c2_abi_types_guard.py
	python3 tests/crate_split_c7b_text_cycle_guard.py
	python3 tests/crate_split_c7a_nonstorage_guard.py
	python3 tests/crate_split_c7a_storage_guard.py
	python3 tests/crate_split_c5a_screen_guard.py
	python3 tests/crate_split_c5b_grid_pum_term_guard.py
	python3 tests/crate_split_c5c_ui_guard.py
	python3 tests/crate_split_c5c2_ui_client_guard.py
	python3 tests/crate_split_c5d_api_guard.py
	python3 tests/crate_split_c6a1_edit_value_guard.py
	python3 tests/crate_split_c6a2_cursor_guard.py
	python3 tests/crate_split_c6a3_normal_input1_guard.py
	python3 tests/crate_split_c6a4_input2_guard.py
	python3 tests/crate_split_c6b1a_eval_noncmd_guard.py
	python3 tests/crate_split_c6b1b_eval_command_guard.py
	python3 tests/crate_split_c6b2a_eval_expr_text_guard.py
	python3 tests/crate_split_c6b2b_eval_expr_vars_parser_guard.py
	python3 tests/crate_split_c6b2c_eval_expr_rest_guard.py
	python3 tests/globals_no_mangle_narrow_verify.py
	python3 tests/upcall_decl_abi_verify.py
	python3 tests/regex_hashtab_host_p4_verify.py
	python3 tests/binary_size_check.py
	python3 tests/build_pgo_verify.py
	python3 tests/phase7e_startup_fileio_boundary_verify.py
	python3 tests/terminfo_reader_verify.py
	python3 tests/passb_extern_to_use_verify.py
	python3 tests/passb2_command_host_verify.py
	python3 tests/evaluator_builtin_dehost_contract.py
	python3 tests/command_host_structs_p4_verify.py
	python3 tests/command_host_structs_p4b_verify.py
	python3 tests/command_host_structs_p4c_verify.py
	python3 tests/command_host_structs_p4d_verify.py
	python3 tests/menu_pure_verify.py
	python3 tests/regex_icase_range_compare.py
	python3 tests/cmdline_last_register_compare.py
	python3 tests/evaluator_hosts_b_contract.py
	python3 tests/evaluator_hosts_s1_contract.py
	python3 tests/evaluator_hosts_s2_contract.py
	python3 tests/value_host_fields_contract.py
	python3 tests/value_boundary_phase7g_verify.py
	python3 tests/passc_p3_c2_export_removal_verify.py
	python3 tests/treesitter_input_reaper_verify.py
	python3 tests/treesitter_large_tree_delete_verify.py
	python3 tests/treesitter_large_tree_gc_step_verify.py
	python3 tests/direct_binary_runtime_verify.py
	python3 tests/portable_package_launcher.py
	python3 tests/crate_licences_verify.py
	python3 tests/portable_linux_lib64_search.py
	python3 tests/linux_startup_order_verify.py
	python3 tests/runtime_paths_guard.py
	python3 tests/mpack_negative_int64_parity.py target/release/rvi
	python3 tests/terminal_modified_keys_parity.py target/release/rvi
	python3 tests/portable_strip_debug_symbols.py
	python3 tests/statuscolumn_many_items_parity.py target/release/rvi
	python3 tests/memfile_get_hit_parity.py target/release/rvi
	python3 tests/menu_get_noremap_sid_parity.py target/release/rvi
	python3 tests/menu_path_walk_parity.py target/release/rvi
	python3 tests/api_arena_array_parity.py target/release/rvi
	python3 tests/put_charwise_multiline_parity.py target/release/rvi
	python3 tests/api_arena_dict_parity.py target/release/rvi
	python3 tests/block_dollar_append_parity.py target/release/rvi
	python3 tests/regex_literal_bytes_parity.py target/release/rvi
	python3 tests/insert_start_mark_parity.py target/release/rvi
	python3 tests/completion_dot_repeat_parity.py target/release/rvi
	python3 tests/replace_autoformat_parity.py target/release/rvi
	python3 tests/decoration_window_view_parity.py target/release/rvi
	python3 tests/insert_literal_register_parity.py target/release/rvi
	python3 tests/insert_motion_mid_character_parity.py target/release/rvi
	python3 tests/include_search_empty_word_parity.py target/release/rvi
	python3 tests/nothing_value_parity.py target/release/rvi
	python3 tests/unterminated_text_check.py
	python3 tests/extmark_order_fuzz_parity.py target/release/rvi
	python3 tests/recursion_limit_parity.py target/release/rvi
	python3 tests/list_commands_scaling_parity.py target/release/rvi
	python3 tests/ex_command_chain_parity.py target/release/rvi
	python3 tests/ex_conditionals_parity.py target/release/rvi
	python3 tests/ex_outer_commands_parity.py target/release/rvi
	python3 tests/ex_address_domains_parity.py target/release/rvi
	python3 tests/regex_counted_repeat_parity.py target/release/rvi
	python3 tests/regex_first_bytes_parity.py target/release/rvi
	python3 tests/jumplist_ctrl_o_parity.py target/release/rvi
	python3 tests/keywordprg_k_parity.py target/release/rvi
	python3 tests/api_arena_build_parity.py target/release/rvi
	python3 tests/api_inspect_cell_parity.py target/release/rvi
	python3 tests/api_input_views_parity.py target/release/rvi
	python3 tests/insert_pending_char_redraw_parity.py target/release/rvi
	python3 tests/makeencoding_quickfix_parity.py target/release/rvi
	python3 tests/empty_region_operator_parity.py target/release/rvi
	python3 tests/mapping_prefix_timeout_parity.py target/release/rvi
	python3 tests/quickfix_valid_range_parity.py target/release/rvi
	python3 tests/quickfix_commands_parity.py target/release/rvi
	python3 tests/help_commands_parity.py target/release/rvi
	python3 tests/quickfix_efm_ignore_continuation_parity.py target/release/rvi
	python3 tests/quickfix_jump_list_changed_parity.py target/release/rvi
	python3 tests/terminal_textchangedt_parity.py target/release/rvi
	python3 tests/terminal_record_parity.py target/release/rvi
	python3 tests/highlight_name_lookup_parity.py target/release/rvi
	python3 tests/fuzzy_bufname_completion_parity.py target/release/rvi
	python3 tests/syntax_zgroup_parity.py target/release/rvi
	python3 tests/syntax_sync_block_parity.py target/release/rvi
	python3 tests/syntax_cmd_messages_parity.py target/release/rvi
	python3 tests/null_list_slice_parity.py target/release/rvi
	python3 tests/diagnostic_borrow_parity.py target/release/rvi
	python3 tests/diagnostic_autocmd_show_parity.py target/release/rvi
	python3 tests/diagnostic_extmark_clone_parity.py target/release/rvi
	python3 tests/ts_rust_viewport_hl_parity.py target/release/rvi
	python3 tests/ts_rust_injection_match_parity.py target/release/rvi
	python3 tests/treesitter_hl_parity_bug43.py target/release/rvi
	python3 tests/treesitter_cache_invariants_parity.py target/release/rvi
	python3 tests/treesitter_row_cache_parity.py target/release/rvi
	python3 tests/treesitter_parse_in_flight_parity.py target/release/rvi
	python3 tests/treesitter_background_parse_parity.py target/release/rvi
	python3 tests/treesitter_random_query_parity.py "$(RVIM_BIN)"
	python3 tests/treesitter_jump_after_edit_cost.py target/release/rvi
	python3 tests/text_diff_option_types_parity.py target/release/rvi
	python3 tests/ext_messages_error_events_parity.py target/release/rvi
	python3 tests/multi_codepoint_edit_parity.py target/release/rvi
	python3 tests/diffopt_change_parity.py target/release/rvi
	python3 tests/signcolumn_line_change_parity.py target/release/rvi
	python3 tests/virtual_lines_scroll_parity.py target/release/rvi
	python3 tests/conceal_lines_cursor_row_parity.py target/release/rvi
	python3 tests/conceal_lines_edit_above_parity.py target/release/rvi
	python3 tests/completion_state_parity.py target/release/rvi
	python3 tests/extend_same_scope_parity.py target/release/rvi
	python3 tests/oldfile_number_parity.py target/release/rvi
	python3 tests/fold_column_auto_small_parity.py target/release/rvi
	python3 tests/terminal_reentry_parity.py target/release/rvi
	python3 tests/conceal_lines_scroll_parity.py target/release/rvi
	python3 tests/minimal_float_number_width_parity.py target/release/rvi
	python3 tests/lone_joining_character_parity.py target/release/rvi
	python3 tests/window_resize_scroll_parity.py target/release/rvi
	python3 tests/prompt_resize_parity.py target/release/rvi
	python3 tests/prompt_split_keys_parity.py target/release/rvi
	python3 tests/window_outside_narrow_screen_parity.py target/release/rvi
	python3 tests/confirm_dialog_parity.py target/release/rvi
	python3 tests/finally_report_parity.py target/release/rvi
	python3 tests/echo_message_id_parity.py target/release/rvi
	python3 tests/insert_register_paste_parity.py target/release/rvi
	python3 tests/visual_incsearch_highlight_parity.py target/release/rvi
	python3 tests/search_count_large_file_parity.py target/release/rvi
	python3 tests/change_case_long_line_parity.py target/release/rvi
	python3 tests/no_abort_survives.py target/release/rvi
	python3 tests/regex_long_line_parity.py target/release/rvi
	python3 tests/spell_long_line_parity.py target/release/rvi
	python3 tests/redraw_long_line_parity.py target/release/rvi
	python3 tests/wide_cell_row_end_parity.py target/release/rvi
	python3 tests/ascii_run_parity.py target/release/rvi
	python3 tests/scrolled_highlight_parity.py target/release/rvi
	python3 tests/arabic_shape_screen_edge_parity.py target/release/rvi
	python3 tests/spell_suggest_words_parity.py target/release/rvi
	python3 tests/register_append_parity.py target/release/rvi
	python3 tests/register_reentry_parity.py target/release/rvi
	python3 tests/menu_many_items_parity.py target/release/rvi
	python3 tests/window_nested_layout_parity.py target/release/rvi
	python3 tests/embedded_lua_chunk_names_parity.py target/release/rvi
	python3 tests/builtin_wrong_type_args_parity.py target/release/rvi
	python3 tests/builtin_arg_check_parity.py target/release/rvi
	python3 tests/builtin_arg_count_parity.py target/release/rvi
	python3 tests/builtin_missing_args_parity.py target/release/rvi
	python3 tests/vim_variable_texts_parity.py target/release/rvi
	python3 tests/do_string_sub_parity.py target/release/rvi
	python3 tests/callback_kinds_parity.py target/release/rvi
	python3 tests/timer_handles_parity.py target/release/rvi
	python3 tests/value_payload_parity.py target/release/rvi
	python3 tests/value_writer_parity.py target/release/rvi
	python3 tests/lsp_large_message_values_parity.py target/release/rvi
	python3 tests/diagnostic_wrong_args_parity.py target/release/rvi
	python3 tests/diagnostic_rust_store_parity.py target/release/rvi
	python3 tests/diagnostic_changed_zero_marshal_parity.py target/release/rvi
	python3 tests/diagnostic_severity_filter_and_monkeypatch_parity.py target/release/rvi
	python3 tests/diagnostic_parity_bugs_41_42.py target/release/rvi
	python3 tests/luv_tcp_close_reset_parity_bug48.py target/release/rvi
	python3 tests/treesitter_arg_order_parity_bug55.py target/release/rvi
	python3 tests/str_utfindex_midchar_parity_bug58.py target/release/rvi
	python3 tests/glob_composing_char_parity.py target/release/rvi
	python3 tests/lsp_semantic_tokens_batch_parity.py target/release/rvi
	python3 tests/lsp_semantic_tokens_viewport_parity.py target/release/rvi
	python3 tests/ws2_async_ingest_chunked_show_parity.py target/release/rvi
	python3 tests/ws2_insert_publish_undo_parity.py target/release/rvi
	python3 tests/ws2_lsp_completion_async_parity.py target/release/rvi
	python3 tests/lsp_semantic_token_marks_parity.py target/release/rvi
	python3 tests/lsp_malformed_items_parity.py target/release/rvi
	python3 tests/lsp_event_order_parity.py target/release/rvi
	python3 tests/lsp_rpc_messages_parity.py target/release/rvi
	python3 tests/lsp_own_code_parity.py target/release/rvi
	python3 tests/lsp_completion_items_parity.py target/release/rvi
	python3 tests/lsp_semantic_token_list_parity.py target/release/rvi
	python3 tests/wsa_longline_viewport_parity.py
	python3 tests/wsc_embedded_stdlib_parity.py target/release/rvi
	python3 tests/user_loadfile_parity.py target/release/rvi
	python3 tests/lua_files_themselves_parity.py target/release/rvi
	python3 tests/lua_runtime_line_contract.py
	python3 tests/wsm2_parallel_search_parity.py target/release/rvi
	python3 tests/v0501_parallel_regex_parity.py target/release/rvi
	python3 tests/search_swap_file_parity.py target/release/rvi
	python3 tests/wsm3_word_index_parity.py target/release/rvi
	python3 tests/wsm1_async_ts_parity.py target/release/rvi
	python3 tests/wss1_large_file_parity.py target/release/rvi
	python3 tests/v040_critical_fixes_parity.py target/release/rvi
	python3 tests/wave6_memline_undo_parity.py target/release/rvi
	python3 tests/d03_readfile_writefile_parity.py target/release/rvi
	python3 tests/diff_fuzz_v050.py target/release/rvi
	python3 tests/diff_inline_word_parity.py target/release/rvi
	python3 tests/diff_foldcolumn_option_parity.py target/release/rvi
	python3 tests/regex_cache_reentrancy_parity.py target/release/rvi
	python3 tests/statusline_nul_termination_parity.py target/release/rvi
	python3 tests/buffer_no_write_e37_e89_parity.py target/release/rvi
	python3 tests/regex_cstrchr_utf8_128_parity.py target/release/rvi
	python3 tests/vim_stricmp_locale_parity.py target/release/rvi
	python3 tests/text_screen_size_utf8_trunc_parity.py target/release/rvi
	python3 tests/diag_severity_coercion_and_tags_parity.py target/release/rvi
	python3 tests/unsafe_ratchet_guard.py
	python3 tests/unsafe_classify_verify.py
	python3 tests/c_field_width_ub_guard.py
	python3 tests/extmark_clear_fast_parity.py target/release/rvi
	python3 tests/marktree_operation_matrix_parity.py target/release/rvi
	python3 tests/terminal_sgr_colour_space_id_parity.py target/release/rvi
	python3 tests/join_5k_hot_loop_parity.py target/release/rvi
	python3 tests/primitives/explorer_native_render_parity.py target/release/rvi
	python3 tests/primitives/whichkey_native_parity.py target/release/rvi
	python3 tests/lua_api_fast_path_parity.py target/release/rvi
	python3 tests/tier2_getbufinfo_augroup_diff_parity.py target/release/rvi
	python3 tests/startup_vim_native_parity.py target/release/rvi
	python3 tests/runtime_file_glob_io_parity.py target/release/rvi
	python3 tests/pum_row_scratch_parity.py target/release/rvi
	python3 tests/linebreak_large_tabstop_parity.py target/release/rvi
	python3 tests/tui_esc_before_kitty_event_parity.py target/release/rvi
	python3 tests/tui_exit_status_parity.py target/release/rvi
	python3 tests/tui_large_paste_parity.py target/release/rvi
	python3 tests/tui_grid_cells_parity.py target/release/rvi
	python3 tests/ui_client_reconnect_parity.py target/release/rvi
	python3 tests/tui_probe_colour_parity.py target/release/rvi
	python3 tests/tui_broken_text_parity.py "$(RVIM_BIN)"
	python3 tests/wide_cell_edges_parity.py target/release/rvi
	python3 tests/silent_try_function_parity.py target/release/rvi
	python3 tests/api_arg_decode_parity.py target/release/rvi
	python3 tests/api_value_convert_parity.py target/release/rvi
	python3 tests/api_value_copy_parity.py target/release/rvi
	python3 tests/api_entry_tables_parity.py target/release/rvi
	python3 tests/api_vimscript_call_parity.py target/release/rvi
	python3 tests/match_sign_args_parity.py target/release/rvi
	python3 tests/api_variables_parity.py target/release/rvi
	python3 tests/exit_held_callbacks_parity.py target/release/rvi
	python3 tests/api_option_dict_parity.py target/release/rvi
	python3 tests/cmdline_mapped_not_typed_parity.py target/release/rvi
	python3 tests/blocking_child_interruptible_parity.py target/release/rvi
	python3 tests/setfiletype_empty_filetype_parity.py target/release/rvi
	python3 tests/set_option_saved_copies_parity.py target/release/rvi
	python3 tests/pum_fuzzy_rescore_parity.py target/release/rvi
	python3 tests/option_defaults_static_parity.py target/release/rvi
	python3 tests/option_cmdline_completion_parity.py target/release/rvi
	python3 tests/cmdline_context_matrix_parity.py target/release/rvi
	python3 tests/usercmd_replacement_parity.py target/release/rvi
	python3 tests/printf_matrix_parity.py target/release/rvi
	python3 tests/format_text_length_verify.py
	python3 tests/message_format_parity.py target/release/rvi
	python3 tests/callback_text_parity.py target/release/rvi
	python3 tests/command_text_callers_parity.py target/release/rvi
	python3 tests/usercmd_lookup_parity.py target/release/rvi
	python3 tests/completion_nested_parity.py target/release/rvi
	python3 tests/option_validation_error_parity.py target/release/rvi
	python3 tests/pum_narrow_filter_parity.py target/release/rvi
	python3 tests/matching_caches_options_parity.py "$(RVIM_BIN)"
	python3 tests/infercase_line_parity.py "$(RVIM_BIN)"
	python3 tests/completion_locale_parity.py "$(RVIM_BIN)"
	python3 tests/letter_case_locale_parity.py "$(RVIM_BIN)"
	python3 tests/combined_characters_order_parity.py "$(RVIM_BIN)"
	python3 tests/complete_list_changes_parity.py "$(RVIM_BIN)"
	python3 tests/tier3b_optsinfo_curbuf_getcmds_parity.py target/release/rvi
	python3 tests/portable_luajit_jit_modules.py target/release/rvi
	python3 tests/keymap_special_arena_parity.py target/release/rvi
	python3 tests/runtime_completion_dangling_symlink_parity.py "$(RVIM_BIN)"
	python3 tests/tier3a_echo_mode_addhl_listbufs_parity.py target/release/rvi
	python3 tests/verify_release_metadata_test.py
	python3 tests/launch_command_rvim_verify.py
	python3 tests/lua_bytecode_verify.py
	python3 tests/lua_command_interrupt_parity.py "$(RVIM_BIN)"
	python3 tests/defer_exit_path_parity.py "$(RVIM_BIN)"
	python3 tests/read_format_encoding_parity.py "$(RVIM_BIN)"
	python3 tests/regex_invalid_utf8_parity.py "$(RVIM_BIN)"
	python3 tests/profile_build_verify.py
	python3 tests/verify_profile_contract.py
	python3 tests/utf8proc_parity_verify.py
	python3 tests/uv_cwd_parity.py "$(RVIM_BIN)"
	python3 tests/unicode_baseline_parity.py "$(RVIM_BIN)"
	python3 tests/lua_on_key_registration_parity.py "$(RVIM_BIN)"
	python3 tests/lua_pcall_traceback_capture_parity.py "$(RVIM_BIN)"
	python3 tests/global_fast_match_parity.py "$(RVIM_BIN)"
	python3 tests/lua_ref_cache_verify.py
	python3 tests/parse_expression_float_rounding_parity.py "$(RVIM_BIN)"
	python3 tests/parity_28_messages_verify.py
	python3 tests/key_trace_verify.py
	python3 tests/release_pgo_verify.py
	python3 tests/pgo_stage1_cc_flags_verify.py
	python3 tests/linux_mimalloc_startup_arena_verify.py "$(RVIM_BIN)"
	python3 tests/quickfix_empty_stack_parity_bug47.py "$(RVIM_BIN)"
	python3 tests/argv_non_numeric_parity_bug49.py "$(RVIM_BIN)"
	python3 tests/quickfix_input_maxline_parity_bug54.py "$(RVIM_BIN)"
	python3 tests/job_channel_table_parity_bug59.py "$(RVIM_BIN)"
	python3 tests/job_end_order_parity.py "$(RVIM_BIN)"
	python3 tests/server_listen_parity.py "$(RVIM_BIN)"
	python3 tests/event_loop_children_parity.py "$(RVIM_BIN)"
	python3 tests/channel_owner_gone_parity.py "$(RVIM_BIN)"
	python3 tests/dictwatcher_callback_error_parity_bug60.py "$(RVIM_BIN)"
	python3 tests/diff_inline_char_hang_parity_bug61.py "$(RVIM_BIN)"
	python3 tests/pgo_text_trace_verify.py
	python3 tests/pgo_startup_first_order_verify.py
	python3 tests/export_symbols_verify.py
	python3 tests/ffi_plugin_symbols_verify.py
	python3 tests/vterm_ascii_run_verify.py
	python3 tests/git_native_marks_parity.py target/release/rvi
	python3 tests/snippet_grammar_binding_parity.py "$(RVIM_BIN)"
	python3 tests/snippet_navigation_parity.py "$(RVIM_BIN)"
	python3 tests/terminal_scrollback_ring_verify.py
	python3 tests/terminal_identical_row_event_parity.py "$(RVIM_BIN)"
	python3 tests/pty_controlling_tty_verify.py
	python3 tests/alloc_direct_verify.py
	python3 tests/hl_combine_attr_verify.py
	python3 tests/autocmd_prescan_verify.py
	python3 tests/vlua_chunk_cache_verify.py
	python3 tests/option_get_direct_verify.py
	python3 tests/option_read_enters_buffer_parity.py "$(RVIM_BIN)"
	python3 tests/quickfix_buffer_gone_parity.py "$(RVIM_BIN)"
	python3 tests/rvim_comments_verify.py "$(RVIM_BIN)"
	python3 tests/rvim_restore_verify.py "$(RVIM_BIN)"
	python3 tests/rvim_sessions_verify.py "$(RVIM_BIN)"
	python3 tests/t2_small_bundle_verify.py
	python3 tests/nfa_statelist_reuse_verify.py
	python3 tests/linematch_verify.py
	python3 tests/mpack_lua_stack_verify.py
	python3 tests/statusline_opt_verify.py
	python3 tests/promote_warmup_verify.py
	python3 tests/drawline_ascii_providers_verify.py
	python3 tests/check_test_registration.py --self-test
	python3 tests/check_test_registration.py
	python3 tests/signal_target_verify.py
	python3 tests/luaeval_chunk_identity_parity.py "$(RVIM_BIN)"
	python3 tests/on_key_wrapper_dispatch_parity.py "$(RVIM_BIN)"
	python3 tests/regex_prog_cache_verbose_switch_parity.py "$(RVIM_BIN)"
	python3 tests/luaeval_chunk_reentry_parity.py "$(RVIM_BIN)"
	python3 tests/luajit_dialect_parity.py "$(RVIM_BIN)"
	python3 tests/helpfile_open_semantics_parity.py "$(RVIM_BIN)"
	python3 tests/file_pattern_cache_error_parity.py "$(RVIM_BIN)"
	python3 tests/rplugin_legacy_manifest_parity.py "$(RVIM_BIN)"
	python3 tests/run_parity_verifiers.py "$(RVIM_BIN)"
	python3 tests/tui_single_paint_first_screen_regression.py "$(RVIM_BIN)"
	python3 tests/tui_parallel_server_spawn_regression.py "$(RVIM_BIN)"
	python3 tests/rpc_tui_batch_parity_regression.py "$(RVIM_BIN)"
	python3 tests/grid_ascii_runs_regression.py "$(RVIM_BIN)"
	python3 tests/winline_plain_row_regression.py "$(RVIM_BIN)"
	python3 tests/column_decoration_after_special_parity.py "$(RVIM_BIN)"
	python3 tests/swap_file_race_parity.py "$(RVIM_BIN)"
	python3 tests/swap_block0_parity.py "$(RVIM_BIN)"
	python3 tests/prompt_buffer_wipe_parity.py "$(RVIM_BIN)"
	python3 tests/unnamed_buffer_messages_parity.py "$(RVIM_BIN)"
	python3 tests/current_buffer_repair_parity.py "$(RVIM_BIN)"
	python3 tests/dropped_tail_line_parity.py "$(RVIM_BIN)"
	python3 tests/dropped_tail_position_parity.py "$(RVIM_BIN)"
	python3 tests/dropped_tail_treesitter_parity.py "$(RVIM_BIN)"
	python3 tests/listing_memory_parity.py "$(RVIM_BIN)"
	python3 tests/tui_cut_key_sequence_parity.py "$(RVIM_BIN)"
	python3 tests/expression_lambda_arguments_parity.py "$(RVIM_BIN)"
	python3 tests/out_of_memory_parity.py "$(RVIM_BIN)"
	python3 tests/text_over_2gib_parity.py "$(RVIM_BIN)"
	python3 tests/listing_rest_after_resize_parity.py "$(RVIM_BIN)"
	python3 tests/highlight_link_to_no_group_parity.py "$(RVIM_BIN)"
	python3 tests/quickfix_name_in_directory_parity.py "$(RVIM_BIN)"
	python3 tests/multi_click_selection_parity.py "$(RVIM_BIN)"
	python3 tests/callback_changes_container_parity.py "$(RVIM_BIN)"
	python3 tests/scope_holds_itself_parity.py "$(RVIM_BIN)"
	python3 tests/value_owners_parity.py "$(RVIM_BIN)"
	python3 tests/function_reference_release_parity.py "$(RVIM_BIN)"
	python3 tests/uv_threads_parity.py "$(RVIM_BIN)"
	python3 tests/error_tostring_raises_parity.py "$(RVIM_BIN)"
	python3 tests/function_name_of_value_parity.py "$(RVIM_BIN)"
	python3 tests/arglist_all_layout_parity.py "$(RVIM_BIN)"
	python3 tests/arglist_commands_parity.py "$(RVIM_BIN)"
	python3 tests/window_buffer_autocmd_steps_parity.py "$(RVIM_BIN)"
	python3 tests/command_under_listener_parity.py "$(RVIM_BIN)"
	python3 tests/option_read_leaves_window_parity.py "$(RVIM_BIN)"
	python3 tests/window_rotate_count_parity.py "$(RVIM_BIN)"
	python3 tests/msgpackparse_long_line_parity.py "$(RVIM_BIN)"
	python3 tests/number_too_large_parity.py "$(RVIM_BIN)"
	python3 tests/nothing_left_to_delete_parity.py "$(RVIM_BIN)"
	python3 tests/splice_undo_entry_parity.py "$(RVIM_BIN)"
	python3 tests/narrow_window_columns_parity.py "$(RVIM_BIN)"
	python3 tests/narrow_window_motion_parity.py "$(RVIM_BIN)"
	python3 tests/redirect_empty_text_parity.py "$(RVIM_BIN)"
	python3 tests/message_targets_parity.py "$(RVIM_BIN)"
	python3 tests/startup_arguments_parity.py "$(RVIM_BIN)"
	python3 tests/home_directory_name_parity.py "$(RVIM_BIN)"
	python3 tests/blank_run_edit_parity.py "$(RVIM_BIN)"
	python3 tests/include_search_parity.py "$(RVIM_BIN)"
	python3 tests/stuffed_keys_abbreviation_parity.py "$(RVIM_BIN)"
	python3 tests/dict_key_order_parity.py "$(RVIM_BIN)"
	python3 tests/closed_fold_ruler_parity.py "$(RVIM_BIN)"
	python3 tests/undo_fold_between_lines_parity.py "$(RVIM_BIN)"
	python3 tests/nested_manual_fold_parity.py "$(RVIM_BIN)"
	python3 tests/fold_window_copies_parity.py "$(RVIM_BIN)"
	python3 tests/redraw_random_edits_parity.py "$(RVIM_BIN)"
	python3 tests/window_size_extremes_parity.py "$(RVIM_BIN)"
	python3 tests/write_conversion_error_line_parity.py "$(RVIM_BIN)"
	python3 tests/command_file_options_parity.py "$(RVIM_BIN)"
	python3 tests/command_words_parity.py "$(RVIM_BIN)"
	python3 tests/command_steps_parity.py "$(RVIM_BIN)"
	python3 tests/command_name_lookup_parity.py "$(RVIM_BIN)"
	python3 tests/filesystem_call_parity.py "$(RVIM_BIN)"
	python3 tests/tabline_hidden_buffer_option_redraw.py "$(RVIM_BIN)"
	python3 tests/history_lazy_dedupe_regression.py "$(RVIM_BIN)"
	python3 tests/editorconfig_first_command_regression.py --bin "$(RVIM_BIN)"
	RVIM_BIN="$(RVIM_BIN)" python3 tests/intro_screen_verify.py
	python3 tests/clean_pty_rss_osc52_regression.py --bin "$(RVIM_BIN)"
	python3 tests/uv_exepath_parity.py "$(RVIM_BIN)"
	python3 tests/uv_rss_footprint_parity.py --bin "$(RVIM_BIN)"
	python3 tests/large_file_cycle_retention_regression.py --bin "$(RVIM_BIN)"
	python3 tests/source_open_by_kind_regression.py "$(RVIM_BIN)"
	python3 tests/autocmd_redo_save_regression.py "$(RVIM_BIN)"
	python3 tests/run_script_tests.py --bin "$(RVIM_BIN)"
	python3 tests/buffer_snapshot_parity.py "$(RVIM_BIN)"
	python3 tests/live_files_verify.py "$(RVIM_BIN)"
	python3 tests/swap_file_hard_end_verify.py "$(RVIM_BIN)"
	python3 tests/live_files_stress.py "$(RVIM_BIN)" --changes 300
	python3 tests/remote_ui_reattach_stress.py "$(RVIM_BIN)"
	python3 tests/lsp_completion_batch_parity.py "$(RVIM_BIN)"
	python3 tests/fs_event_close_parity.py "$(RVIM_BIN)"
	python3 tests/watch_stat_async_parity.py "$(RVIM_BIN)"
	python3 tests/embed_input_flush_parity.py --bin "$(RVIM_BIN)"
	python3 tests/ui_cursor_after_event_parity.py "$(RVIM_BIN)"
	python3 tests/change_while_drawing_parity.py "$(RVIM_BIN)"
	python3 tests/window_resize_while_drawing_parity.py "$(RVIM_BIN)"
	python3 tests/statuscolumn_moves_cursor_parity.py "$(RVIM_BIN)"
	python3 tests/list_switched_while_drawing_parity.py "$(RVIM_BIN)"
	python3 tests/highlight_while_drawing_parity.py "$(RVIM_BIN)"
	python3 tests/shell_output_shortened_parity.py "$(RVIM_BIN)"
	python3 tests/terminal_ui_flush_parity.py --bin "$(RVIM_BIN)"
	python3 tests/terminal_throttle_parity.py "$(RVIM_BIN)"
	python3 tests/screen_after_event_parity.py "$(RVIM_BIN)"
	python3 tests/word_complete_poll_parity.py "$(RVIM_BIN)"
	python3 tests/v032_size_trim_functional_parity.py --bin "$(RVIM_BIN)"
	python3 tests/lua_rpc_api_error_parity.py --bin "$(RVIM_BIN)"
	python3 tests/api_wrong_argument_sweep_parity.py "$(RVIM_BIN)"
	python3 tests/highlight_static_init_parity.py "$(RVIM_BIN)"
	python3 tests/ui_wave5_safe_rust_parity.py "$(RVIM_BIN)"
	python3 tests/v032_parity_relpath_regression.py --bin "$(RVIM_BIN)"
	python3 tests/swap_bg_writer_parity.py --bin "$(RVIM_BIN)"
	python3 tests/swap_idle_preserve_parity.py "$(RVIM_BIN)"
	python3 tests/swap_write_fsync_count_regression.py --bin "$(RVIM_BIN)"
	python3 tests/async_flush_parity.py "$(RVIM_BIN)"
	python3 tests/map_decode_once_regression.py --bin target/release/rvi
	python3 tests/key_read_cost_parity.py target/release/rvi
	python3 tests/join_live_options_parity.py "$(RVIM_BIN)"
	python3 tests/join_queued_interrupt_parity.py "$(RVIM_BIN)"
	python3 tests/join_mark_pass_regression.py --bin "$(RVIM_BIN)"
	python3 tests/regex_rs166_cache_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/regex_rs255_tilde_cache_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/regex_program_live_state_parity.py "$(RVIM_BIN)"
	python3 tests/regex_engine_fallback_owner_parity.py "$(RVIM_BIN)"
	python3 tests/regex_rs071_ic_simd_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/operators_rs045_batch_tilde_replace_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/operator_splice_parity.py "$(RVIM_BIN)"
	python3 tests/line_run_operators_parity.py "$(RVIM_BIN)"
	python3 tests/typed_operator_entries_parity.py "$(RVIM_BIN)"
	python3 tests/visual_block_span_parity.py "$(RVIM_BIN)"
	python3 tests/shada_history_read_parity.py "$(RVIM_BIN)"
	python3 tests/history_lines_parity.py "$(RVIM_BIN)"
	python3 tests/digraph_getchar_parity.py "$(RVIM_BIN)"
	python3 tests/mapping_records_parity.py "$(RVIM_BIN)"
	python3 tests/regex_rs072_first_byte_prefilter_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/regex_rs262_prefilter_offsets_parity.py "$(RVIM_BIN)"
	python3 tests/fuzzy_collect_other_buffer_parity.py "$(RVIM_BIN)"
	python3 tests/word_index_scan_order_parity.py "$(RVIM_BIN)"
	python3 tests/word_index_bytes_parity.py "$(RVIM_BIN)"
	python3 tests/completechanged_event_order_parity.py "$(RVIM_BIN)"
	python3 tests/join_cpo_q_cursor_parity.py "$(RVIM_BIN)"
	python3 tests/findfunc_e347_text_parity.py "$(RVIM_BIN)"
	python3 tests/file_name_lists_parity.py "$(RVIM_BIN)"
	python3 tests/regex_bt_optional_seq_error_parity.py "$(RVIM_BIN)"
	python3 tests/func_heredoc_trim_marker_parity.py "$(RVIM_BIN)"
	python3 tests/autocmd_fire_copies_regression.py "$(RVIM_BIN)"
	python3 tests/completion_rs057_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/ins_compl_arena_matrix_parity.py "$(RVIM_BIN)"
	python3 tests/source_lua_open_parity.py "$(RVIM_BIN)"
	python3 tests/source_script_reader_parity.py --bin "$(RVIM_BIN)"
	python3 tests/sort_float_nan_parity.py "$(RVIM_BIN)"
	python3 tests/add_highlight_fs_dirname_parity.py "$(RVIM_BIN)"
	python3 tests/source_unread_lines_parity.py "$(RVIM_BIN)"
	python3 tests/autocmd_pattern_parity.py "$(RVIM_BIN)"
	python3 tests/api_extmark_limit_group_name_parity.py "$(RVIM_BIN)"
	python3 tests/line_command_cursormoved_parity.py "$(RVIM_BIN)"
	python3 tests/listing_highlight_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_invalid_buffer_parity.py "$(RVIM_BIN)"
	python3 tests/autocmd_ascii_unicode_parity.py "$(RVIM_BIN)"
	python3 tests/autocmd_prescan_filetype_parity.py "$(RVIM_BIN)"
	python3 tests/tag_search_parity.py "$(RVIM_BIN)"
	python3 tests/tag_matches_parity.py "$(RVIM_BIN)"
	python3 tests/tagfile_replacement_parity.py "$(RVIM_BIN)"
	python3 tests/tag_filename_parity.py "$(RVIM_BIN)"
	python3 tests/tag_file_search_parity.py "$(RVIM_BIN)"
	python3 tests/file_search_parity.py "$(RVIM_BIN)"
	python3 tests/line_writers_parity.py "$(RVIM_BIN)"
	python3 tests/decoration_provider_error_limit_parity.py --bin "$(RVIM_BIN)"
	python3 tests/search_rs167_match_index_regression.py --bin "$(RVIM_BIN)"
	python3 tests/search_match_index_context_parity.py "$(RVIM_BIN)"
	python3 tests/search_inside_character_parity.py "$(RVIM_BIN)"
	python3 tests/search_in_command_parity.py "$(RVIM_BIN)"
	python3 tests/searchcount_on_bytes_fresh_parity.py "$(RVIM_BIN)"
	python3 tests/serverlist_peer_startswith_parity.py "$(RVIM_BIN)"
	python3 tests/memline_bulk_parity.py --bin "$(RVIM_BIN)"
	python3 tests/filepat_cache_parity.py --bin "$(RVIM_BIN)"
	python3 tests/pum_rs252_width_cache_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/lua_rs100_rs101_onkey_pcall_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/fuzzy_rs135_scratch_reuse_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/getcwd_autocmd_api_parity.py "$(RVIM_BIN)" "$(HOME)/.local/opt/nvim-0.12.6/bin/nvim"
	python3 tests/swap_identity_cache_parity.py --bin "$(RVIM_BIN)"
	python3 tests/swap_username_refresh_parity.py "$(RVIM_BIN)"
	python3 tests/fileio_bigfile_parity.py "$(RVIM_BIN)"
	python3 tests/breakindent_list_parity.py "$(RVIM_BIN)"
	python3 tests/listchars_drawing_parity.py "$(RVIM_BIN)"
	python3 tests/breakindent_direct_parity.py "$(RVIM_BIN)"
	python3 tests/breakindent_warm_cache_parity.py "$(RVIM_BIN)"
	python3 tests/tab_in_wrapped_indent_parity.py "$(RVIM_BIN)"
	python3 tests/substitute_literal_interrupt_parity.py "$(RVIM_BIN)"
	python3 tests/substitute_plain_ignorecase_parity.py "$(RVIM_BIN)"
	python3 tests/api_buf_win_call_parity.py "$(RVIM_BIN)"
	python3 tests/internal_format_extra_args_parity.py "$(RVIM_BIN)"
	python3 tests/errors_text_nvim_parity.py
	python3 tests/tier4_sub100k_parity.py target/release/rvi
	python3 tests/resolve_binary_argv_regression.py
	python3 tests/ts_bigfile_bg_parse_parity.py "$(RVIM_BIN)"
	python3 tests/ts_bg_parse_coalesce_verify.py "$(RVIM_BIN)"
	python3 tests/rs_035_ts_query_highlight_parity.py --bin "$(RVIM_BIN)"
	python3 tests/userfunc_vm_parity.py "$(RVIM_BIN)"
	python3 tests/userfunc_vm_error_parity.py "$(RVIM_BIN)"
	python3 tests/userfunc_compiled_line_copies.py "$(RVIM_BIN)"
	python3 tests/userfunc_slot_locals_parity.py "$(RVIM_BIN)"
	python3 tests/userfunc_expr_ast_parity.py "$(RVIM_BIN)"
	python3 tests/userfunc_vm_review_parity.py "$(RVIM_BIN)"
	python3 tests/finally_pending_parity.py "$(RVIM_BIN)"
	python3 tests/userfunc_compiled_lines_parity.py "$(RVIM_BIN)"
	python3 tests/userfunc_watched_lines_parity.py "$(RVIM_BIN)"
	python3 tests/write_chunk_copy_parity.py "$(RVIM_BIN)"
	python3 tests/hl_inspect_lazy_parity.py "$(RVIM_BIN)"
	python3 tests/userfunc_error_in_loop_parity.py "$(RVIM_BIN)"
	python3 tests/ins_compl_noop_leader_parity.py "$(RVIM_BIN)"
	python3 tests/ins_compl_scan_matrix_parity.py "$(RVIM_BIN)"
	python3 tests/tui_terminfo_matrix_parity.py "$(RVIM_BIN)"
	python3 tests/mkdir_concurrent_parity.py "$(RVIM_BIN)"
	python3 tests/autocomplete_leader_change_mark_parity.py "$(RVIM_BIN)"
	python3 tests/g_ctrl_g_parity.py "$(RVIM_BIN)"
	python3 tests/option_flag_words_parity.py "$(RVIM_BIN)"
	python3 tests/frame_tree_parity.py "$(RVIM_BIN)"
	python3 tests/option_bool_storage_parity.py "$(RVIM_BIN)"
	python3 tests/option_number_storage_parity.py "$(RVIM_BIN)"
	python3 tests/tabpage_parity.py "$(RVIM_BIN)"
	python3 tests/tab_close_autocmd_parity.py "$(RVIM_BIN)"
	python3 tests/write_rename_autocmd_parity.py "$(RVIM_BIN)"
	python3 tests/buffer_wiped_autocmd_parity.py "$(RVIM_BIN)"
	python3 tests/autocmd_names_parity.py "$(RVIM_BIN)"
	python3 tests/regex_match_owner_parity.py "$(RVIM_BIN)"
	python3 tests/quickfix_autocmd_parity.py "$(RVIM_BIN)"
	python3 tests/quickfix_stack_lifetime_parity.py "$(RVIM_BIN)"
	python3 tests/quickfix_entries_parity.py "$(RVIM_BIN)"
	python3 tests/abbreviated_words_parity.py "$(RVIM_BIN)"
	python3 tests/second_mark_command_parity.py "$(RVIM_BIN)"
	python3 tests/optionset_closes_window_parity.py "$(RVIM_BIN)"
	python3 tests/diffexpr_windows_parity.py "$(RVIM_BIN)"
	python3 tests/wide_integer_to_lua_parity.py "$(RVIM_BIN)"
	python3 tests/uv_system_answers_parity.py "$(RVIM_BIN)"
	python3 tests/fold_line_change_sequence_parity.py "$(RVIM_BIN)"
	python3 tests/fold_impossible_command_parity.py "$(RVIM_BIN)"
	python3 tests/ui_resize_window_grid_parity.py "$(RVIM_BIN)"
	python3 tests/ui_grid_size_sweep_parity.py "$(RVIM_BIN)"
	python3 tests/window_match_id_parity.py "$(RVIM_BIN)"
	python3 tests/click_table_parity.py "$(RVIM_BIN)"
	python3 tests/tag_stack_parity.py "$(RVIM_BIN)"
	python3 tests/window_jump_list_parity.py "$(RVIM_BIN)"
	python3 tests/window_match_list_parity.py "$(RVIM_BIN)"
	python3 tests/window_float_config_parity.py "$(RVIM_BIN)"
	python3 tests/option_string_storage_parity.py "$(RVIM_BIN)"
	python3 tests/option_operations_parity.py "$(RVIM_BIN)"
	python3 tests/option_list_parts_parity.py "$(RVIM_BIN)"
	python3 tests/increment_hex_case_parity.py "$(RVIM_BIN)"
	python3 tests/funcref_tv_equal_parity.py "$(RVIM_BIN)"
	python3 tests/cmdwin_nested_cmdline_completion_parity.py "$(RVIM_BIN)"
	python3 tests/charsearch_till_backward_parity.py "$(RVIM_BIN)"
	python3 tests/visual_repeat_after_gj_parity.py "$(RVIM_BIN)"
	python3 tests/jk_column_after_operator_parity.py "$(RVIM_BIN)"
	python3 tests/w_valid_named_flags_verify.py
	python3 tests/reg_executing_getchar_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_underline_fast_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_underline_shortcuts_parity.py "$(RVIM_BIN)"
	python3 tests/search_index_buffer_reuse_parity.py "$(RVIM_BIN)"
	python3 tests/builtin_error_text_parity.py "$(RVIM_BIN)"
	python3 tests/regex_reversed_group_parity.py "$(RVIM_BIN)"
	python3 tests/regex_open_group_backref_parity.py "$(RVIM_BIN)"
	python3 tests/regex_capture_of_earlier_text_parity.py "$(RVIM_BIN)"
	python3 tests/regex_zs_in_look_around_parity.py "$(RVIM_BIN)"
	python3 tests/conceal_line_provider_calls_parity.py "$(RVIM_BIN)"
	python3 tests/current_window_leaves_command_parity.py "$(RVIM_BIN)"
	python3 tests/ffi_current_window_write_parity.py "$(RVIM_BIN)"
	python3 tests/ffi_listener_leaves_window_parity.py "$(RVIM_BIN)"
	python3 tests/regex_backref_over_lines_parity.py "$(RVIM_BIN)"
	python3 tests/regex_kept_message_parity.py "$(RVIM_BIN)"
	python3 tests/spell_ownsyntax_wordlist_parity.py "$(RVIM_BIN)"
	python3 tests/spell_ownsyntax_reload_parity.py "$(RVIM_BIN)"
	python3 tests/syntax_block_state_parity.py "$(RVIM_BIN)"
	python3 tests/spell_missing_reload_parity.py "$(RVIM_BIN)"
	python3 tests/spelllang_parse_parity.py "$(RVIM_BIN)"
	python3 tests/spell_suggest_command_parity.py "$(RVIM_BIN)"
	python3 tests/line_byte_offset_parity.py "$(RVIM_BIN)"
	python3 tests/large_file_late_listener_parity.py "$(RVIM_BIN)"
	python3 tests/deleted_size_matrix_parity.py "$(RVIM_BIN)"
	python3 tests/line_start_memory_parity.py "$(RVIM_BIN)"
	python3 tests/line_edit_services_parity.py "$(RVIM_BIN)"
	python3 tests/line_height_parity.py "$(RVIM_BIN)"
	python3 tests/encode_error_text_parity.py "$(RVIM_BIN)"
	python3 tests/matchfuzzy_long_pattern_parity.py "$(RVIM_BIN)"
	python3 tests/fuzzy_match_parity.py "$(RVIM_BIN)"
	python3 tests/option_callbacks_parity.py "$(RVIM_BIN)"
	python3 tests/ff_mac_transchar_parity.py "$(RVIM_BIN)"
	python3 tests/virtual_op_reset_parity.py "$(RVIM_BIN)"
	python3 tests/getcwd_window_lookup_parity.py "$(RVIM_BIN)"
	python3 tests/scoped_variable_builtins_parity.py "$(RVIM_BIN)"
	python3 tests/previous_context_mark_parity.py "$(RVIM_BIN)"
	python3 tests/mark_motion_command_parity.py "$(RVIM_BIN)"
	python3 tests/modechanged_operator_pending_parity.py "$(RVIM_BIN)"
	python3 tests/command_operator_state_parity.py "$(RVIM_BIN)"
	python3 tests/cursor_command_matrix_parity.py "$(RVIM_BIN)"
	python3 tests/window_cursor_write_check.py
	python3 tests/bundled_pack_help_tags_verify.py "$(RVIM_BIN)"
	python3 tests/markset_autocmd_parity.py "$(RVIM_BIN)"
	python3 tests/cindent_trailing_comment_parity.py "$(RVIM_BIN)"
	python3 tests/comments_option_parity.py "$(RVIM_BIN)"
	python3 tests/search_cleared_pattern_parity.py "$(RVIM_BIN)"
	python3 tests/search_pattern_slots_parity.py "$(RVIM_BIN)"
	python3 tests/shada_saved_patterns_parity.py "$(RVIM_BIN)"
	python3 tests/shada_damaged_entry_message_parity.py "$(RVIM_BIN)"
	python3 tests/ex_loop_lines_parity.py "$(RVIM_BIN)"
	python3 tests/diffanchors_address_parity.py "$(RVIM_BIN)"
	python3 tests/list_walk_parity.py "$(RVIM_BIN)"
	python3 tests/dict_walk_parity.py "$(RVIM_BIN)"
	python3 tests/state_across_user_code_parity.py "$(RVIM_BIN)"
	python3 tests/interrupt_exception_parity.py "$(RVIM_BIN)"
	python3 tests/event_dict_env_parity.py "$(RVIM_BIN)"
	python3 tests/large_file_private_snapshot_parity.py "$(RVIM_BIN)"
	python3 tests/large_file_operation_matrix_parity.py target/release/rvi
	python3 tests/list_command_highlight_parity.py "$(RVIM_BIN)"
	python3 tests/message_user_text_parity.py "$(RVIM_BIN)"
	python3 tests/message_unprintable_text_parity.py "$(RVIM_BIN)"
	python3 tests/function_name_parity.py "$(RVIM_BIN)"
	python3 tests/file_functions_parity.py "$(RVIM_BIN)"
	python3 tests/lvalue_assignment_parity.py "$(RVIM_BIN)"
	python3 tests/lvalue_container_removed_parity.py "$(RVIM_BIN)"
	python3 tests/echo_execute_parity.py "$(RVIM_BIN)"
	python3 tests/let_special_target_parity.py "$(RVIM_BIN)"
	python3 tests/let_several_targets_parity.py "$(RVIM_BIN)"
	python3 tests/locks_of_variables_parity.py "$(RVIM_BIN)"
	python3 tests/long_path_parity.py "$(RVIM_BIN)"
	python3 tests/large_file_crash_recovery_parity.py "$(RVIM_BIN)"
	python3 tests/large_file_swap_image_parity.py "$(RVIM_BIN)"
	python3 tests/file_truncated_during_load_regression.py "$(RVIM_BIN)"
	python3 tests/expr_parser_cursor_parity.py "$(RVIM_BIN)"
	python3 tests/linux_manual_workflow_verify.py
	python3 tests/user_dirs_untouched_verify.py "$(RVIM_BIN)"
	python3 tests/check_no_real_opener.py
	python3 tests/redraw_showcmd_parity.py --bin "$(RVIM_BIN)"
	python3 tests/getvcol_parity.py --bin "$(RVIM_BIN)"
	python3 tests/cindent_rs235_cinkeys_parity_regression.py --bin "$(RVIM_BIN)"
	python3 tests/sort_ignore_case_locale_parity.py --bin "$(RVIM_BIN)"
	python3 tests/open_line_comment_leader_parity.py --bin "$(RVIM_BIN)"
	python3 tests/open_line_matrix_parity.py "$(RVIM_BIN)"
	python3 tests/largefile_invariants_parity.py --bin "$(RVIM_BIN)"
	python3 tests/dd_empty_buf_mark_adjust_parity.py --bin "$(RVIM_BIN)"
	python3 tests/luv_misc_arg_validation_parity.py --bin "$(RVIM_BIN)"
	python3 tests/api_edit_cursor_parity.py "$(RVIM_BIN)"
	python3 tests/on_lines_deleted_size_parity.py "$(RVIM_BIN)"
	python3 tests/refused_edit_state_parity.py "$(RVIM_BIN)"
	python3 tests/preinsert_completion_parity.py "$(RVIM_BIN)"
	python3 tests/completion_match_list_parity.py "$(RVIM_BIN)"
	python3 tests/ctrl_x_mode_chain_parity.py "$(RVIM_BIN)"
	python3 tests/search_message_chain_parity.py "$(RVIM_BIN)"
	python3 tests/truncated_undofile_message_parity.py "$(RVIM_BIN)"
	python3 tests/undo_forget_undofile_parity.py "$(RVIM_BIN)"
	python3 tests/early_change_parity.py "$(RVIM_BIN)"
	python3 tests/edge_ids_and_sizes_parity.py "$(RVIM_BIN)"
	python3 tests/text_call_cost_parity.py target/release/rvi
	python3 tests/long_text_time_parity.py target/release/rvi
	python3 tests/write_failure_matrix_parity.py "$(RVIM_BIN)"
	python3 tests/mkdir_recurse_parity.py "$(RVIM_BIN)"
	python3 tests/file_query_parity.py "$(RVIM_BIN)"
	python3 tests/log_file_parity.py "$(RVIM_BIN)"
	python3 tests/undofile_names_messages_parity.py "$(RVIM_BIN)"
	python3 tests/empty_buffer_line_parity.py "$(RVIM_BIN)"
	python3 tests/empty_buffer_origin_parity.py "$(RVIM_BIN)"
	python3 tests/statusline_malformed_items_parity.py "$(RVIM_BIN)"
	python3 tests/scrollbind_new_windows_parity.py "$(RVIM_BIN)"
	python3 tests/diff_wipe_undrawn_folds_parity.py "$(RVIM_BIN)"
	python3 tests/diff_window_botline_parity.py "$(RVIM_BIN)"
	python3 tests/diff_topfill_scrolloff_parity.py "$(RVIM_BIN)"
	python3 tests/diff_inline_missing_line_parity.py "$(RVIM_BIN)"
	python3 tests/linebreak_topline_parity.py "$(RVIM_BIN)"
	python3 tests/line_cell_columns_parity.py "$(RVIM_BIN)"
	python3 tests/line_read_paths_parity.py "$(RVIM_BIN)"
	python3 tests/autocmd_context_parity.py "$(RVIM_BIN)"
	python3 tests/extmark_kinds_edit_parity.py "$(RVIM_BIN)"
	python3 tests/extmark_walk_change_parity.py "$(RVIM_BIN)"
	python3 tests/extmark_large_id_parity.py "$(RVIM_BIN)"
	python3 tests/substitute_function_arguments_parity.py "$(RVIM_BIN)"
	python3 tests/getscriptinfo_variables_parity.py "$(RVIM_BIN)"
	python3 tests/null_value_uses_parity.py "$(RVIM_BIN)"
	python3 tests/mark_callback_reentry_parity.py "$(RVIM_BIN)"
	python3 tests/function_error_line_parity.py "$(RVIM_BIN)"
	python3 tests/cmdline_cursor_column_parity.py "$(RVIM_BIN)"
	python3 tests/user_function_table_parity.py "$(RVIM_BIN)"
	python3 tests/running_body_parity.py "$(RVIM_BIN)"
	python3 tests/script_diff_commands_parity.py "$(RVIM_BIN)"
	python3 tests/command_address_modifier_parity.py "$(RVIM_BIN)"
	python3 tests/table_commands_parity.py "$(RVIM_BIN)"
	python3 tests/lua_host_calls_parity.py "$(RVIM_BIN)"
	python3 tests/execution_stack_parity.py "$(RVIM_BIN)"
	python3 tests/command_argument_parity.py "$(RVIM_BIN)"
	python3 tests/inccommand_preview_parity.py "$(RVIM_BIN)"
	python3 tests/command_modifier_abbreviation_parity.py "$(RVIM_BIN)"
	python3 tests/utf_index_broken_text_parity.py "$(RVIM_BIN)"
	python3 tests/typed_builtin_values_parity.py "$(RVIM_BIN)"
	python3 tests/undo_global_marks_line2byte_parity.py "$(RVIM_BIN)"
	python3 tests/undo_tree_parity.py "$(RVIM_BIN)"
	python3 tests/undo_forget_first_parity.py "$(RVIM_BIN)"
	python3 tests/word_run_motion_parity.py "$(RVIM_BIN)"
	python3 tests/plain_rows_walk_parity.py "$(RVIM_BIN)"
	python3 tests/letter_case_parity.py "$(RVIM_BIN)"
	python3 tests/syntax_look_screen_parity.py "$(RVIM_BIN)"
	python3 tests/undo_number_buffer_reuse_parity.py "$(RVIM_BIN)"
	python3 tests/comment_search_back_parity.py "$(RVIM_BIN)"
	python3 tests/bracket_search_parity.py "$(RVIM_BIN)"
	python3 tests/complete_broken_text_parity.py "$(RVIM_BIN)"
	python3 tests/startup_tab_screen_size_parity.py "$(RVIM_BIN)"
	python3 tests/screen_grid_owner_parity.py "$(RVIM_BIN)"
	python3 tests/syntax_state_parity.py "$(RVIM_BIN)"
	python3 tests/win_config_split_size_parity.py "$(RVIM_BIN)"
	python3 tests/conversion_users_parity.py "$(RVIM_BIN)"
	python3 tests/shada_oldfiles_order_parity.py "$(RVIM_BIN)"
	python3 tests/reload_read_handler_screen_parity.py "$(RVIM_BIN)"
	python3 tests/cmdline_typeahead_redraw_parity.py "$(RVIM_BIN)"
	python3 tests/incsearch_next_character_parity.py "$(RVIM_BIN)"
	python3 tests/sleep_cursor_parity.py "$(RVIM_BIN)"
	python3 tests/key_input_parity.py "$(RVIM_BIN)"
	python3 tests/script_files_parity.py "$(RVIM_BIN)"
	python3 tests/insert_pending_key_parity.py "$(RVIM_BIN)"
	python3 tests/literal_code_parity.py "$(RVIM_BIN)"
	python3 tests/insert_typed_text_parity.py "$(RVIM_BIN)"
	python3 tests/key_burst_event_order_parity.py "$(RVIM_BIN)"
	python3 tests/jumpoptions_view_new_window_parity.py "$(RVIM_BIN)"
	python3 tests/handle_lookup_parity.py "$(RVIM_BIN)"
	python3 tests/buffer_gone_in_callback_parity.py "$(RVIM_BIN)"
	python3 tests/window_keeps_a_live_buffer_verify.py "$(RVIM_BIN)"
	python3 tests/buffer_marks_parity.py "$(RVIM_BIN)"
	python3 tests/change_list_parity.py "$(RVIM_BIN)"
	python3 tests/lpeg_json_parity_bugs_38_40.py --bin "$(RVIM_BIN)"
	python3 tests/lpeg_match_limits_parity.py "$(RVIM_BIN)"
	python3 tests/lpeg_compiler_parity.py "$(RVIM_BIN)"
	python3 tests/lpeg_constructor_parity.py "$(RVIM_BIN)"
	python3 tests/lpeg_numbers_parity.py "$(RVIM_BIN)"
	python3 tests/screen_size_without_ui_parity.py "$(RVIM_BIN)"
	python3 tests/c_string_names_parity.py "$(RVIM_BIN)"
	python3 tests/api_text_nul_parity.py "$(RVIM_BIN)"
	python3 tests/api_text_names_parity.py "$(RVIM_BIN)"
	python3 tests/belloff_kinds_parity.py "$(RVIM_BIN)"
	python3 tests/treesitter_edit_match_parity.py "$(RVIM_BIN)"
	python3 tests/treesitter_replace_lines_parity.py "$(RVIM_BIN)"
	python3 tests/treesitter_parse_inside_change_parity.py "$(RVIM_BIN)"
	python3 tests/treesitter_highlight_layers_parity.py "$(RVIM_BIN)"
	python3 tests/ts_parse_pool_parity.py "$(RVIM_BIN)"
	python3 tests/ts_lookahead_hl_parity.py "$(RVIM_BIN)"
	python3 tests/ts_parse_slice_order_parity.py "$(RVIM_BIN)"
	python3 tests/option_boolean_scopes_parity.py "$(RVIM_BIN)"
	python3 tests/line_changes_in_place_parity.py "$(RVIM_BIN)"
	python3 tests/line_width_in_listener_parity.py "$(RVIM_BIN)"
	python3 tests/readonly_warning_listener_parity.py "$(RVIM_BIN)"
	python3 tests/quick_search_characters_parity.py "$(RVIM_BIN)"
	python3 tests/quick_search_random_parity.py "$(RVIM_BIN)"
	python3 tests/search_second_round_parity.py "$(RVIM_BIN)"
	python3 tests/kept_program_options_parity.py "$(RVIM_BIN)"
	python3 tests/lua_callback_errors_parity.py "$(RVIM_BIN)"
	python3 tests/overlong_characters_parity.py "$(RVIM_BIN)"
	python3 tests/ignore_case_length_parity.py "$(RVIM_BIN)"
	python3 tests/quit_exit_status_parity.py "$(RVIM_BIN)"
	python3 tests/deadly_signal_exit_parity.py "$(RVIM_BIN)"
	python3 tests/ffi_owned_memory_parity.py "$(RVIM_BIN)"
	python3 tests/ffi_plugin_names_parity.py "$(RVIM_BIN)"
	python3 tests/job_env_values_parity.py "$(RVIM_BIN)"
	python3 tests/dict_watcher_scope_gc_verify.py "$(RVIM_BIN)"
	python3 tests/call_scopes_released_parity.py "$(RVIM_BIN)"
	python3 tests/ffi_commands_and_options_parity.py "$(RVIM_BIN)"
	python3 tests/stderr_full_pipe_parity.py "$(RVIM_BIN)"
	python3 tests/ffi_test_override_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_count_order_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_lifecycle_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_show_at_once_parity.py "$(RVIM_BIN)"
	python3 tests/string_append_cost_parity.py "$(RVIM_BIN)"
	python3 tests/value_command_cost_parity.py target/release/rvi
	python3 tests/variable_name_parity.py "$(RVIM_BIN)"
	python3 tests/dict_typed_reads_parity.py "$(RVIM_BIN)"
	python3 tests/options_dict_errors_parity.py "$(RVIM_BIN)"
	python3 tests/dict_builders_parity.py "$(RVIM_BIN)"
	python3 tests/list_builders_parity.py "$(RVIM_BIN)"
	python3 tests/owned_handles_parity.py "$(RVIM_BIN)"
	python3 tests/event_scopes_parity.py "$(RVIM_BIN)"
	python3 tests/partials_parity.py "$(RVIM_BIN)"
	python3 tests/script_call_values_parity.py "$(RVIM_BIN)"
	python3 tests/function_text_parity.py "$(RVIM_BIN)"
	python3 tests/blob_value_parity.py "$(RVIM_BIN)"
	python3 tests/list_dict_change_parity.py "$(RVIM_BIN)"
	python3 tests/dict_order_parity.py "$(RVIM_BIN)"
	python3 tests/call_frame_parity.py "$(RVIM_BIN)"
	python3 tests/dict_watcher_parity.py "$(RVIM_BIN)"
	python3 tests/silent_error_place_parity.py "$(RVIM_BIN)"
	python3 tests/lua_error_raise_parity.py "$(RVIM_BIN)"
	python3 tests/compound_assign_parity.py "$(RVIM_BIN)"
	python3 tests/linebreak_illegal_byte_parity.py "$(RVIM_BIN)"
	python3 tests/illegal_utf8_cursor_parity.py "$(RVIM_BIN)"
	python3 tests/cut_character_cluster_parity.py "$(RVIM_BIN)"
	python3 tests/spell_suggest_tie_order_parity.py "$(RVIM_BIN)"
	python3 tests/spelllang_empty_item_parity.py "$(RVIM_BIN)"
	python3 tests/mkspell_word_order_parity.py "$(RVIM_BIN)"
	python3 tests/spell_suggest_case_parity.py "$(RVIM_BIN)"
	python3 tests/cmdline_pum_place_parity.py "$(RVIM_BIN)"
	python3 tests/ext_menu_lock_parity.py "$(RVIM_BIN)"
	python3 tests/menu_tree_change_parity.py "$(RVIM_BIN)"
	python3 tests/winline_text_parity.py "$(RVIM_BIN)"
	python3 tests/command_line_levels_parity.py "$(RVIM_BIN)"
	python3 tests/command_line_errors_in_terminal_parity.py "$(RVIM_BIN)"
	python3 tests/command_argument_texts_parity.py "$(RVIM_BIN)"
	python3 tests/uv_argument_error_parity.py "$(RVIM_BIN)"
	python3 tests/uv_text_parity.py "$(RVIM_BIN)"
	python3 tests/lua_reference_lifecycle_parity.py "$(RVIM_BIN)"
	python3 tests/uv_handle_lifecycle_parity.py "$(RVIM_BIN)"
	python3 tests/listing_prompt_event_parity.py "$(RVIM_BIN)"
	python3 tests/ltag_location_list_parity.py "$(RVIM_BIN)"
	python3 tests/syntax_list_keywords_parity.py "$(RVIM_BIN)"
	python3 tests/pattern_not_found_text_parity.py "$(RVIM_BIN)"
	python3 tests/fold_line_match_attributes_parity.py "$(RVIM_BIN)"
	python3 tests/readblob_size_parity.py "$(RVIM_BIN)"
	python3 tests/fold_marker_recompute_parity.py "$(RVIM_BIN)"
	python3 tests/fold_method_cost_parity.py "$(RVIM_BIN)"
	python3 tests/option_derived_state_parity.py "$(RVIM_BIN)"
	python3 tests/option_number_limits_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_list_alias_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_odd_values_parity.py "$(RVIM_BIN)"
	python3 tests/diagnostic_handlers_between_parity.py "$(RVIM_BIN)"
	python3 tests/quick_way_refusals_parity.py "$(RVIM_BIN)"
	python3 tests/uniq_parity.py "$(RVIM_BIN)"
	python3 tests/path_name_helpers_parity.py "$(RVIM_BIN)"
	python3 tests/sort_numeric_parity.py "$(RVIM_BIN)"
	python3 tests/sort_sequence_parity.py "$(RVIM_BIN)"
	python3 tests/text_entry_kernels_parity.py "$(RVIM_BIN)"
	python3 tests/let_listing_parity.py "$(RVIM_BIN)"
	python3 tests/vim_variable_store_parity.py "$(RVIM_BIN)"
	python3 tests/variable_lookup_parity.py "$(RVIM_BIN)"
	python3 tests/command_expression_parity.py "$(RVIM_BIN)"
	python3 tests/value_encoding_parity.py "$(RVIM_BIN)"
	python3 tests/character_width_table_parity.py "$(RVIM_BIN)"
	python3 tests/pattern_end_tabstop_parity.py "$(RVIM_BIN)"
	python3 tests/tui_resize_wrap_parity.py "$(RVIM_BIN)"
	python3 tests/quickfix_name_cache_parity.py "$(RVIM_BIN)"
	python3 tests/check_test_worktree_clean.py
	rm -rf build/test-xdg

verify:
	VIMRUNTIME="$(CURDIR)/runtime" "$(ORACLE_NVIM)" -u NONE -i NONE --headless -l tests/gettext_feature.lua
	VIMRUNTIME="$(CURDIR)/runtime" build/reovim/bin/nvim -u NONE -i NONE --headless -l tests/gettext_feature.lua
	python3 scripts/regex_probe_verify.py --lua-script --probe tests/normal_long_count_probe.lua
	python3 scripts/window_ui_verify.py --probe tests/cmdwin_multigrid_probe.lua
	python3 tests/probe_mismatch_report.py
	python3 scripts/verify.py --config "$(CONFIG)"
	python3 scripts/evaluator_verify.py
	python3 scripts/continuation_verify.py
	python3 scripts/regex_probe_verify.py
	python3 scripts/navigation_verify.py
	python3 scripts/window_verify.py
	python3 scripts/regex_probe_verify.py --probe tests/syntax_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/syntax_keyword_advance_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/nfa_epsilon_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/buffer_write_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/write_convert_ascii_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/changedtick_probe.lua
	python3 tests/grid_row_outside_screen_verify.py
	python3 scripts/regex_probe_verify.py --probe tests/buffer_kind_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/cmdheight_no_room_probe.lua
	python3 scripts/window_ui_verify.py
	python3 scripts/window_ui_verify.py --probe tests/cmdwin_entry_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/bt_repeat_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/bt_lazy_any_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/connected_ascii_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/input_highlight_conversion_error_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/grapheme_regex_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/completion_match_number_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/keyword_regex_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/set_completion_shared_values_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/helplang_option_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/flag_list_multibyte_probe.lua
	python3 tests/popup_mousemoveevent_verify.py
	python3 tests/popup_redraw_hl_ns_verify.py
	python3 scripts/regex_probe_verify.py --probe tests/feedkeys_no_flags_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/json_encode_overlong_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/api_handle_lookup_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/ext_messages_kind_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/sort_ignore_case_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/keymap_init_key_typed_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/syntax_status_message_probe.lua
	python3 tests/buffer_write_probe_path_independence.py
	python3 scripts/regex_probe_verify.py --probe tests/count_ignore_case_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/spell_cluster_name_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/pattern_delimiter_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/compiler_runtime_files_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/substitute_delimiter_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/redir_variable_name_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/plines_fold_query_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/has_shell_error_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/char_motion_cursor_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/getreg_default_register_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/memline_chunk_append_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/colorcolumn_option_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/breakindent_cache_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/word_motion_cursor_probe.lua
	python3 tests/options_no_mangle_removal_verify.py
	python3 scripts/regex_probe_verify.py --probe tests/buffer_argument_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/read_utf8_validation_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/parse_cmd_order_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/lint_gate_paths_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/option_set_errors_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/map_slot_copy_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/nvim_eval_error_oob_probe.lua
	python3 scripts/regex_probe_verify.py --probe tests/ls_path_ts_inspect_probe.lua
	python3 tests/port_cjson_verify.py
	python3 tests/ex_eval_throwpoint_try_catch_verify.py

verify-render:
	python3 scripts/render_verify.py

run:
	@if [ ! -x build/stable/bin/nvim ]; then \
		echo "No stable reovim snapshot. Build and verify this release branch, then run make release." >&2; \
		exit 1; \
	fi
	./rvim -u "$(CONFIG)"

# Explicitly publish a verified development build; make build never updates rvim.
# Development `make promote` defaults to non-PGO for fast iteration (`REOVIM_USE_PGO=1` to opt in).
promote:
	python3 scripts/promote.py $(if $(filter 1,$(REOVIM_USE_PGO)),--pgo,)

# Freeze the release build and its runtime for the user-facing launcher.
# Release builds default to PGO + order_file (`REOVIM_USE_PGO=0` to disable).
release:
ifeq ($(filter 0,$(REOVIM_USE_PGO)),0)
	python3 scripts/promote.py
else
	$(MAKE) build-pgo
	python3 scripts/promote.py --pgo
endif

# Build and publish the PGO + order_file binary to build/stable (`./rvim`).
release-pgo: build-pgo
	python3 scripts/promote.py --pgo

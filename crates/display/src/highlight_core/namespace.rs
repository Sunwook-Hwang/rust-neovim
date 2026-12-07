//! Namespace/provider caches and per-window attribute state.
use super::*;
use crate::decoration;
unsafe fn provider(id: i32) -> *mut decoration::Provider {
    unsafe { decoration::reovim_get_decor_provider(id, true) }
}
fn empty_color() -> ColorItem {
    ColorItem {
        attr: -1,
        link: -1,
        version: -1,
        default: false,
        global: false,
    }
}

fn resolve_active_namespace(ns_fast: i32, ns_win: i32, ns_global: i32) -> i32 {
    if ns_fast > 0 {
        ns_fast
    } else if ns_win >= 0 {
        ns_win
    } else {
        ns_global
    }
}

fn resolve_ns_get_hl(item: ColorItem, valid: bool, link: bool, nodefault: bool) -> (i32, bool) {
    if (item.default && nodefault) || !valid {
        return (-1, false);
    }
    if link {
        if item.attr >= 0 {
            return (0, false);
        }
        (item.link, item.global)
    } else {
        (item.attr, false)
    }
}

fn resolve_window_normal_attr(
    internal_float: bool,
    float_attr: i32,
    ns: i32,
    attrs_normal: i32,
    active_float_attr: i32,
    default_float_attr: i32,
) -> i32 {
    if internal_float && float_attr != 0 && ns > 0 {
        float_attr
    } else if attrs_normal > 0 {
        attrs_normal
    } else if internal_float {
        if active_float_attr > 0 {
            active_float_attr
        } else {
            default_float_attr
        }
    } else {
        0
    }
}

fn select_win_bg_attr(
    ns_fast: i32,
    is_current: bool,
    local_attr: i32,
    active_normal: i32,
    active_inactive: i32,
) -> i32 {
    if ns_fast < 0 && local_attr != 0 {
        return local_attr;
    }
    if is_current || active_inactive == 0 {
        active_normal
    } else {
        active_inactive
    }
}
/// # Safety
/// Namespace/group/dictionary and provider storage obey Native definition lifetimes.
pub unsafe extern "C" fn ns_hl_def(
    ns: i32,
    id: i32,
    attrs: HlAttrs,
    link: i32,
    dict: *mut dictionary::KeyHighlight,
) {
    unsafe {
        if ns == 0 {
            debug_assert!(!dict.is_null());
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_set_hl_group(
                id,
                attrs,
                dict.cast(),
                link,
            );
            return;
        }
        let key = ColorKey {
            namespace: ns,
            group: id,
        };
        if attrs.rgb_ae_attr & 0x2000 != 0
            && !maps::reovim_map_ref(
                super::namespace_colors(),
                ptr::addr_of!(key).cast(),
                8,
                4,
                mem::size_of::<ColorItem>(),
                ptr::null_mut(),
            )
            .is_null()
        {
            return;
        }
        provider(ns);
        let attr = if link > 0 {
            -1
        } else {
            hl_get_syn_attr(ns, id, attrs)
        };
        // Attribute/UI callbacks can relocate the provider array.
        let p = provider(ns);
        let item = ColorItem {
            attr,
            link,
            version: (*p).hl_valid,
            default: attrs.rgb_ae_attr & 0x2000 != 0,
            global: attrs.rgb_ae_attr & 0x4000 != 0,
        };
        map_put(
            super::namespace_colors(),
            ptr::addr_of!(key).cast(),
            8,
            4,
            item,
        );
        (*p).hl_cached = false;
    }
}
/// # Safety
/// Namespace pointer is writable; callbacks may relocate providers and group tables.
pub unsafe extern "C" fn ns_get_hl(ns: *mut i32, id: i32, link: bool, nodefault: bool) -> i32 {
    unsafe {
        if *ns == 0 {
            return -1;
        }
        if *ns < 0 {
            if *super::ns_active() <= 0 {
                return -1;
            }
            *ns = *super::ns_active();
        }
        let namespace = *ns;
        let p = provider(namespace);
        let key = ColorKey {
            namespace,
            group: id,
        };
        let mut item = map_get(
            super::namespace_colors(),
            ptr::addr_of!(key).cast(),
            8,
            4,
            empty_color(),
        );
        let mut valid = item.version >= (*p).hl_valid;
        if !valid
            && (*p).highlight != crate::decoration::NO_REF
            && *super::namespace_recursive() == 0
        {
            let mut arguments = [
                integer(namespace as i64),
                string(crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2name(
                    id,
                )),
                boolean(link),
            ];
            let array = ApiArray {
                size: 3,
                capacity: 3,
                items: arguments.as_mut_ptr(),
            };
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            let reference = (*p).highlight;
            *super::namespace_recursive() += 1;
            let ret = call_definition(reference, array, &mut error);
            *super::namespace_recursive() -= 1;
            let mut fallback = true;
            let mut temporary = false;
            let mut attrs = empty_attrs();
            if ret.kind == 6 {
                fallback = false;
                let mut dict: dictionary::KeyHighlight = mem::zeroed();
                if crate::highlight::core::retired::reovim_hl_convert_definition(
                    ptr::addr_of_mut!(dict).cast(),
                    ret.data.dict,
                    &mut error,
                ) {
                    attrs = dictionary::dict2hlattrs(
                        &mut dict,
                        true,
                        &mut item.link,
                        ptr::null(),
                        &mut error,
                    );
                    fallback = if dict.present & super::retired::MASKS[31] != 0 {
                        dict.fallback
                    } else {
                        true
                    };
                    temporary = dict.fallback;
                    if item.link >= 0 {
                        fallback = true;
                    }
                }
            }
            item.attr = if fallback {
                -1
            } else {
                hl_get_syn_attr(namespace, id, attrs)
            };
            // Definition/UI callbacks may have grown the provider array: reacquire before reading version.
            let p = provider(namespace);
            item.version = (*p).hl_valid - i32::from(temporary);
            item.default = attrs.rgb_ae_attr & 0x2000 != 0;
            item.global = attrs.rgb_ae_attr & 0x4000 != 0;
            map_put(
                super::namespace_colors(),
                ptr::addr_of!(key).cast(),
                8,
                4,
                item,
            );
            valid = true;
        }
        let (result, reset_global) = resolve_ns_get_hl(item, valid, link, nodefault);
        if reset_global {
            *ns = 0;
        }
        result
    }
}
/// # Safety
/// Global namespace pointers and attribute caches are Native-owned and live.
pub unsafe extern "C" fn hl_check_ns() -> bool {
    // SAFETY: Namespace globals and maps are initialized and live for the editor process.
    unsafe {
        let ns = resolve_active_namespace(
            *super::ns_fast(),
            reovim_base::editor_globals::ns_hl_win(),
            reovim_base::editor_globals::ns_hl_global(),
        );
        if *super::ns_active() == ns {
            return false;
        }
        *super::ns_active() = ns;
        *super::active_attributes() = super::attributes();
        if ns > 0 {
            update_ns_hl(ns);
            let attrs = map_get(
                super::namespace_attrs(),
                ptr::addr_of!(ns).cast(),
                4,
                0,
                ptr::null_mut::<i32>(),
            );
            if !attrs.is_null() {
                *super::active_attributes() = attrs;
            }
        }
        reovim_base::editor_globals::set_need_highlight_changed(true);
        true
    }
}
/// # Safety
/// Window is optional; namespace field is readable for a live window.
pub unsafe extern "C" fn win_check_ns_hl(window: *mut c_void) -> bool {
    unsafe {
        reovim_base::editor_globals::set_ns_hl_win(if window.is_null() {
            -1
        } else {
            *field::<i32>(window, super::window_offsets()[0])
        });
        hl_check_ns()
    }
}
/// # Safety
/// Optional/attrs outputs are writable and group/namespace services are live.
pub unsafe extern "C" fn hl_ns_get_attrs(
    ns: i32,
    id: i32,
    optional: *mut bool,
    attrs: *mut HlAttrs,
) -> bool {
    unsafe {
        let mut opt = optional.is_null() || *optional;
        let result =
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_ns_id2attr(ns, id, &mut opt);
        if !optional.is_null() {
            *optional = opt;
        }
        if result <= 0 {
            return false;
        }
        *attrs = syn_attr2entry(result);
        true
    }
}
/// # Safety
/// Namespace/provider tables remain live through group and UI callbacks.
pub unsafe extern "C" fn update_ns_hl(ns: i32) {
    unsafe {
        if ns <= 0 {
            return;
        }
        let p = provider(ns);
        if (*p).hl_cached {
            return;
        }
        let initial = ptr::null_mut::<i32>();
        let slot = maps::reovim_map_put_ref(
            super::namespace_attrs(),
            ptr::addr_of!(ns).cast(),
            4,
            0,
            mem::size_of::<*mut i32>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .cast::<*mut i32>();
        if (*slot).is_null() {
            *slot = allocation::reovim_xmalloc(
                super::retired::HLF_COUNT as usize * mem::size_of::<i32>(),
            )
            .cast();
        }
        let attrs = *slot;
        for index in 1..super::retired::HLF_COUNT {
            let name = *super::names().add(index as usize);
            let id = crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                name,
                garray::string_len(name),
            );
            let optional = index == super::constants()[0] || index == super::constants()[1];
            *attrs.add(index as usize) = hl_get_ui_attr(ns, index, id, optional);
        }
        let id = crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
            c"Normal".as_ptr().cast(),
            6,
        );
        *attrs = hl_get_ui_attr(ns, -1, id, true);
        (*provider(ns)).hl_cached = true;
    }
}
/// # Safety
/// Window remains owned across highlight callbacks; offsets match Native window/config fields.
pub unsafe extern "C" fn update_window_hl(window: *mut c_void, invalid: bool) {
    unsafe {
        let o = super::window_offsets();
        let ns = *field::<i32>(window, o[0]);
        update_ns_hl(ns);
        if ns != *field::<i32>(window, o[1]) || (*field::<*mut i32>(window, o[2])).is_null() {
            *field::<i32>(window, o[1]) = ns;
            let attrs = map_get(
                super::namespace_attrs(),
                ptr::addr_of!(ns).cast(),
                4,
                0,
                ptr::null_mut::<i32>(),
            );
            *field::<*mut i32>(window, o[2]) = if attrs.is_null() {
                super::attributes()
            } else {
                attrs
            };
        }
        let attrs = *field::<*mut i32>(window, o[2]);
        if !*field::<bool>(window, o[3]) && !invalid {
            return;
        }
        *field::<bool>(window, o[3]) = false;
        let floating = *field::<bool>(window, o[4]);
        let internal_float = floating && !*field::<bool>(window, o[5]);
        let float_idx = super::constants()[1] as usize;
        let float_attr = *attrs.add(float_idx);
        let normal = resolve_window_normal_attr(
            internal_float,
            float_attr,
            ns,
            *attrs,
            *(*super::active_attributes()).add(float_idx),
            *super::attributes().add(float_idx),
        );
        *field::<i32>(window, o[6]) = normal;
        if floating {
            let blended = hl_apply_winblend(
                *field::<i64>(window, o[7]) as i32,
                *field::<i32>(window, o[6]),
            );
            *field::<i32>(window, o[6]) = blended;
        }
        *field::<bool>(window, o[11]) = false;
        if *field::<bool>(window, o[4]) && *field::<bool>(window, o[8]) {
            for i in 0..8 {
                let mut attr = *attrs.add(super::constants()[4] as usize);
                let id = *field::<i32>(window, o[9]).add(i);
                if id != 0 {
                    attr = hl_get_ui_attr(ns, super::constants()[4], id, false);
                }
                attr = hl_apply_winblend(*field::<i64>(window, o[7]) as i32, attr);
                if syn_attr2entry(attr).hl_blend > 0 {
                    *field::<bool>(window, o[11]) = true;
                }
                *field::<i32>(window, o[10]).add(i) = attr;
            }
        }
        crate::options::lifecycle::reovim_check_blending(window);
        let inactive = *attrs.add(super::constants()[0] as usize);
        let normal_nc = if inactive == 0 {
            hl_combine_attr(
                *(*super::active_attributes()).add(super::constants()[0] as usize),
                *field::<i32>(window, o[6]),
            )
        } else {
            inactive
        };
        *field::<i32>(window, o[12]) = normal_nc;
        if *field::<bool>(window, o[4]) {
            let blended = hl_apply_winblend(
                *field::<i64>(window, o[7]) as i32,
                *field::<i32>(window, o[12]),
            );
            *field::<i32>(window, o[12]) = blended;
        }
    }
}
/// # Safety
/// Window and current/active namespace attributes obey Native view lifetimes.
pub unsafe extern "C" fn win_bg_attr(window: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live window pointer; namespace attribute arrays are initialized.
    unsafe {
        let ns_fast = *super::ns_fast();
        let is_current = window == *super::current_window();
        let local = if ns_fast < 0 {
            let offset = if is_current {
                super::window_offsets()[6]
            } else {
                super::window_offsets()[12]
            };
            *field::<i32>(window, offset)
        } else {
            0
        };
        let active_normal = **super::active_attributes();
        let active_inactive = *(*super::active_attributes()).add(super::constants()[0] as usize);
        select_win_bg_attr(ns_fast, is_current, local, active_normal, active_inactive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_active_namespace_prioritizes_fast_then_win_then_global() {
        assert_eq!(resolve_active_namespace(3, 2, 1), 3);
        assert_eq!(resolve_active_namespace(0, 2, 1), 2);
        assert_eq!(resolve_active_namespace(0, 0, 5), 0);
        assert_eq!(resolve_active_namespace(-1, -1, 7), 7);
    }

    #[test]
    fn resolve_ns_get_hl_handles_invalid_default_link_and_global_reset() {
        let base = ColorItem {
            attr: 42,
            link: 9,
            version: 1,
            default: false,
            global: false,
        };
        assert_eq!(resolve_ns_get_hl(base, false, false, false), (-1, false));
        assert_eq!(resolve_ns_get_hl(base, true, false, false), (42, false));
        assert_eq!(resolve_ns_get_hl(base, true, true, false), (0, false));

        let linked_global = ColorItem {
            attr: -1,
            link: 17,
            version: 1,
            default: false,
            global: true,
        };
        assert_eq!(
            resolve_ns_get_hl(linked_global, true, true, false),
            (17, true)
        );

        let default_item = ColorItem {
            default: true,
            ..base
        };
        assert_eq!(
            resolve_ns_get_hl(default_item, true, false, true),
            (-1, false)
        );
        assert_eq!(
            resolve_ns_get_hl(default_item, true, false, false),
            (42, false)
        );
    }

    #[test]
    fn resolve_window_normal_attr_falls_back_through_float_and_normal_layers() {
        assert_eq!(resolve_window_normal_attr(true, 11, 2, 5, 7, 9), 11);
        assert_eq!(resolve_window_normal_attr(true, 11, 0, 5, 7, 9), 5);
        assert_eq!(resolve_window_normal_attr(true, 0, 2, 0, 7, 9), 7);
        assert_eq!(resolve_window_normal_attr(true, 0, 2, 0, 0, 9), 9);
        assert_eq!(resolve_window_normal_attr(false, 11, 2, 5, 7, 9), 5);
        assert_eq!(resolve_window_normal_attr(false, 11, 2, 0, 7, 9), 0);
    }

    #[test]
    fn select_win_bg_attr_prefers_local_when_fast_ns_negative() {
        assert_eq!(select_win_bg_attr(-1, true, 99, 10, 20), 99);
        assert_eq!(select_win_bg_attr(-1, false, 0, 10, 20), 20);
        assert_eq!(select_win_bg_attr(-1, false, 0, 10, 0), 10);
        assert_eq!(select_win_bg_attr(1, true, 99, 10, 20), 10);
        assert_eq!(select_win_bg_attr(1, false, 99, 10, 20), 20);
    }

    #[test]
    fn empty_color_has_sentinel_defaults() {
        let c = empty_color();
        assert_eq!(c.attr, -1);
        assert_eq!(c.link, -1);
        assert_eq!(c.version, -1);
        assert!(!c.default);
        assert!(!c.global);
    }

    #[test]
    fn resolve_ns_get_hl_non_global_link_keeps_namespace() {
        let item = ColorItem {
            attr: -1,
            link: 12,
            version: 2,
            default: false,
            global: false,
        };
        assert_eq!(resolve_ns_get_hl(item, true, true, false), (12, false));
        assert_eq!(resolve_ns_get_hl(item, true, false, false), (-1, false));
    }
}

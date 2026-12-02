//! Namespace/provider caches and per-window attribute state.
use super::*;
use crate::decoration;
unsafe fn provider(id: i32, h: &Host) -> *mut decoration::Provider {
    unsafe { decoration::reovim_get_decor_provider(id, true, h.providers()) }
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
/// # Safety
/// Namespace/group/dictionary and provider storage obey Native definition lifetimes.
pub unsafe fn ns_hl_def(
    ns: i32,
    id: i32,
    attrs: HlAttrs,
    link: i32,
    dict: *mut dictionary::KeyHighlight,
    h: &Host,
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
                h.namespace_colors(),
                ptr::addr_of!(key).cast(),
                8,
                4,
                mem::size_of::<ColorItem>(),
                ptr::null_mut(),
                h.arrays(),
            )
            .is_null()
        {
            return;
        }
        provider(ns, h);
        let attr = if link > 0 {
            -1
        } else {
            hl_get_syn_attr(ns, id, attrs, h)
        };
        // Attribute/UI callbacks can relocate the provider array.
        let p = provider(ns, h);
        let item = ColorItem {
            attr,
            link,
            version: (*p).hl_valid,
            default: attrs.rgb_ae_attr & 0x2000 != 0,
            global: attrs.rgb_ae_attr & 0x4000 != 0,
        };
        map_put(
            h.namespace_colors(),
            ptr::addr_of!(key).cast(),
            8,
            4,
            item,
            h,
        );
        (*p).hl_cached = false;
    }
}
/// # Safety
/// Namespace pointer is writable; callbacks may relocate providers and group tables.
pub unsafe fn ns_get_hl(ns: *mut i32, id: i32, link: bool, nodefault: bool, h: &Host) -> i32 {
    unsafe {
        if *ns == 0 {
            return -1;
        }
        if *ns < 0 {
            if *h.ns_active() <= 0 {
                return -1;
            }
            *ns = *h.ns_active();
        }
        let namespace = *ns;
        let p = provider(namespace, h);
        let key = ColorKey {
            namespace,
            group: id,
        };
        let mut item = map_get(
            h.namespace_colors(),
            ptr::addr_of!(key).cast(),
            8,
            4,
            empty_color(),
            h,
        );
        let mut valid = item.version >= (*p).hl_valid;
        if !valid && (*p).highlight != crate::decoration::NO_REF && *h.namespace_recursive() == 0 {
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
            *h.namespace_recursive() += 1;
            let ret = call_definition(reference, array, &mut error, h);
            *h.namespace_recursive() -= 1;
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
                        h,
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
                hl_get_syn_attr(namespace, id, attrs, h)
            };
            // Definition/UI callbacks may have grown the provider array: reacquire before reading version.
            let p = provider(namespace, h);
            item.version = (*p).hl_valid - i32::from(temporary);
            item.default = attrs.rgb_ae_attr & 0x2000 != 0;
            item.global = attrs.rgb_ae_attr & 0x4000 != 0;
            map_put(
                h.namespace_colors(),
                ptr::addr_of!(key).cast(),
                8,
                4,
                item,
                h,
            );
            valid = true;
        }
        if (item.default && nodefault) || !valid {
            return -1;
        }
        if link {
            if item.attr >= 0 {
                return 0;
            }
            if item.global {
                *ns = 0;
            }
            item.link
        } else {
            item.attr
        }
    }
}
/// # Safety
/// Global namespace pointers and attribute caches are Native-owned and live.
pub unsafe fn hl_check_ns(h: &Host) -> bool {
    unsafe {
        let ns = if *h.ns_fast() > 0 {
            *h.ns_fast()
        } else if *h.ns_win() >= 0 {
            *h.ns_win()
        } else {
            *h.ns_global()
        };
        if *h.ns_active() == ns {
            return false;
        }
        *h.ns_active() = ns;
        *h.active_attributes() = h.attributes();
        if ns > 0 {
            update_ns_hl(ns, h);
            let attrs = map_get(
                h.namespace_attrs(),
                ptr::addr_of!(ns).cast(),
                4,
                0,
                ptr::null_mut::<i32>(),
                h,
            );
            if !attrs.is_null() {
                *h.active_attributes() = attrs;
            }
        }
        *h.need_changed() = true;
        true
    }
}
/// # Safety
/// Window is optional; namespace field is readable for a live window.
pub unsafe fn win_check_ns_hl(window: *mut c_void, h: &Host) -> bool {
    unsafe {
        *h.ns_win() = if window.is_null() {
            -1
        } else {
            *field::<i32>(window, h.window_offsets()[0])
        };
        hl_check_ns(h)
    }
}
/// # Safety
/// Optional/attrs outputs are writable and group/namespace services are live.
pub unsafe fn hl_ns_get_attrs(
    ns: i32,
    id: i32,
    optional: *mut bool,
    attrs: *mut HlAttrs,
    h: &Host,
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
        *attrs = syn_attr2entry(result, h);
        true
    }
}
/// # Safety
/// Namespace/provider tables remain live through group and UI callbacks.
pub unsafe fn update_ns_hl(ns: i32, h: &Host) {
    unsafe {
        if ns <= 0 {
            return;
        }
        let p = provider(ns, h);
        if (*p).hl_cached {
            return;
        }
        let initial = ptr::null_mut::<i32>();
        let slot = maps::reovim_map_put_ref(
            h.namespace_attrs(),
            ptr::addr_of!(ns).cast(),
            4,
            0,
            mem::size_of::<*mut i32>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            h.arrays(),
        )
        .cast::<*mut i32>();
        if (*slot).is_null() {
            *slot = allocation::reovim_xmalloc(
                super::retired::HLF_COUNT as usize * mem::size_of::<i32>(),
                h.allocation(),
            )
            .cast();
        }
        let attrs = *slot;
        for index in 1..super::retired::HLF_COUNT {
            let name = *h.names().add(index as usize);
            let id = crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                name,
                garray::string_len(name),
            );
            let optional = index == h.constants()[0] || index == h.constants()[1];
            *attrs.add(index as usize) = hl_get_ui_attr(ns, index, id, optional, h);
        }
        let id = crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
            c"Normal".as_ptr().cast(),
            6,
        );
        *attrs = hl_get_ui_attr(ns, -1, id, true, h);
        (*provider(ns, h)).hl_cached = true;
    }
}
/// # Safety
/// Window remains owned across highlight callbacks; offsets match Native window/config fields.
pub unsafe fn update_window_hl(window: *mut c_void, invalid: bool, h: &Host) {
    unsafe {
        let o = h.window_offsets();
        let ns = *field::<i32>(window, o[0]);
        update_ns_hl(ns, h);
        if ns != *field::<i32>(window, o[1]) || (*field::<*mut i32>(window, o[2])).is_null() {
            *field::<i32>(window, o[1]) = ns;
            let attrs = map_get(
                h.namespace_attrs(),
                ptr::addr_of!(ns).cast(),
                4,
                0,
                ptr::null_mut::<i32>(),
                h,
            );
            *field::<*mut i32>(window, o[2]) = if attrs.is_null() {
                h.attributes()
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
        let float_attr = *attrs.add(h.constants()[1] as usize);
        let normal = if internal_float && float_attr != 0 && ns > 0 {
            float_attr
        } else if *attrs > 0 {
            *attrs
        } else if internal_float {
            let active = *(*h.active_attributes()).add(h.constants()[1] as usize);
            if active > 0 {
                active
            } else {
                *h.attributes().add(h.constants()[1] as usize)
            }
        } else {
            0
        };
        *field::<i32>(window, o[6]) = normal;
        if floating {
            let blended = hl_apply_winblend(
                *field::<i64>(window, o[7]) as i32,
                *field::<i32>(window, o[6]),
                h,
            );
            *field::<i32>(window, o[6]) = blended;
        }
        *field::<bool>(window, o[11]) = false;
        if *field::<bool>(window, o[4]) && *field::<bool>(window, o[8]) {
            for i in 0..8 {
                let mut attr = *attrs.add(h.constants()[4] as usize);
                let id = *field::<i32>(window, o[9]).add(i);
                if id != 0 {
                    attr = hl_get_ui_attr(ns, h.constants()[4], id, false, h);
                }
                attr = hl_apply_winblend(*field::<i64>(window, o[7]) as i32, attr, h);
                if syn_attr2entry(attr, h).hl_blend > 0 {
                    *field::<bool>(window, o[11]) = true;
                }
                *field::<i32>(window, o[10]).add(i) = attr;
            }
        }
        crate::options::lifecycle::reovim_check_blending(window);
        let inactive = *attrs.add(h.constants()[0] as usize);
        let normal_nc = if inactive == 0 {
            hl_combine_attr(
                *(*h.active_attributes()).add(h.constants()[0] as usize),
                *field::<i32>(window, o[6]),
                h,
            )
        } else {
            inactive
        };
        *field::<i32>(window, o[12]) = normal_nc;
        if *field::<bool>(window, o[4]) {
            let blended = hl_apply_winblend(
                *field::<i64>(window, o[7]) as i32,
                *field::<i32>(window, o[12]),
                h,
            );
            *field::<i32>(window, o[12]) = blended;
        }
    }
}
/// # Safety
/// Window and current/active namespace attributes obey Native view lifetimes.
pub unsafe fn win_bg_attr(window: *mut c_void, h: &Host) -> i32 {
    unsafe {
        if *h.ns_fast() < 0 {
            let offset = if window == *h.current_window() {
                h.window_offsets()[6]
            } else {
                h.window_offsets()[12]
            };
            let local = *field::<i32>(window, offset);
            if local != 0 {
                return local;
            }
        }
        if window == *h.current_window()
            || *(*h.active_attributes()).add(h.constants()[0] as usize) == 0
        {
            **h.active_attributes()
        } else {
            *(*h.active_attributes()).add(h.constants()[0] as usize)
        }
    }
}

//! Namespace/provider caches and per-window attribute state.
use super::*;
use crate::decoration;
use reovim_base::group_attributes::{self, GLOBAL};
use reovim_base::typed_refs::{LiveWindow, LiveWindowMut, win};
fn provider(id: i32) -> *mut decoration::Provider {
    decoration::reovim_get_decor_provider(id, true)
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
fn resolve_dynamic_fallback(dict: &dictionary::KeyHighlight, link: i32) -> (bool, bool) {
    let mut fallback = if dict.present & super::retired::MASKS[31] != 0 {
        dict.fallback
    } else {
        true
    };
    let temporary = dict.fallback;
    if link >= 0 {
        fallback = true;
    }
    (fallback, temporary)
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
    // SAFETY: Caller passes valid `dict` (when `ns == 0`); namespace/provider storage is live.
    unsafe {
        if ns == 0 {
            debug_assert!(!dict.is_null());
            crate::highlight_group::retired::set_hl_group(id, attrs, dict.cast(), link);
            return;
        }
    }
    define_in_namespace(ns, id, attrs, link);
}
/// Defines group `id` in the namespace `ns`, which is not the global one.
fn define_in_namespace(ns: i32, id: i32, attrs: HlAttrs, link: i32) {
    use crate::decoration_provider::with_or_insert_provider_mut;
    if attrs.rgb_ae_attr & 0x2000 != 0 && super::ns_contains_color(ns, id) {
        return;
    }
    let attr = if link > 0 {
        -1
    } else {
        // The provider is made before the attribute, whose callbacks can make others.
        with_or_insert_provider_mut(ns, |_| ());
        super::hl_get_syn_attr_safe(ns, id, attrs)
    };
    let version = with_or_insert_provider_mut(ns, |provider| {
        provider.hl_cached = false;
        provider.hl_valid
    });
    let item = ColorItem {
        attr,
        link,
        version,
        default: attrs.rgb_ae_attr & 0x2000 != 0,
        global: attrs.rgb_ae_attr & 0x4000 != 0,
    };
    super::ns_put_color(ns, id, item);
}
/// Links `group` to `target` in `namespace`, for 'winhighlight'. Without a definition of `target` in
/// the namespace its global definition counts.
pub(crate) fn ns_link_group(namespace: i32, group: i32, target: i32) {
    let attrs = HlAttrs {
        rgb_ae_attr: 0x4000,
        cterm_ae_attr: 0,
        rgb_fg_color: -1,
        rgb_bg_color: -1,
        rgb_sp_color: -1,
        cterm_fg_color: 0,
        cterm_bg_color: 0,
        hl_blend: -1,
        url: -1,
    };
    define_in_namespace(namespace, group, attrs, target);
}
/// Whether a lookup of a highlight can run Lua code: the active namespace has an `_on_hl_def`.
#[inline]
pub(crate) fn lookup_runs_lua() -> bool {
    let namespace = reovim_base::editor_globals::ns_hl_active();
    namespace > 0 && provider_defines(namespace)
}

#[cold]
fn provider_defines(namespace: i32) -> bool {
    super::namespace_recursive_load() == 0
        && crate::decoration_provider::with_or_insert_provider_mut(namespace, |provider| {
            provider.highlight != crate::decoration::NO_REF
        })
}

/// Runs `lookup` without the `_on_hl_def` of a namespace.
pub(crate) fn without_provider<R>(lookup: impl FnOnce() -> R) -> R {
    let _guard = super::NamespaceRecursiveGuard::enter();
    lookup()
}

/// Looks up `id` in namespace `*ns` (updating `*ns` to the active or global namespace as needed).
pub fn ns_get_hl(ns: &mut i32, id: i32, link: bool, nodefault: bool) -> i32 {
    if *ns == 0 {
        return -1;
    }
    if *ns < 0 {
        if reovim_base::editor_globals::ns_hl_active() <= 0 {
            return -1;
        }
        *ns = reovim_base::editor_globals::ns_hl_active();
    }
    let namespace = *ns;
    // SAFETY: Provider and group tables are live on the main editor thread; provider pointer is
    // reacquired after definition/UI callbacks that may relocate the provider array.
    let (item, valid) = unsafe {
        let p = provider(namespace);
        let mut item = super::ns_get_color(namespace, id, empty_color());
        let mut valid = item.version >= (*p).hl_valid;
        if !valid
            && (*p).highlight != crate::decoration::NO_REF
            && super::namespace_recursive_load() == 0
        {
            let mut arguments = [
                integer(i64::from(namespace)),
                super::group_name_object(id),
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
            let ret = {
                let _guard = super::NamespaceRecursiveGuard::enter();
                call_definition(reference, array, &mut error)
            };
            let mut fallback = true;
            let mut temporary = false;
            let mut attrs = empty_attrs();
            if ret.get().kind == 6 {
                let mut dict = dictionary::empty_key_highlight();
                if crate::highlight::core::retired::reovim_hl_convert_definition(
                    ptr::addr_of_mut!(dict).cast(),
                    ret.get().data.dict,
                    &mut error,
                ) {
                    attrs = dictionary::dict2hlattrs(
                        &mut dict,
                        true,
                        &mut item.link,
                        ptr::null(),
                        &mut error,
                    );
                    (fallback, temporary) = resolve_dynamic_fallback(&dict, item.link);
                }
            }
            item.attr = if fallback {
                -1
            } else {
                super::hl_get_syn_attr_safe(namespace, id, attrs)
            };
            // Definition/UI callbacks may have grown the provider array: reacquire before reading version.
            let p = provider(namespace);
            item.version = (*p).hl_valid - i32::from(temporary);
            item.default = attrs.rgb_ae_attr & 0x2000 != 0;
            item.global = attrs.rgb_ae_attr & 0x4000 != 0;
            super::ns_put_color(namespace, id, item);
            valid = true;
        }
        (item, valid)
    };
    let (result, reset_global) = resolve_ns_get_hl(item, valid, link, nodefault);
    if reset_global {
        *ns = 0;
    }
    result
}
pub extern "C" fn hl_check_ns() -> bool {
    let ns = resolve_active_namespace(
        reovim_base::editor_globals::ns_hl_fast(),
        reovim_base::editor_globals::ns_hl_win(),
        reovim_base::editor_globals::ns_hl_global(),
    );
    if reovim_base::editor_globals::ns_hl_active() == ns {
        return false;
    }
    reovim_base::editor_globals::set_ns_hl_active(ns);
    group_attributes::set_active(&GLOBAL);
    if ns > 0 {
        update_ns_hl(ns);
        if let Some(attributes) = super::ns_get_attrs(ns) {
            group_attributes::set_active(attributes);
        }
    }
    reovim_base::editor_globals::set_need_highlight_changed(true);
    true
}
/// Draws with the namespace of `window` from now on, or with none of a window. Whether that is another
/// one than before.
pub fn win_check_ns_hl(window: Option<LiveWindow<'_>>) -> bool {
    let ns = window.map_or(-1, |window| window.read(win::NS_HL));
    reovim_base::editor_globals::set_ns_hl_win(ns);
    hl_check_ns()
}
/// # Safety
/// Optional/attrs outputs are writable and group/namespace services are live.
pub unsafe extern "C" fn hl_ns_get_attrs(
    ns: i32,
    id: i32,
    optional: *mut bool,
    attrs: *mut HlAttrs,
) -> bool {
    // SAFETY: Caller passes null or writable `optional` and a valid writable `attrs` pointer.
    unsafe {
        let mut opt = optional.is_null() || *optional;
        let result = crate::highlight_group::syn_ns_id2attr_ref(ns, id, &mut opt);
        if !optional.is_null() {
            *optional = opt;
        }
        if result <= 0 {
            return false;
        }
        *attrs = super::syn_attr2entry_safe(result);
        true
    }
}
pub extern "C" fn update_ns_hl(ns: i32) {
    if ns <= 0 {
        return;
    }
    // SAFETY: Main-thread provider and namespace attribute tables have `HLF_COUNT` slots.
    unsafe {
        let p = provider(ns);
        if (*p).hl_cached {
            return;
        }
        let attrs = super::ns_get_or_alloc_attrs(ns);
        for (index, name) in super::HLF_NAMES.iter().enumerate() {
            let Some(name) = name else { continue };
            let id = crate::highlight_group::check_group(name.to_bytes());
            let idx_i32 = index as i32;
            let optional = idx_i32 == super::constants()[0] || idx_i32 == super::constants()[1];
            attrs.set(idx_i32, hl_get_ui_attr(ns, idx_i32, id, optional));
        }
        let id = crate::highlight_group::check_group(b"Normal");
        attrs.set(0, hl_get_ui_attr(ns, -1, id, true));
        (*provider(ns)).hl_cached = true;
    }
}
/// Computes the attributes `live` is drawn with, when its namespace changed or something else asks
/// for it.
pub fn update_window_hl(mut live: LiveWindowMut<'_>, invalid: bool) {
    let ns = live.read(win::NS_HL);
    update_ns_hl(ns);
    let own = live.read(win::NS_HL_ATTR);
    let attrs = match own.filter(|_| ns == live.read(win::NS_HL_ACTIVE)) {
        Some(attrs) => attrs,
        None => {
            let attrs = super::ns_get_attrs(ns).unwrap_or(&GLOBAL);
            live.write(win::NS_HL_ACTIVE, ns);
            live.write(win::NS_HL_ATTR, Some(attrs));
            attrs
        }
    };
    if !live.read(win::HL_NEEDS_UPDATE) && !invalid {
        return;
    }
    live.write(win::HL_NEEDS_UPDATE, false);
    let floating = live.read(win::FLOATING);
    let facts = live.as_ref().float_facts();
    let internal_float = floating && !facts.external;
    let float_group = super::constants()[1];
    let mut normal = resolve_window_normal_attr(
        internal_float,
        attrs.get(float_group),
        ns,
        attrs.get(0),
        group_attributes::active().get(float_group),
        GLOBAL.get(float_group),
    );
    if floating {
        normal = super::hl_apply_winblend_safe(live.read(win::BLEND) as i32, normal);
    }
    live.write(win::HL_ATTR_NORMAL, normal);
    let mut look = live.read(win::BORDER_LOOK);
    look.shadow = false;
    if floating
        && facts.bordered
        && let Some(border) = &live.as_ref().config().border
    {
        let winblend = live.read(win::BLEND) as i32;
        let border_group = super::constants()[4];
        let default_border = attrs.get(border_group);
        // Neighbours mostly have the same group.
        let mut before = None;
        for (dst, &id) in look.attrs.iter_mut().zip(&border.hl_ids) {
            if let Some((same, attr)) = before
                && same == id
            {
                *dst = attr;
                continue;
            }
            let base_attr = if id != 0 {
                hl_get_ui_attr(ns, border_group, id, false)
            } else {
                default_border
            };
            let blended = super::hl_apply_winblend_safe(winblend, base_attr);
            if super::syn_attr2entry_safe(blended).hl_blend > 0 {
                look.shadow = true;
            }
            before = Some((id, blended));
            *dst = blended;
        }
    }
    live.write(win::BORDER_LOOK, look);
    crate::options::lifecycle::reovim_check_blending(&mut live);
    let inactive_group = super::constants()[0];
    let mut normal_nc = attrs.get(inactive_group);
    if normal_nc == 0 {
        let inactive = group_attributes::active().get(inactive_group);
        normal_nc = super::hl_combine_attr_safe(inactive, live.read(win::HL_ATTR_NORMAL));
    }
    if floating {
        normal_nc = super::hl_apply_winblend_safe(live.read(win::BLEND) as i32, normal_nc);
    }
    live.write(win::HL_ATTR_NORMAL_NC, normal_nc);
}
/// The attribute behind the text of `window`.
pub fn win_bg_attr(window: LiveWindow<'_>) -> i32 {
    let ns_fast = reovim_base::editor_globals::ns_hl_fast();
    let is_current = window.as_ptr() == reovim_base::live_state::current_window_ptr();
    let local = if ns_fast >= 0 {
        0
    } else if is_current {
        window.read(win::HL_ATTR_NORMAL)
    } else {
        window.read(win::HL_ATTR_NORMAL_NC)
    };
    let active = group_attributes::active();
    let active_normal = active.get(0);
    let active_inactive = active.get(super::constants()[0]);
    select_win_bg_attr(ns_fast, is_current, local, active_normal, active_inactive)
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

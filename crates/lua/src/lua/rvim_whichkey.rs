//! Lua bindings for `vim.rvim.whichkey` — exposes the exact same two-layer
//! leader-key guide primitives from `reovim_ui::primitives::whichkey` as Steel's
//! `rvim/whichkey`.

use std::collections::HashMap;
use std::ffi::c_int;

use crate::ffi::luajit::State;
use crate::lua::rvim_explorer::{LUA_TNUMBER, LUA_TTABLE, LuaStack};
use reovim_ui::primitives::whichkey as prim;

fn collect_groups(lua: LuaStack, idx: c_int) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if lua.ty(idx) == LUA_TTABLE {
        lua.push_nil();
        while lua.next(idx) {
            if let (Some(k), Some(v)) = (lua.str(-2), lua.str(-1)) {
                out.insert(k, v);
            }
            lua.pop(1);
        }
    }
    out
}

fn collect_str_array(lua: LuaStack, idx: c_int) -> Vec<String> {
    let mut out = Vec::new();
    if lua.ty(idx) == LUA_TTABLE {
        let mut i = 1;
        loop {
            lua.raw_geti(idx, i);
            if let Some(s) = lua.str(-1) {
                out.push(s);
                lua.pop(1);
                i += 1;
            } else {
                lua.pop(1);
                break;
            }
        }
    }
    out
}

fn collect_mappings_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    let leader_raw = lua.str(2).unwrap_or_else(|| "<leader>".to_owned());
    let leader = prim::replace_termcodes(&leader_raw);
    let items = prim::collect_mappings(buf, &leader);
    lua.create_table(0, items.len() as c_int);
    for (raw, entry) in items {
        lua.push_str(&raw);
        lua.create_table(0, 2);
        lua.set_str_field(c"lhs", &entry.lhs);
        if let Some(d) = entry.desc {
            lua.set_str_field(c"desc", &d);
        }
        lua.raw_set(-3);
    }
    1
}

fn choices_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    let suffix = lua.str(2).unwrap_or_default();
    let groups = collect_groups(lua, 3);
    let leader_raw = lua.str(4).unwrap_or_else(|| "<leader>".to_owned());
    let leader = prim::replace_termcodes(&leader_raw);
    let prefix = format!("{leader}{suffix}");
    let items = prim::collect_mappings(buf, &leader);
    let ents = prim::compute_choices(&items, &leader, &prefix, &groups);
    lua.create_table(ents.len() as c_int, 0);
    for (i, s) in ents.iter().enumerate() {
        lua.push_str(s);
        lua.raw_seti(-2, (i + 1) as c_int);
    }
    1
}

fn layout_grid_impl(lua: LuaStack) -> c_int {
    let entries = collect_str_array(lua, 1);
    let width = lua.int(2).max(1) as usize;
    let max_h = if lua.ty(3) == LUA_TNUMBER {
        lua.int(3).max(1) as usize
    } else {
        20
    };
    let lines = prim::layout_grid(&entries, width, max_h);
    lua.create_table(lines.len() as c_int, 0);
    for (i, l) in lines.iter().enumerate() {
        lua.push_str(l);
        lua.raw_seti(-2, (i + 1) as c_int);
    }
    1
}

fn render_popup_impl(lua: LuaStack) -> c_int {
    let mut popup = if lua.ty(1) == LUA_TNUMBER {
        let w = lua.int(1);
        (w > 0).then_some(w)
    } else {
        None
    };
    let entries = collect_str_array(lua, 2);
    let leader_raw = lua.str(3).unwrap_or_else(|| "<leader>".to_owned());
    let suffix = lua.str(4).unwrap_or_default();
    let border = lua.str(5).unwrap_or_else(|| "rounded".to_owned());
    let zindex = if lua.ty(6) == LUA_TNUMBER {
        lua.int(6)
    } else {
        80
    };
    let leader = prim::replace_termcodes(&leader_raw);
    let prefix = format!("{leader}{suffix}");
    prim::render_popup(&mut popup, &entries, &leader, &prefix, &border, zindex);
    match popup {
        Some(w) => lua.push_int(w),
        None => lua.push_nil(),
    }
    1
}

fn close_popup_impl(lua: LuaStack) -> c_int {
    if lua.ty(1) == LUA_TNUMBER {
        let w = lua.int(1);
        prim::close_win((w > 0).then_some(w));
    }
    0
}

macro_rules! lua_entry {
    ($name:ident, $body:ident) => {
        unsafe extern "C-unwind" fn $name(state: *mut State) -> c_int {
            // SAFETY: LuaJIT invokes C-unwind callbacks with a valid non-null `lua_State`.
            let lua = unsafe { LuaStack::from_raw(state) };
            $body(lua)
        }
    };
}

lua_entry!(l_collect_mappings, collect_mappings_impl);
lua_entry!(l_choices, choices_impl);
lua_entry!(l_layout_grid, layout_grid_impl);
lua_entry!(l_render_popup, render_popup_impl);
lua_entry!(l_close_popup, close_popup_impl);

/// Registers `vim.rvim.whichkey` on the `vim` table at the top of the Lua stack.
///
/// # Safety
/// `state` must be a valid non-null LuaJIT `lua_State` with the `vim` table at stack top.
pub(crate) unsafe fn register_on_vim(state: *mut State) {
    // SAFETY: Caller guarantees `state` is a valid LuaJIT state with `vim` at top.
    let lua = unsafe { LuaStack::from_raw(state) };
    lua.register_rvim_subtable(
        c"whichkey",
        &[
            (c"collect_mappings", l_collect_mappings),
            (c"choices", l_choices),
            (c"layout_grid", l_layout_grid),
            (c"render_popup", l_render_popup),
            (c"close_popup", l_close_popup),
        ],
    );
}

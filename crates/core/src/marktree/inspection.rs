//! Native diagnostic/test entry points compose the same Rust tree kernels.
use super::{iterator::*, mutation::*, *};
use crate::{
    decoration::ApiString,
    garray::{self, GArray},
};
use core::{
    ffi::CStr,
    fmt::{self, Write},
};
/// # Safety
/// Input/output vectors and lengths satisfy the original Native test helper contract.
#[allow(clippy::too_many_arguments)]
pub unsafe fn intersect_mov_test(
    x: *const u64,
    nx: usize,
    y: *const u64,
    ny: usize,
    input: *const u64,
    input_size: usize,
    output: *mut u64,
    output_size: *mut usize,
    deleted: *mut u64,
    deleted_size: *mut usize,
    host: &TreeHost,
) -> bool {
    unsafe {
        let xi = Intersection {
            items: x.cast_mut(),
            size: nx,
            capacity: 0,
            inline: [0; 4],
        };
        let mut yi = Intersection {
            items: y.cast_mut(),
            size: ny,
            capacity: 0,
            inline: [0; 4],
        };
        let mut w: Intersection = mem::zeroed();
        let mut d: Intersection = mem::zeroed();
        init_intersection(&mut w);
        init_intersection(&mut d);
        for i in 0..input_size {
            push_intersection(&mut w, *input.add(i), host);
        }
        intersect_mov(&xi, &mut yi, &mut w, &mut d, host);
        // Match the existing helper's ownership on all returns; production kernels destroy their scratch vectors.
        if w.size > *output_size || d.size > *deleted_size {
            return false;
        }
        ptr::copy_nonoverlapping(w.items, output, w.size);
        *output_size = w.size;
        ptr::copy_nonoverlapping(d.items, deleted, d.size);
        *deleted_size = d.size;
        true
    }
}
/// # Safety
/// Test key coordinates and identity satisfy the production insertion contract.
#[allow(clippy::too_many_arguments)]
pub unsafe fn marktree_put_test(
    tree: *mut Tree,
    namespace: u32,
    id: u32,
    row: i32,
    col: i32,
    right: bool,
    end_row: i32,
    end_col: i32,
    end_right: bool,
    inline: bool,
    host: &TreeHost,
) {
    unsafe {
        let mut key = invalid_key();
        key.pos = Pos { row, col };
        key.namespace = namespace;
        key.id = id;
        key.flags = if right { RIGHT } else { 0 } | if inline { 1 << 12 } else { 0 };
        marktree_put(tree, key, end_row, end_col, end_right, host);
    }
}
pub fn mt_right_test(key: Key) -> bool {
    key.flags & RIGHT != 0
}
/// # Safety
/// Both sides of the specified pair exist in the tree.
pub unsafe fn marktree_del_pair_test(tree: *mut Tree, namespace: u32, id: u32, host: &TreeHost) {
    unsafe {
        let mut itr: Iter = mem::zeroed();
        marktree_lookup_ns(tree, namespace, id, false, &mut itr, host);
        let other = marktree_del_itr(tree, &mut itr, false, host);
        debug_assert!(other != 0);
        marktree_lookup(tree, other, &mut itr, host);
        marktree_del_itr(tree, &mut itr, false, host);
    }
}
/// # Safety
/// Tree is live; diagnostics require valid pointers even when assertions are disabled.
pub unsafe fn marktree_check(tree: *mut Tree, host: &TreeHost) {
    unsafe {
        // Native NDEBUG removes the complete controller, not just individual assertions.
        if !cfg!(debug_assertions) {
            return;
        }
        if (*tree).root.is_null() {
            debug_assert!((*tree).key_count == 0);
            debug_assert!((*tree).node_count == 0);
            debug_assert!((*tree).index.set.hash.size == 0);
            return;
        }
        let mut last = Pos::default();
        let mut right = false;
        let count = marktree_check_node(
            tree,
            (*tree).root,
            &mut last,
            &mut right,
            (*tree).meta.as_ptr(),
            host,
        );
        debug_assert!((*tree).key_count == count);
        debug_assert!((*tree).key_count == (*tree).index.set.hash.size as usize);
    }
}
/// # Safety
/// Subtree is live and diagnostic output pointers and five-element metadata are writable/readable.
pub unsafe fn marktree_check_node(
    tree: *mut Tree,
    node: *mut Node,
    last: *mut Pos,
    last_right: *mut bool,
    expected: *const u32,
    host: &TreeHost,
) -> usize {
    unsafe {
        debug_assert!((*node).count <= (2 * BRANCH - 1) as i32);
        debug_assert!(
            (*node).count
                >= if node != (*tree).root {
                    BRANCH as i32 - 1
                } else {
                    0
                }
        );
        let mut count = (*node).count as usize;
        for i in 0..(*node).count as usize {
            if (*node).level != 0 {
                count += marktree_check_node(
                    tree,
                    (*inner(node)).children[i],
                    last,
                    last_right,
                    (*inner(node)).meta[i].as_ptr(),
                    host,
                );
            } else {
                *last = Pos::default();
            }
            if i > 0 {
                unrelative((*node).keys[i - 1].pos, &mut *last);
            }
            let key = (*node).keys[i];
            debug_assert!(pos_leq(*last, key.pos));
            if *last == key.pos {
                debug_assert!(!*last_right || key.flags & RIGHT != 0);
            }
            *last_right = key.flags & RIGHT != 0;
            debug_assert!(key.pos.col >= 0);
            debug_assert!(id2node(tree, lookup_key(key), host) == node);
        }
        if (*node).level != 0 {
            let n = (*node).count as usize;
            count += marktree_check_node(
                tree,
                (*inner(node)).children[n],
                last,
                last_right,
                (*inner(node)).meta[n].as_ptr(),
                host,
            );
            unrelative((*node).keys[n - 1].pos, &mut *last);
            for i in 0..=n {
                let child = (*inner(node)).children[i];
                debug_assert!((*child).parent == node);
                debug_assert!((*child).parent_index == i as i16);
                debug_assert!((*child).level == (*node).level - 1);
                for j in 0..i {
                    debug_assert!(child != (*inner(node)).children[j]);
                }
            }
        } else if (*node).count > 0 {
            *last = (*node).keys[(*node).count as usize - 1].pos;
        }
        let mut meta = [0; META_COUNT];
        meta_describe_node(meta.as_mut_ptr(), node);
        for (m, value) in meta.iter().enumerate() {
            debug_assert!(*expected.add(m) == *value);
        }
        count
    }
}
/// # Safety
/// Node subtree and diagnostic map are exclusively owned and live.
pub unsafe fn mt_recurse_nodes(node: *mut Node, checked: *mut Map, host: &TreeHost) {
    unsafe {
        if (*node).intersect.size != 0 {
            let vector = ptr::addr_of_mut!((*node).intersect);
            push_intersection(vector, u64::MAX, host);
            let data = if (*vector).items == ptr::addr_of_mut!((*vector).inline).cast() {
                let p = allocation::reovim_xmalloc(
                    (*vector).size * mem::size_of::<u64>(),
                    host.allocation(),
                )
                .cast::<u64>();
                ptr::copy_nonoverlapping((*vector).items, p, (*vector).size);
                p
            } else {
                (*vector).items
            };
            let empty = ptr::null_mut::<u64>();
            let size = mem::size_of::<*mut Node>();
            let kind = u32::from(size == 8);
            let value = maps::reovim_map_put_ref(
                checked,
                ptr::addr_of!(node).cast(),
                size,
                kind,
                size,
                ptr::addr_of!(empty).cast(),
                ptr::null_mut(),
                ptr::null_mut(),
                host.arrays(),
            );
            *value.cast::<*mut u64>() = data;
            init_intersection(vector);
        }
        if (*node).level != 0 {
            for i in 0..=(*node).count as usize {
                mt_recurse_nodes((*inner(node)).children[i], checked, host);
            }
        }
    }
}
/// # Safety
/// Diagnostic map references sentinel-terminated snapshots and tree is live.
pub unsafe fn mt_recurse_nodes_compare(
    node: *mut Node,
    checked: *mut Map,
    host: &TreeHost,
) -> bool {
    unsafe {
        let size = mem::size_of::<*mut Node>();
        let slot = maps::reovim_map_ref(
            checked,
            ptr::addr_of!(node).cast(),
            size,
            u32::from(size == 8),
            size,
            ptr::null_mut(),
            host.arrays(),
        );
        let reference = if slot.is_null() {
            ptr::null_mut()
        } else {
            *slot.cast::<*mut u64>()
        };
        if !reference.is_null() {
            let mut i = 0;
            loop {
                let v = *reference.add(i);
                if v == u64::MAX {
                    if i != (*node).intersect.size {
                        return false;
                    }
                    break;
                }
                if (*node).intersect.size <= i || v != *(*node).intersect.items.add(i) {
                    return false;
                }
                i += 1;
            }
        } else if (*node).intersect.size != 0 {
            return false;
        }
        if (*node).level != 0 {
            for i in 0..=(*node).count as usize {
                if !mt_recurse_nodes_compare((*inner(node)).children[i], checked, host) {
                    return false;
                }
            }
        }
        true
    }
}
/// # Safety
/// Tree is live and may be mutated to reconstruct its intersection metadata.
pub unsafe fn marktree_check_intersections(tree: *mut Tree, host: &TreeHost) -> bool {
    unsafe {
        if (*tree).root.is_null() {
            return true;
        }
        let mut checked: Map = mem::zeroed();
        mt_recurse_nodes((*tree).root, &mut checked, host);
        let mut itr: Iter = mem::zeroed();
        marktree_itr_first(tree, &mut itr);
        loop {
            let key = marktree_itr_current(&itr);
            if key.pos.row < 0 {
                break;
            }
            if key.flags & (PAIRED | END) == PAIRED {
                let mut end: Iter = mem::zeroed();
                let value =
                    marktree_lookup(tree, lookup_id(key.namespace, key.id, true), &mut end, host);
                if value.pos.row >= 0 {
                    let mut start = ptr::read(&itr);
                    marktree_intersect_pair(tree, lookup_key(key), &mut start, &end, false, host);
                }
            }
            marktree_itr_next(tree, &mut itr);
        }
        let status = mt_recurse_nodes_compare((*tree).root, &mut checked, host);
        for i in 0..checked.set.hash.keys as usize {
            ((*host.arrays()).free)((*checked.values.cast::<*mut u64>().add(i)).cast());
        }
        maps::reovim_map_destroy(&mut checked, host.arrays());
        status
    }
}
pub fn mt_dbg_id(id: u64) -> u64 {
    (id >> 1) & 0xffff_ffff
}
struct TextBuffer {
    bytes: [u8; 1024],
    len: usize,
    limit: usize,
}
impl Write for TextBuffer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let n = text.len().min(self.limit - self.len);
        self.bytes[self.len..self.len + n].copy_from_slice(&text.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}
unsafe fn append(ga: *mut GArray, text: &[u8], host: &TreeHost) {
    unsafe {
        garray::reovim_ga_concat_len(host.arrays(), ga, text.as_ptr(), text.len());
    }
}
unsafe fn formatted(ga: *mut GArray, args: fmt::Arguments<'_>, host: &TreeHost) {
    unsafe {
        let mut buffer = TextBuffer {
            bytes: [0; 1024],
            len: 0,
            limit: 1023,
        };
        let _ = buffer.write_fmt(args);
        append(ga, &buffer.bytes[..buffer.len], host);
    }
}
/// # Safety
/// Diagnostic array, subtree and host storage are live.
pub unsafe fn mt_inspect_node(
    _tree: *mut Tree,
    ga: *mut GArray,
    keys: bool,
    node: *mut Node,
    offset: Pos,
    host: &TreeHost,
) {
    unsafe {
        append(ga, b"[", host);
        if keys && (*node).intersect.size != 0 {
            for i in 0..(*node).intersect.size {
                append(ga, if i == 0 { b"{" } else { b";" }, host);
                formatted(
                    ga,
                    format_args!("{}", mt_dbg_id(*(*node).intersect.items.add(i))),
                    host,
                );
            }
            append(ga, b"},", host);
        }
        if (*node).level != 0 {
            mt_inspect_node(_tree, ga, keys, (*inner(node)).children[0], offset, host);
        }
        for i in 0..(*node).count as usize {
            let mut pos = (*node).keys[i].pos;
            unrelative(offset, &mut pos);
            formatted(ga, format_args!("{}/{}", pos.row, pos.col), host);
            if keys {
                let key = (*node).keys[i];
                append(ga, b":", host);
                if key.flags & (PAIRED | END) == PAIRED {
                    append(ga, b"<", host);
                }
                formatted(ga, format_args!("{}", key.id), host);
                if key.flags & END != 0 {
                    append(ga, b">", host);
                }
            }
            if (*node).level != 0 {
                mt_inspect_node(_tree, ga, keys, (*inner(node)).children[i + 1], pos, host);
            } else {
                append(ga, b",", host);
            }
        }
        append(ga, b"]", host);
    }
}
/// # Safety
/// Diagnostic array/subtree and optional NUL-terminated parent name are live.
pub unsafe fn mt_inspect_dotfile_node(
    _tree: *mut Tree,
    ga: *mut GArray,
    node: *mut Node,
    offset: Pos,
    parent: *const u8,
    host: &TreeHost,
) {
    unsafe {
        let mut name = TextBuffer {
            bytes: [0; 1024],
            len: 0,
            limit: 63,
        };
        if !parent.is_null() {
            let p = CStr::from_ptr(parent.cast()).to_bytes();
            let n = p.len().min(63);
            name.bytes[..n].copy_from_slice(&p[..n]);
            name.len = n;
            let _ = write!(
                name,
                "_{}{}",
                char::from((97 + (*node).level as i32) as u8),
                (*node).parent_index
            );
        } else {
            let _ = name.write_str("MTNode");
        }
        append(ga, b"  ", host);
        append(ga, &name.bytes[..name.len], host);
        append(
            ga,
            b"[shape=plaintext, label=<\n    <table border='0' cellborder='1' cellspacing='0'>\n",
            host,
        );
        if (*node).intersect.size != 0 {
            append(ga, b"    <tr><td>", host);
            for i in 0..(*node).intersect.size {
                if i > 0 {
                    append(ga, b", ", host);
                }
                formatted(
                    ga,
                    format_args!("{}", mt_dbg_id(*(*node).intersect.items.add(i))),
                    host,
                );
            }
            append(ga, b"</td></tr>\n", host);
        }
        append(ga, b"    <tr><td>", host);
        for i in 0..(*node).count as usize {
            let key = (*node).keys[i];
            if i > 0 {
                append(ga, b", ", host);
            }
            formatted(ga, format_args!("{}", key.id as i32), host);
            if key.flags & PAIRED != 0 {
                append(ga, if key.flags & END != 0 { b"e" } else { b"s" }, host);
            }
        }
        append(ga, b"</td></tr>\n    </table>\n>];\n", host);
        if !parent.is_null() {
            append(ga, b"  ", host);
            append(ga, CStr::from_ptr(parent.cast()).to_bytes(), host);
            append(ga, b" -> ", host);
            append(ga, &name.bytes[..name.len], host);
            append(ga, b"\n", host);
        }
        if (*node).level != 0 {
            mt_inspect_dotfile_node(
                _tree,
                ga,
                (*inner(node)).children[0],
                offset,
                name.bytes.as_ptr(),
                host,
            );
        }
        for i in 0..(*node).count as usize {
            let mut pos = (*node).keys[i].pos;
            unrelative(offset, &mut pos);
            if (*node).level != 0 {
                mt_inspect_dotfile_node(
                    _tree,
                    ga,
                    (*inner(node)).children[i + 1],
                    pos,
                    name.bytes.as_ptr(),
                    host,
                );
            }
        }
    }
}
/// # Safety
/// Tree and allocation host are live; caller takes ownership of the returned Native string.
pub unsafe fn mt_inspect(tree: *mut Tree, keys: bool, dot: bool, host: &TreeHost) -> ApiString {
    unsafe {
        let mut ga: GArray = mem::zeroed();
        garray::reovim_ga_init(host.arrays(), &mut ga, 1, 80);
        if !(*tree).root.is_null() {
            if dot {
                append(&mut ga, b"digraph D {\n\n", host);
                mt_inspect_dotfile_node(
                    tree,
                    &mut ga,
                    (*tree).root,
                    Pos::default(),
                    ptr::null(),
                    host,
                );
                append(&mut ga, b"\n}", host);
            } else {
                mt_inspect_node(tree, &mut ga, keys, (*tree).root, Pos::default(), host);
            }
        }
        ApiString {
            data: ga.data,
            size: ga.len as usize,
        }
    }
}

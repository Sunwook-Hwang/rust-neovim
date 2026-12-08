//! Render the spell builder's word tree when the host enables SPELL_PRINTTREE.
use crate::{
    spell_sugtable::clear_flags,
    spell_wordtree::{NodeId, WordTreeArena},
};
use std::io::Write;

#[repr(C)]
pub struct TreeDebug {
    pub sequence: usize,
    pub added: unsafe extern "C" fn(*const u8),
    msg: unsafe extern "C" fn(*const u8, i32) -> bool,
}

impl TreeDebug {
    /// # Safety
    /// Caller guarantees `self.msg` is a valid C callback.
    pub unsafe fn print_tree(&self, arena: &mut WordTreeArena, root: Option<NodeId>) {
        if let Some(root_id) = root {
            clear_flags(arena, Some(root_id));
            let msg_cb = self.msg;
            Self::print_node(
                arena,
                root_id,
                0,
                &mut Default::default(),
                &mut |line: &[u8]| {
                    // SAFETY: `line` is NUL-terminated and `msg_cb` is a valid C callback.
                    unsafe {
                        msg_cb(line.as_ptr(), 0);
                    }
                },
            );
        }
    }

    fn print_node(
        arena: &mut WordTreeArena,
        node: NodeId,
        depth: usize,
        lines: &mut [Vec<u8>; 3],
        emit: &mut impl FnMut(&[u8]),
    ) {
        // Each child begins six columns after its parent, overwriting the
        // right end of long sequence/reference numbers in the parent's cell.
        for line in lines.iter_mut() {
            line.truncate(depth * 6);
        }
        let [top, middle, bottom] = lines;
        let snapshot = *arena.node(node);
        let repeated = snapshot.index != 0;
        if repeated {
            write!(top, "({})", snapshot.number).unwrap();
            middle.extend_from_slice(b"    ");
            bottom.extend_from_slice(b"    ");
        } else {
            arena.node_mut(node).index = 1;
            if snapshot.byte == 0 {
                top.extend_from_slice(b" $    ");
            } else {
                top.extend_from_slice(&[b' ', snapshot.byte]);
                top.extend_from_slice(if snapshot.child.is_none() {
                    b" ???"
                } else {
                    b" -> "
                });
            }
            write!(middle, "{}/{}    ", snapshot.number, snapshot.refs).unwrap();
            bottom.extend_from_slice(if snapshot.sibling.is_none() {
                b"      "
            } else {
                b" |    "
            });
        }
        if repeated || snapshot.byte == 0 {
            for line in lines.iter_mut() {
                line.push(0);
                emit(line);
                line.pop();
            }
        }
        if !repeated {
            if snapshot.byte != 0
                && let Some(ch) = snapshot.child
            {
                Self::print_node(arena, ch, depth + 1, lines, emit);
            }
            if let Some(sib) = snapshot.sibling {
                let [top, middle, bottom] = lines;
                top.clone_from(bottom);
                middle.clone_from(bottom);
                Self::print_node(arena, sib, depth, lines, emit);
            }
        }
    }
}

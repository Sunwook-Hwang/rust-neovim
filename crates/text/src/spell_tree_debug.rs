//! Render the spell builder's word tree when the host enables SPELL_PRINTTREE.
use crate::{spell_sugtable::reovim_spell_sug_clear_flags, spell_wordtree::Node};
use std::io::Write;

#[repr(C)]
pub struct TreeDebug {
    pub sequence: usize,
    pub added: unsafe extern "C" fn(*const u8),
    msg: unsafe extern "C" fn(*const u8, i32) -> bool,
}

impl TreeDebug {
    /// # Safety
    /// Caller guarantees `root` is either null or a valid spell wordtree root.
    pub unsafe fn print_tree(&self, root: *mut Node) {
        if !root.is_null() {
            // SAFETY: `root` is a valid non-null wordtree root.
            unsafe {
                reovim_spell_sug_clear_flags(root);
                self.print_node(root, 0, &mut Default::default());
            }
        }
    }

    unsafe fn print_node(&self, node: *mut Node, depth: usize, lines: &mut [Vec<u8>; 3]) {
        // Each child begins six columns after its parent, overwriting the
        // right end of long sequence/reference numbers in the parent's cell.
        for line in lines.iter_mut() {
            line.truncate(depth * 6);
        }
        let [top, middle, bottom] = lines;
        unsafe {
            let seen = node.cast::<i32>();
            let number = (*node).number;
            let byte = (*node).byte;
            let repeated = *seen != 0;
            if repeated {
                write!(top, "({number})").unwrap();
                middle.extend_from_slice(b"    ");
                bottom.extend_from_slice(b"    ");
            } else {
                *seen = 1;
                if byte == 0 {
                    top.extend_from_slice(b" $    ");
                } else {
                    top.extend_from_slice(&[b' ', byte]);
                    top.extend_from_slice(if (*node).child.is_null() {
                        b" ???"
                    } else {
                        b" -> "
                    });
                }
                write!(middle, "{number}/{}    ", (*node).refs).unwrap();
                bottom.extend_from_slice(if (*node).sibling.is_null() {
                    b"      "
                } else {
                    b" |    "
                });
            }
            if repeated || byte == 0 {
                for line in lines.iter_mut() {
                    line.push(0);
                    (self.msg)(line.as_ptr(), 0);
                    line.pop();
                }
            }
            if !repeated {
                if byte != 0 && !(*node).child.is_null() {
                    self.print_node((*node).child, depth + 1, lines);
                }
                if !(*node).sibling.is_null() {
                    let [top, middle, bottom] = lines;
                    top.clone_from(bottom);
                    middle.clone_from(bottom);
                    self.print_node((*node).sibling, depth, lines);
                }
            }
        }
    }
}

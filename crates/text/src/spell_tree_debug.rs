//! Render the spell builder's word tree for debugging (equivalent to SPELL_PRINTTREE).
use crate::{
    spell_sugtable::clear_flags,
    spell_wordtree::{NodeId, WordTreeArena},
};
use std::io::Write;

pub fn print_tree(arena: &mut WordTreeArena, root: Option<NodeId>, mut emit: impl FnMut(&[u8])) {
    if let Some(root_id) = root {
        clear_flags(arena, Some(root_id));
        print_node(arena, root_id, 0, &mut Default::default(), &mut emit);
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
        for line in lines.iter() {
            emit(line);
        }
    }
    if !repeated {
        if snapshot.byte != 0
            && let Some(ch) = snapshot.child
        {
            print_node(arena, ch, depth + 1, lines, emit);
        }
        if let Some(sib) = snapshot.sibling {
            let [top, middle, bottom] = lines;
            top.clone_from(bottom);
            middle.clone_from(bottom);
            print_node(arena, sib, depth, lines, emit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_tree_empty_emits_nothing() {
        let mut arena = WordTreeArena::new();
        let mut count = 0;
        print_tree(&mut arena, None, |_| count += 1);
        assert_eq!(count, 0);
    }

    #[test]
    fn print_tree_formats_branch_and_shared_leaf() {
        let mut arena = WordTreeArena::new();
        let root_a = arena.alloc_node();
        let root_b = arena.alloc_node();
        let end = arena.alloc_node();

        {
            let n = arena.node_mut(end);
            n.byte = 0;
            n.number = 2;
            n.refs = 2;
        }
        {
            let n = arena.node_mut(root_a);
            n.byte = b'a';
            n.number = 1;
            n.refs = 1;
            n.child = Some(end);
            n.sibling = Some(root_b);
        }
        {
            let n = arena.node_mut(root_b);
            n.byte = b'b';
            n.number = 3;
            n.refs = 1;
            n.child = Some(end);
        }

        let mut lines = Vec::new();
        print_tree(&mut arena, Some(root_a), |line| {
            assert!(!line.contains(&0));
            lines.push(String::from_utf8(line.to_vec()).unwrap());
        });

        assert_eq!(
            lines,
            [
                " a ->  $    ",
                "1/1   2/2    ",
                " |          ",
                " b -> (2)",
                "3/1       ",
                "          ",
            ]
        );
    }
}

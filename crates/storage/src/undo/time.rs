//! Time/sequence/file undo navigation walks and rewires the borrowed undo tree.
use super::{apply, retired, *};

/// Clamps a relative undo target against `[0, upper_bound - 1]` and returns `(target, closest)`.
#[inline]
fn clamp_target_and_closest(step: i32, target: i32, upper_bound: i32) -> (i32, i32) {
    if step < 0 {
        (target.max(0), -1)
    } else {
        let clamped = if target >= upper_bound {
            upper_bound.wrapping_sub(1)
        } else {
            target
        };
        (clamped, upper_bound)
    }
}

/// Evaluates whether a header with `(value, header_seq)` is a strictly better candidate than
/// `(closest, closest_seq)` for navigating toward `target` in the direction of `step`.
#[allow(clippy::too_many_arguments)]
#[inline]
fn is_better_candidate(
    step: i32,
    seconds: bool,
    target: i32,
    value: i32,
    header_seq: i32,
    current_seq: i32,
    closest: i32,
    closest_start: i32,
    closest_seq: i32,
) -> bool {
    let direction = if step < 0 {
        header_seq <= current_seq
    } else {
        header_seq > current_seq
    };
    if !direction {
        return false;
    }
    if seconds && value == closest {
        if step < 0 {
            header_seq < closest_seq
        } else {
            header_seq > closest_seq
        }
    } else {
        let closest_dist = if closest > target {
            closest.wrapping_sub(target)
        } else {
            target.wrapping_sub(closest)
        };
        let value_dist = if value > target {
            value.wrapping_sub(target)
        } else {
            target.wrapping_sub(value)
        };
        closest == closest_start || value_dist <= closest_dist
    }
}

/// What the number that [`undo_time`] looks for counts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Changes,
    Seconds,
    Writes,
}

/// The state that [`undo_time`] looks for.
struct Search {
    step: i32,
    unit: Unit,
    target: i32,
    closest: i32,
    closest_start: i32,
    closest_sequence: i32,
    /// The state now.
    current: i32,
}

/// The two marks that a search leaves: on the steps of the way to the state, and on those where the
/// state is not.
#[derive(Clone, Copy)]
struct WalkMarks {
    way: i32,
    dead_end: i32,
}

impl Search {
    /// Walks over the tree from `at` on until the target is found, and notes the closest other state
    /// if `with_closest`. True when it was found; the target is its number then.
    fn walk(
        &mut self,
        steps: &mut Steps,
        buf: LiveBuffer<'_>,
        marks: WalkMarks,
        with_closest: bool,
    ) -> bool {
        let current_head = buf.read(buf::U_CURHEAD);
        let mut at = current_head.or(buf.read(buf::U_NEWHEAD));
        while let Some(header) = steps.get_mut(at) {
            header.walk = marks.way;
            let value = match self.unit {
                Unit::Seconds => header.time as i32,
                Unit::Writes => header.save_number,
                Unit::Changes => header.sequence,
            };
            let sequence = header.sequence;
            if with_closest
                && !(self.unit == Unit::Writes && value == 0)
                && is_better_candidate(
                    self.step,
                    self.unit == Unit::Seconds,
                    self.target,
                    value,
                    sequence,
                    self.current,
                    self.closest,
                    self.closest_start,
                    self.closest_sequence,
                )
            {
                self.closest = value;
                self.closest_sequence = sequence;
            }
            if self.target == value && self.unit != Unit::Seconds {
                self.target = sequence;
                return true;
            }
            let here = at;
            let (next, previous) = (header.next, header.previous);
            let (alternate, alternate_previous) = (header.alternate, header.alternate_previous);
            let unseen = |id| {
                steps
                    .get(id)
                    .is_some_and(|to: &Header| to.walk != marks.way && to.walk != marks.dead_end)
            };
            let is_dead_end;
            (at, is_dead_end) = if unseen(previous) {
                (previous, false)
            } else if unseen(alternate) {
                (alternate, false)
            } else if alternate_previous.is_none() && unseen(next) {
                // The way goes back over the current state only.
                (next, here == current_head)
            } else {
                (alternate_previous.or(next), true)
            };
            if is_dead_end && let Some(header) = steps.get_mut(here) {
                header.walk = marks.dead_end;
            }
        }
        false
    }
}

/// Of the other ways on from the text before `at`, the one that is on the way goes first in the list,
/// and is returned.
fn prefer_way(
    steps: &mut Steps,
    buf: &mut LiveBufferMut<'_>,
    at: UndoStepId,
    way: i32,
) -> UndoStepId {
    let on_way = |steps: &Steps, id| steps.get(id).is_some_and(|header| header.walk == way);
    let previous = |steps: &Steps, id| {
        steps
            .get(Some(id))
            .and_then(|header| header.alternate_previous)
    };
    let mut first = at;
    while let Some(id) = previous(steps, first).filter(|&id| on_way(steps, Some(id))) {
        first = id;
    }
    let mut last = first;
    while let Some(id) = steps
        .get(Some(last))
        .and_then(|header| header.alternate)
        .filter(|&id| on_way(steps, Some(id)))
    {
        last = id;
    }
    if last == first {
        return first;
    }
    while let Some(id) = previous(steps, first) {
        first = id;
    }
    let Some(header) = steps.get_mut(Some(last)) else {
        return first;
    };
    let after = header.alternate.replace(first);
    let before = header.alternate_previous.take();
    let next = header.next;
    if let Some(header) = steps.get_mut(after) {
        header.alternate_previous = before;
    }
    if let Some(header) = steps.get_mut(before) {
        header.alternate = after;
    }
    if let Some(header) = steps.get_mut(Some(first)) {
        header.alternate_previous = Some(last);
    }
    if buf.read(buf::U_OLDHEAD) == Some(first) {
        buf.write(buf::U_OLDHEAD, Some(last));
    }
    if let Some(header) = steps.get_mut(next) {
        header.previous = Some(last);
    }
    last
}

/// The number, the mark and the step after the step `id`.
fn place(id: Option<UndoStepId>) -> Option<(i32, i32, Option<UndoStepId>)> {
    with_steps(|steps| {
        let header = steps.get(id)?;
        Some((header.sequence, header.walk, header.previous))
    })
}

/// Goes back or forward in the undo states of the current buffer by `step` changes, seconds or file
/// writes, or to the state number `step` when `absolute`.
pub fn undo_time(step: i32, seconds: bool, file: bool, absolute: bool) {
    if retired::text_locked() {
        retired::text_locked_msg();
        return;
    }
    if !current_live_mut().read(buf::UNDO_SYNCED) {
        undo_sync(true);
    }
    retired::set_u_newcount(0);
    retired::set_u_oldcount(if current_live_mut().as_ref().has_no_lines() {
        -1
    } else {
        0
    });
    let buf = current_live_mut();
    let mut unit = match (seconds, file) {
        (true, _) => Unit::Seconds,
        (_, true) => Unit::Writes,
        _ => Unit::Changes,
    };
    let (target, closest) = if absolute {
        (step, -1)
    } else {
        let raw_target = match unit {
            Unit::Seconds => (buf.read(buf::U_TIME_CUR) as i32).wrapping_add(step),
            Unit::Writes => {
                let mut target = buf.read(buf::U_SAVE_NR_CUR).wrapping_add(step);
                if step < 0 {
                    // After changes since the last write, going back one write is to undo them.
                    let is_written = with_steps(|steps| {
                        steps
                            .get(steps.to_undo(buf.as_ref()))
                            .is_some_and(|header| header.save_number != 0)
                    });
                    if !is_written {
                        target = target.wrapping_add(1);
                    }
                    if target <= 0 {
                        unit = Unit::Changes;
                    }
                } else if target > buf.read(buf::U_SAVE_NR_LAST) {
                    target = buf.read(buf::U_SEQ_LAST).wrapping_add(1);
                    unit = Unit::Changes;
                }
                target
            }
            Unit::Changes => buf.read(buf::U_SEQ_CUR).wrapping_add(step),
        };
        let upper_bound = match unit {
            _ if step < 0 => 0,
            Unit::Seconds => retired::os_time().wrapping_add(1) as i32,
            Unit::Writes => buf.read(buf::U_SAVE_NR_LAST).wrapping_add(2),
            Unit::Changes => buf.read(buf::U_SEQ_LAST).wrapping_add(2),
        };
        clamp_target_and_closest(step, raw_target, upper_bound)
    };
    let current = buf.read(buf::U_SEQ_CUR);
    let mut search = Search {
        step,
        unit,
        target,
        closest,
        closest_start: closest,
        closest_sequence: current,
        current,
    };
    let mut marks = WalkMarks {
        way: retired::get_lastmark(),
        dead_end: 0,
    };
    let mut above = false;
    let mut found = target == 0;
    if target != 0 {
        for round in 1..=2 {
            marks = WalkMarks {
                way: retired::next_lastmark(),
                dead_end: retired::next_lastmark(),
            };
            found =
                steps::with_steps_mut(|steps| search.walk(steps, buf.as_ref(), marks, round == 1));
            if found {
                break;
            }
            if absolute {
                let msg = format!("E830: Undo number {step} not found");
                reovim_base::upcalls::semsg(msg.as_bytes());
                return;
            }
            if search.closest == search.closest_start {
                let msg: &[u8] = if step >= 0 {
                    b"Already at newest change"
                } else {
                    b"Already at oldest change"
                };
                crate::upcalls::reovim_upcall_l3_smsg(msg);
                return;
            }
            search.target = search.closest_sequence;
            search.unit = Unit::Changes;
            if step < 0 {
                above = true;
            }
        }
    }
    let target = search.target;
    let mut did_undo = true;
    if found || target == 0 {
        go_back(target, above, marks);
        if target > 0 {
            did_undo = !go_forward(target, above, marks);
        }
    }
    super::report::undo_end(did_undo, absolute, false);
}

/// Undoes steps up to one that is on the way to the state `target`.
fn go_back(target: i32, above: bool, marks: WalkMarks) {
    while !reovim_base::editor_globals::got_int() {
        super::retired::change_warning(current(), 0);
        let mut buf = current_live_mut();
        let step = with_steps(|steps| steps.to_undo(buf.as_ref()));
        let Some((sequence, walk, _)) = place(step) else {
            break;
        };
        if (target > 0 && walk != marks.way) || (sequence == target && !above) {
            break;
        }
        buf.write(buf::U_CURHEAD, step);
        apply::undo_apply(true, true);
        if target > 0 {
            // Do not come down here again.
            steps::with_step_mut(step, |header| header.walk = marks.dead_end);
        }
    }
}

/// Redoes steps on the way to the state `target`; false when there was none to redo.
fn go_forward(target: i32, above: bool, marks: WalkMarks) -> bool {
    let mut did_redo = false;
    while !reovim_base::editor_globals::got_int() {
        super::retired::change_warning(current(), 0);
        let mut buf = current_live_mut();
        let Some(at) = buf.read(buf::U_CURHEAD) else {
            break;
        };
        let step = Some(steps::with_steps_mut(|steps| {
            prefer_way(steps, &mut buf, at, marks.way)
        }));
        buf.write(buf::U_CURHEAD, step);
        let Some((sequence, walk, _)) = place(step) else {
            break;
        };
        if walk != marks.way {
            break;
        }
        if sequence == target && above {
            buf.write(buf::U_SEQ_CUR, target.wrapping_sub(1));
            break;
        }
        apply::undo_apply(false, true);
        super::replay::step_was_redone(&mut current_live_mut());
        did_redo = true;
        if sequence == target {
            break;
        }
        let after = place(step).and_then(|(_, _, after)| after);
        if place(after).is_none_or(|(_, walk, _)| walk != marks.way) {
            reovim_base::upcalls::siemsg(b"E685: Internal error: undo_time()");
            break;
        }
    }
    did_redo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_target_and_closest_bounds() {
        assert_eq!(clamp_target_and_closest(-1, -5, 0), (0, -1));
        assert_eq!(clamp_target_and_closest(-1, 3, 0), (3, -1));
        assert_eq!(clamp_target_and_closest(1, 10, 10), (9, 10));
        assert_eq!(clamp_target_and_closest(1, 5, 10), (5, 10));
    }

    #[test]
    fn is_better_candidate_direction_and_tiebreak() {
        // Backward step requires header_seq <= current_seq
        assert!(!is_better_candidate(-1, false, 5, 5, 11, 10, -1, -1, 10));
        assert!(is_better_candidate(-1, false, 5, 6, 8, 10, -1, -1, 10));
        // Closer distance wins
        assert!(is_better_candidate(-1, false, 5, 6, 6, 10, 8, -1, 8));
        assert!(!is_better_candidate(-1, false, 5, 9, 9, 10, 6, -1, 6));
        // Equal timestamp tiebreak in seconds mode
        assert!(is_better_candidate(-1, true, 100, 100, 4, 10, 100, -1, 5));
        assert!(!is_better_candidate(-1, true, 100, 100, 6, 10, 100, -1, 5));
        assert!(is_better_candidate(1, true, 100, 100, 12, 10, 100, 200, 11));
    }
}

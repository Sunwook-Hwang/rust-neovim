//! The states of a pattern of the NFA engine. A state names the ones that follow it by their place
//! among the states of the program, so a program can move and a link can not outlive it.

use core::{
    cell::Cell,
    ops::{Deref, Index, IndexMut},
};

/// The place of a state in its [`States`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateId(u32);

impl StateId {
    /// No state. [`States`] keeps an unused state there, so that following it is harmless.
    pub const NONE: Self = Self(0);

    /// Counted from 1, as 0 is [`StateId::NONE`].
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

pub struct State {
    pub c: i32,
    pub out: StateId,
    pub out1: StateId,
    pub val: i32,
}

impl State {
    const fn new(c: i32, out: StateId, out1: StateId) -> Self {
        Self {
            c,
            out,
            out1,
            val: 0,
        }
    }
}

/// The list that each of the two levels of an execution added a state to last, for all states of a
/// program. They are apart from the states, which threads share.
pub struct Marks(Box<[[Cell<i32>; 2]]>);

impl Marks {
    pub fn of(states: &States) -> Self {
        Self(states.0.iter().map(|_| Default::default()).collect())
    }

    /// Those of a program without states.
    pub fn none() -> Self {
        Self(Box::default())
    }

    pub fn bytes(&self) -> usize {
        size_of_val(&*self.0)
    }

    pub fn iter(&self) -> core::slice::Iter<'_, [Cell<i32>; 2]> {
        self.0.iter()
    }
}

impl Index<StateId> for Marks {
    type Output = [Cell<i32>; 2];
    #[inline(always)]
    fn index(&self, id: StateId) -> &Self::Output {
        &self.0[id.0 as usize]
    }
}

/// An `out` or `out1` that does not lead anywhere yet. The open ends of one part of a pattern are
/// a list: until [`States::patch`] fills them in, each holds the next one in place of a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenEnd(u32);

impl OpenEnd {
    pub const NONE: Self = Self(0);

    const fn new(state: StateId, other: bool) -> Self {
        Self(state.0 << 1 | other as u32)
    }
}

pub struct States(Vec<State>);

impl States {
    pub fn with_room_for(count: usize) -> Self {
        let mut states = Vec::with_capacity(count + 1);
        states.push(State::new(0, StateId::NONE, StateId::NONE));
        Self(states)
    }

    pub fn push(&mut self, c: i32, out: StateId, out1: StateId) -> StateId {
        let id = StateId(self.0.len() as u32);
        self.0.push(State::new(c, out, out1));
        id
    }

    pub fn count(&self) -> usize {
        self.0.len() - 1
    }

    pub fn bytes(&self) -> usize {
        self.0.capacity() * size_of::<State>()
    }

    pub fn iter(&self) -> core::slice::Iter<'_, State> {
        self.0[1..].iter()
    }

    pub fn ids(&self) -> impl Iterator<Item = StateId> + use<> {
        (1..self.0.len() as u32).map(StateId)
    }

    /// The state `id`, `None` for [`StateId::NONE`].
    #[inline(always)]
    pub fn get(&self, id: StateId) -> Option<StateRef<'_>> {
        (id != StateId::NONE).then_some(StateRef { states: self, id })
    }

    /// The state `id`, which a link of a finished program names.
    #[inline(always)]
    pub fn at(&self, id: StateId) -> StateRef<'_> {
        StateRef { states: self, id }
    }

    /// Makes `out1` of `state`, or `out` when not `other`, a list of one open end.
    pub fn open_end(&mut self, state: StateId, other: bool) -> OpenEnd {
        let end = OpenEnd::new(state, other);
        *self.link(end) = StateId::NONE;
        end
    }

    fn link(&mut self, end: OpenEnd) -> &mut StateId {
        let state = &mut self.0[(end.0 >> 1) as usize];
        if end.0 & 1 == 0 {
            &mut state.out
        } else {
            &mut state.out1
        }
    }

    /// Lets all open ends of `list` lead to `target`.
    pub fn patch(&mut self, list: OpenEnd, target: StateId) {
        let mut end = list;
        while end != OpenEnd::NONE {
            end = OpenEnd(core::mem::replace(self.link(end), target).0);
        }
    }

    /// Joins two lists of open ends.
    pub fn append(&mut self, first: OpenEnd, last: OpenEnd) -> OpenEnd {
        if first == OpenEnd::NONE {
            return last;
        }
        let mut end = first;
        loop {
            let link = self.link(end);
            if *link == StateId::NONE {
                *link = StateId(last.0);
                return first;
            }
            end = OpenEnd(link.0);
        }
    }
}

impl Index<StateId> for States {
    type Output = State;
    #[inline(always)]
    fn index(&self, id: StateId) -> &State {
        &self.0[id.0 as usize]
    }
}

impl IndexMut<StateId> for States {
    fn index_mut(&mut self, id: StateId) -> &mut State {
        &mut self.0[id.0 as usize]
    }
}

/// A state together with the states it is one of.
#[derive(Clone, Copy)]
pub struct StateRef<'p> {
    states: &'p States,
    id: StateId,
}

impl<'p> StateRef<'p> {
    #[inline(always)]
    pub fn id(self) -> StateId {
        self.id
    }

    /// The state itself, looked up once.
    #[inline(always)]
    pub fn node(self) -> &'p State {
        &self.states[self.id]
    }

    /// The state that `link`, an end of this state, leads to.
    #[inline(always)]
    pub fn at(self, link: StateId) -> Self {
        self.states.at(link)
    }

    #[inline(always)]
    pub fn next(self) -> Option<Self> {
        self.states.get(self.out)
    }

    #[inline(always)]
    pub fn other(self) -> Option<Self> {
        self.states.get(self.out1)
    }
}

impl Deref for StateRef<'_> {
    type Target = State;
    #[inline(always)]
    fn deref(&self) -> &State {
        &self.states[self.id]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_ends_are_filled_in_by_one_patch() {
        let mut states = States::with_room_for(3);
        let split = states.push(1, StateId::NONE, StateId::NONE);
        let branch = states.push(2, StateId::NONE, StateId::NONE);
        let target = states.push(3, StateId::NONE, StateId::NONE);
        let first = states.open_end(split, true);
        let second = states.open_end(branch, false);
        let list = states.append(first, second);
        assert_eq!(list, first);
        states.patch(list, target);
        assert_eq!(
            (states[split].out, states[split].out1),
            (StateId::NONE, target)
        );
        assert_eq!(
            (states[branch].out, states[branch].out1),
            (target, StateId::NONE)
        );
        assert_eq!(
            states
                .get(split)
                .and_then(StateRef::other)
                .map(StateRef::id),
            Some(target)
        );
        assert!(states.get(target).and_then(StateRef::next).is_none());
        assert_eq!(states.append(OpenEnd::NONE, second), second);
        assert_eq!(states.count(), 3);
        assert_eq!(
            states.iter().map(|state| state.c).collect::<Vec<_>>(),
            [1, 2, 3]
        );
    }
}

//! Finds a match by trying one choice after the other, as `pcre2_match.c` does. What a
//! choice changed is undone from a stack, so a long text needs no deep recursion.
use super::{
    Newline,
    compile::{One, Op, Place, Program, other_case},
    parse::{Mode, UNLIMITED, Verb},
    unicode::{Property, cluster, is_vertical},
};
use std::rc::Rc;

/// What PCRE2 does for one place of the text before it gives up.
const MOST_STEPS: u32 = 10_000_000;
pub const UNSET: usize = usize::MAX;

pub enum Failure {
    /// The error of PCRE2 with this number, without its sign.
    Wrong(u32),
    Unsupported(&'static str),
}

/// A call of a group that hasn't returned.
struct Call {
    group: u32,
    from: usize,
    at: usize,
    seen: usize,
    groups: Vec<(usize, usize)>,
    slots: Vec<usize>,
    outer: Option<Rc<Call>>,
}

enum Entry {
    /// Another choice: an operation and a position.
    Choice(usize, usize),
    /// The same for the failure of an assertion, which a verb doesn't pass.
    Guard(usize, usize),
    /// The call of a group. A verb inside only makes it fail.
    Called(u32),
    /// The place after a repetition, its least position and the next one to try.
    Shorter(usize, usize, usize),
    /// A repetition, the position, and how many more it may match.
    Longer(usize, usize, u32),
    /// A lookbehind that starts later, until the last position.
    Later(usize, usize, usize),
    Verb(Verb, usize),
    // What changed, and what it was.
    Slot(usize, usize),
    Group(usize, (usize, usize)),
    Start(usize),
    Call(Option<Rc<Call>>),
}

enum End {
    Found,
    Nothing,
    /// The next place to try, or none.
    Skip(Option<usize>),
}

pub struct Search<'a> {
    pub program: &'a Program,
    pub newline: Newline,
    pub text: &'a [u32],
    /// Where the text ends for the pattern.
    pub end: usize,
    pub from: usize,
    /// Whether a match can't be empty, at all or where the search starts.
    pub not_empty: (bool, bool),
}

struct State {
    at: usize,
    start: usize,
    groups: Vec<(usize, usize)>,
    slots: Vec<usize>,
    call: Option<Rc<Call>>,
    stack: Vec<Entry>,
    /// The furthest position an assertion read.
    seen: usize,
}
impl State {
    fn set_slot(&mut self, slot: usize, value: usize) {
        let old = std::mem::replace(&mut self.slots[slot], value);
        self.stack.push(Entry::Slot(slot, old));
    }
    fn set_group(&mut self, group: usize, value: (usize, usize)) {
        let old = std::mem::replace(&mut self.groups[group], value);
        self.stack.push(Entry::Group(group, old));
    }
    fn set_call(&mut self, call: Option<Rc<Call>>) {
        let old = std::mem::replace(&mut self.call, call);
        self.stack.push(Entry::Call(old));
    }
    /// Puts back what an entry changed, or gives the choice it is.
    fn undo(&mut self, entry: Entry) -> Option<Entry> {
        match entry {
            Entry::Slot(slot, old) => self.slots[slot] = old,
            Entry::Group(group, old) => self.groups[group] = old,
            Entry::Start(old) => self.start = old,
            Entry::Call(old) => self.call = old,
            choice => return Some(choice),
        }
        None
    }
    /// Ends the call of a group, and returns where to go on.
    fn leave(&mut self) -> Option<usize> {
        let call = self.call.clone()?;
        for (group, old) in call.groups.iter().enumerate() {
            if self.groups[group] != *old {
                self.set_group(group, *old);
            }
        }
        for (slot, old) in call.slots.iter().enumerate() {
            if self.slots[slot] != *old {
                self.set_slot(slot, *old);
            }
        }
        self.set_call(call.outer.clone());
        Some(call.from)
    }
}

impl Search<'_> {
    /// Each group of the first match, the whole match being the first. One that the
    /// pattern never entered is unset.
    pub fn run(&self) -> Result<Option<Vec<(usize, usize)>>, Failure> {
        if self.from > self.end {
            return Err(Failure::Wrong(33));
        }
        let mut state = State {
            at: 0,
            start: 0,
            groups: vec![(UNSET, UNSET); self.program.starts.len()],
            slots: vec![0; self.program.slots],
            call: None,
            stack: Vec::new(),
            seen: 0,
        };
        let mut place = self.from;
        let mut required = self.from;
        loop {
            if let Some(first) = self.program.first {
                let rest = &self.text[place..self.end];
                match rest.iter().position(|c| *c == first) {
                    Some(after) => place += after,
                    None => return Ok(None),
                }
            }
            if let Some(one) = &self.program.required {
                required = required.max(place);
                while required < self.end && !self.matches(one, required) {
                    required += 1;
                }
                if required == self.end {
                    return Ok(None);
                }
            }
            state.stack.clear();
            state.groups.fill((UNSET, UNSET));
            state.call = None;
            (state.at, state.start, state.seen) = (place, place, place);
            match self.attempt(&mut state)? {
                End::Found => {
                    state.groups[0] = (state.start, state.at);
                    return Ok(Some(state.groups));
                }
                End::Skip(None) => return Ok(None),
                End::Skip(Some(next)) if next > place => place = next,
                _ => place += 1,
            }
            if place > self.end {
                return Ok(None);
            }
            // The middle of an end of line isn't tried, unless the pattern has one.
            let is_middle = place > self.from
                && place < self.end
                && self.text[place - 1..=place] == [13, 10]
                && !self.program.has_newline;
            place += usize::from(is_middle && self.newline.has_pairs());
        }
    }

    fn matches(&self, one: &One, at: usize) -> bool {
        at < self.end
            && match one {
                One::Any => true,
                One::Char(c) => self.text[at] == *c,
                One::Set(set) => set.has(self.text[at]),
                One::NotNewline => self.newline.at(self.text, at, self.end).is_none(),
            }
    }

    fn is_word(&self, at: usize, unicode: bool) -> bool {
        match unicode {
            true => Property::Word.holds(self.text[at]),
            false => super::escape::is_word(self.text[at]),
        }
    }

    fn is_at(&self, place: Place, state: &mut State) -> bool {
        let at = state.at;
        match place {
            Place::TextStart => at == 0,
            Place::SearchStart => at == self.from,
            Place::TextEnd => at == self.end,
            Place::LastLineEnd => {
                let line = self.newline.at(self.text, at, self.end);
                at == self.end || line.is_some_and(|length| at + length == self.end)
            }
            Place::LineStart => at == 0 || at < self.end && self.newline.before(self.text, at),
            Place::LineEnd => at == self.end || self.newline.at(self.text, at, self.end).is_some(),
            Place::Word(limit, unicode) => {
                let before = at > 0 && self.is_word(at - 1, unicode);
                let after = at < self.end && self.is_word(at, unicode);
                if at < self.end {
                    state.seen = state.seen.max(at + 1);
                }
                (before != after) == limit
            }
        }
    }

    /// Where the same text as a group ends, if it is there.
    fn same(&self, state: &State, groups: &[u32], caseless: Option<u32>) -> Option<usize> {
        let group = groups.iter().map(|group| state.groups[*group as usize]);
        let (start, end) = group.into_iter().find(|group| group.0 != UNSET)?;
        // A group can end before it starts.
        let length = end.saturating_sub(start);
        let after = state.at + length;
        if after > self.end {
            return None;
        }
        let pairs = self.text[start..start + length]
            .iter()
            .zip(&self.text[state.at..after]);
        let is_same = match caseless {
            None => pairs.into_iter().all(|(a, b)| a == b),
            Some(options) => pairs
                .into_iter()
                .all(|(a, b)| a == b || other_case(*a, options, |other| other == *b)),
        };
        is_same.then_some(after)
    }

    fn attempt(&self, state: &mut State) -> Result<End, Failure> {
        let place = state.at;
        let mut steps = 0;
        let mut pc = 0;
        loop {
            let ok = match &self.program.ops[pc] {
                Op::One(one) => {
                    let ok = self.matches(one, state.at);
                    state.at += usize::from(ok);
                    ok
                }
                Op::Many(one, min, max, mode, _) => {
                    let most = match max {
                        &UNLIMITED => usize::MAX,
                        max => *max as usize,
                    };
                    let least = state.at + *min as usize;
                    let wanted = match mode {
                        Mode::Lazy => least,
                        _ => state.at.saturating_add(most),
                    };
                    let limit = self.end.min(wanted);
                    while state.at < limit && self.matches(one, state.at) {
                        state.at += 1;
                    }
                    let ok = state.at >= least;
                    match mode {
                        // The longest is the first to try.
                        Mode::Greedy if state.at > least => {
                            state.stack.push(Entry::Shorter(pc, least, state.at));
                            false
                        }
                        Mode::Lazy if ok && max > min => {
                            let more = match max {
                                &UNLIMITED => u32::MAX,
                                max => max - min,
                            };
                            state.stack.push(Entry::Longer(pc, state.at, more));
                            true
                        }
                        _ => ok,
                    }
                }
                Op::At(place) => self.is_at(*place, state),
                Op::Same(groups, caseless) => {
                    let end = self.same(state, groups, *caseless);
                    state.at = end.unwrap_or(state.at);
                    end.is_some()
                }
                Op::Newline(any) => {
                    let c = self.text[..self.end].get(state.at).copied();
                    let is_pair =
                        c == Some(13) && state.at + 1 < self.end && self.text[state.at + 1] == 10;
                    state.at += 1 + usize::from(is_pair);
                    c.is_some_and(|c| matches!(c, 10 | 13) || *any && is_vertical(c))
                }
                Op::Cluster => {
                    let ok = state.at < self.end;
                    if ok {
                        state.at = cluster(self.text, state.at, self.end);
                    }
                    ok
                }
                Op::SetStart => {
                    state.stack.push(Entry::Start(state.start));
                    state.start = state.at;
                    true
                }
                Op::Split(first, second) => {
                    state.stack.push(Entry::Choice(*second, state.at));
                    pc = *first;
                    continue;
                }
                Op::Jump(to) => {
                    pc = *to;
                    continue;
                }
                Op::Mark(slot) => {
                    state.set_slot(*slot, state.at);
                    true
                }
                Op::Loop(slot, back, leaves) => {
                    if state.slots[*slot] != state.at {
                        if *leaves {
                            state.stack.push(Entry::Choice(*back, state.at));
                        } else {
                            state.stack.push(Entry::Choice(pc + 1, state.at));
                            pc = *back;
                            continue;
                        }
                    }
                    true
                }
                Op::Capture(group, slot) => {
                    if state.call.as_ref().is_some_and(|call| call.group == *group) {
                        pc = state.leave().unwrap_or(0);
                        continue;
                    }
                    state.set_group(*group as usize, (state.slots[*slot], state.at));
                    true
                }
                Op::Close(group, slot) => {
                    if state.call.is_none() {
                        state.set_group(*group as usize, (state.slots[*slot], state.at));
                    }
                    true
                }
                Op::Hold(slot) => {
                    // Its own entry goes with the choices.
                    let height = state.stack.len() + 1;
                    state.set_slot(*slot, height);
                    true
                }
                Op::Cut(slot) => {
                    let height = state.slots[*slot];
                    let since = state.stack.split_off(height);
                    let changes = since.into_iter().filter(|entry| {
                        matches!(
                            entry,
                            Entry::Slot(..) | Entry::Group(..) | Entry::Start(_) | Entry::Call(_)
                        )
                    });
                    state.stack.extend(changes);
                    true
                }
                Op::Guard(otherwise) => {
                    state.stack.push(Entry::Guard(*otherwise, state.at));
                    true
                }
                Op::Undo(held, mark, to) => {
                    let (height, at) = (state.slots[*held], state.slots[*mark]);
                    while state.stack.len() > height
                        && let Some(entry) = state.stack.pop()
                    {
                        state.undo(entry);
                    }
                    state.at = at;
                    pc = *to;
                    continue;
                }
                Op::Back(mark, sees) => {
                    if *sees {
                        state.seen = state.seen.max(state.at);
                    }
                    state.at = state.slots[*mark];
                    true
                }
                Op::Behind(length) => {
                    let ok = *length <= state.at;
                    state.at = state.at.saturating_sub(*length);
                    ok
                }
                Op::BehindRange(least, most) => {
                    let ok = *least <= state.at;
                    if ok {
                        let last = state.at - least;
                        state.at -= (*most).min(state.at);
                        if state.at < last {
                            let later = Entry::Later(pc + 1, state.at + 1, last);
                            state.stack.push(later);
                        }
                    }
                    ok
                }
                Op::Ends(mark) => state.at == state.slots[*mark],
                Op::Call(group) => {
                    self.call(state, *group, pc + 1)?;
                    pc = self.program.starts[*group as usize];
                    steps += 1;
                    if steps < MOST_STEPS {
                        continue;
                    }
                    false
                }
                Op::IfSet(groups, otherwise) => {
                    let mut groups = groups.iter();
                    if !groups.any(|group| state.groups[*group as usize].0 != UNSET) {
                        pc = *otherwise;
                        continue;
                    }
                    true
                }
                Op::IfCalled(groups, otherwise) => {
                    let called = state.call.as_ref().map(|call| call.group);
                    let is = called.is_some_and(|called| {
                        groups
                            .as_ref()
                            .is_none_or(|groups| groups.contains(&called))
                    });
                    if !is {
                        pc = *otherwise;
                        continue;
                    }
                    true
                }
                Op::Verb(Verb::Fail) => false,
                Op::Verb(Verb::Accept) | Op::Finish => {
                    if let Some(from) = state.leave() {
                        pc = from;
                        continue;
                    }
                    let (never, at_start) = self.not_empty;
                    let is_empty = state.at == state.start;
                    if !(is_empty && (never || at_start && state.start == self.from)) {
                        if state.start < self.from || state.start > state.at {
                            return Err(Failure::Wrong(75));
                        }
                        return Ok(End::Found);
                    }
                    false
                }
                Op::Verb(verb) => {
                    state.stack.push(Entry::Verb(*verb, state.at));
                    true
                }
            };
            if ok {
                pc += 1;
                continue;
            }
            steps += 1;
            if steps >= MOST_STEPS {
                return Err(Failure::Unsupported(
                    "a search of more than ten million steps",
                ));
            }
            match self.retry(state, place)? {
                Ok(next) => pc = next,
                Err(end) => return Ok(end),
            }
        }
    }

    fn call(&self, state: &mut State, group: u32, from: usize) -> Result<(), Failure> {
        let mut call = state.call.as_ref();
        while let Some(outer) = call {
            if outer.group == group {
                if outer.at == state.at && outer.seen == state.seen {
                    return Err(Failure::Wrong(52));
                }
                break;
            }
            call = outer.outer.as_ref();
        }
        state.stack.push(Entry::Called(group));
        let call = Call {
            group,
            from,
            at: state.at,
            seen: state.seen,
            groups: state.groups.clone(),
            slots: state.slots.clone(),
            outer: state.call.clone(),
        };
        state.set_call(Some(call.into()));
        Ok(())
    }

    /// Goes back to the last choice: the operation to go on from, or how it ends.
    fn retry(&self, state: &mut State, place: usize) -> Result<Result<usize, End>, Failure> {
        while let Some(entry) = state.stack.pop() {
            let Some(choice) = state.undo(entry) else {
                continue;
            };
            match choice {
                Entry::Choice(pc, at) | Entry::Guard(pc, at) => {
                    state.at = at;
                    return Ok(Ok(pc));
                }
                Entry::Shorter(pc, least, most) => {
                    let Op::Many(.., next) = &self.program.ops[pc] else {
                        continue;
                    };
                    // Only where the next character is the one that must follow.
                    let mut at = most;
                    if let Some(next) = next {
                        let is_next = |at: usize| at < self.end && self.text[at] == *next;
                        while at > least && !is_next(at) {
                            at -= 1;
                        }
                    }
                    if at > least {
                        state.stack.push(Entry::Shorter(pc, least, at - 1));
                    }
                    state.at = at;
                    return Ok(Ok(pc + 1));
                }
                Entry::Longer(pc, at, more) => {
                    let Op::Many(one, ..) = &self.program.ops[pc] else {
                        continue;
                    };
                    if more == 0 || !self.matches(one, at) {
                        continue;
                    }
                    let more = if more == u32::MAX { more } else { more - 1 };
                    state.stack.push(Entry::Longer(pc, at + 1, more));
                    state.at = at + 1;
                    return Ok(Ok(pc + 1));
                }
                Entry::Later(pc, at, last) => {
                    if at < last {
                        state.stack.push(Entry::Later(pc, at + 1, last));
                    }
                    state.at = at;
                    return Ok(Ok(pc));
                }
                Entry::Verb(verb, at) => match self.abandon(state) {
                    Some(Entry::Guard(pc, at)) => {
                        state.at = at;
                        return Ok(Ok(pc));
                    }
                    Some(_) => {}
                    None => {
                        // PCRE2 first looks for the places where a match can start.
                        return match verb {
                            Verb::Commit if at == place => Err(Failure::Unsupported(
                                "`(*COMMIT)` before the first character",
                            )),
                            Verb::Commit => Ok(Err(End::Skip(None))),
                            Verb::Skip => Ok(Err(End::Skip(Some(at)))),
                            _ => Ok(Err(End::Nothing)),
                        };
                    }
                },
                _ => {}
            }
        }
        Ok(Err(End::Nothing))
    }

    /// Gives up every choice until the one that a verb can't pass.
    fn abandon(&self, state: &mut State) -> Option<Entry> {
        let inside = state.call.as_ref().map(|call| call.group);
        while let Some(entry) = state.stack.pop() {
            match state.undo(entry) {
                Some(entry @ Entry::Guard(..)) => return Some(entry),
                Some(entry @ Entry::Called(group)) if Some(group) == inside => return Some(entry),
                _ => continue,
            }
        }
        None
    }
}

//! From the parts of a pattern to the operations of the [matcher](super::matcher).
use super::{
    Newline, Stop,
    lengths::{Behinds, named},
    parse::{
        ASCII_WORDS, CASELESS, DOTALL, Item, MULTILINE, Mode, Name, Open, POSIX, Parser, Token,
        UCP, UNGREEDY, UNLIMITED, UTF, Verb,
    },
    unicode::{any_case, is_horizontal, is_vertical},
};
use std::{iter::Peekable, rc::Rc};

/// The most operations of a pattern.
const MOST: usize = 2_000_000;

/// What matches one character.
#[derive(Clone)]
pub enum One {
    Any,
    Char(u32),
    /// Whatever doesn't start an end of line that isn't only a line feed.
    NotNewline,
    Set(Rc<Set>),
}

pub struct Set {
    /// The characters below 256.
    low: [u64; 4],
    items: Vec<Item>,
    negated: bool,
    options: u32,
}
impl Set {
    fn new(items: Vec<Item>, negated: bool, options: u32) -> Self {
        let mut set = Self {
            low: [0; 4],
            items,
            negated,
            options,
        };
        for c in 0..256 {
            if set.finds(c) {
                set.low[c as usize / 64] |= 1 << (c % 64);
            }
        }
        set
    }
    pub fn has(&self, c: u32) -> bool {
        match self.low.get(c as usize / 64) {
            Some(word) => word >> (c % 64) & 1 == 1,
            None => self.finds(c),
        }
    }
    fn finds(&self, c: u32) -> bool {
        self.items.iter().any(|item| self.accepts(item, c)) != self.negated
    }
    fn accepts(&self, item: &Item, c: u32) -> bool {
        let caseless = self.options & CASELESS != 0;
        let ascii = u8::try_from(c).ok().filter(u8::is_ascii);
        match item {
            Item::Range(first, last) => {
                let within = |c: u32| (*first..=*last).contains(&c);
                within(c) || caseless && other_case(c, self.options, within)
            }
            Item::Property(property, negated) => {
                let property = if caseless {
                    property.caseless()
                } else {
                    *property
                };
                property.holds(c) != *negated
            }
            Item::Letter(letter) => {
                let is = match letter.to_ascii_lowercase() {
                    b'h' => is_horizontal(c),
                    b'v' => is_vertical(c),
                    b'd' => ascii.is_some_and(|c| c.is_ascii_digit()),
                    b's' => matches!(c, 9..=13 | 0x20),
                    _ => super::escape::is_word(c),
                };
                is != letter.is_ascii_uppercase()
            }
            Item::Posix(class, negated) => {
                let name = match POSIX[*class] {
                    "lower" | "upper" if caseless => "alpha",
                    name => name,
                };
                let is = ascii.is_some_and(|c| match name {
                    "alpha" => c.is_ascii_alphabetic(),
                    "lower" => c.is_ascii_lowercase(),
                    "upper" => c.is_ascii_uppercase(),
                    "alnum" => c.is_ascii_alphanumeric(),
                    "blank" => matches!(c, 9 | b' '),
                    "cntrl" => c.is_ascii_control(),
                    "digit" => c.is_ascii_digit(),
                    "graph" => c.is_ascii_graphic(),
                    "print" => c.is_ascii_graphic() || c == b' ',
                    "punct" => c.is_ascii_punctuation(),
                    "space" => matches!(c, 9..=13 | b' '),
                    "word" => c.is_ascii_alphanumeric() || c == b'_',
                    "xdigit" => c.is_ascii_hexdigit(),
                    _ => true,
                });
                is != *negated
            }
        }
    }
}

/// Whether `f` accepts another case of a character. Only ASCII has one without Unicode.
pub fn other_case(c: u32, options: u32, mut f: impl FnMut(u32) -> bool) -> bool {
    if options & (UTF | UCP) != 0 {
        return any_case(c, f);
    }
    u8::try_from(c).is_ok_and(|c| c.is_ascii_alphabetic() && f(u32::from(c ^ 0x20)))
}

#[derive(Clone, Copy)]
pub enum Place {
    TextStart,
    LineStart,
    /// The end, or before the last end of line.
    LastLineEnd,
    LineEnd,
    TextEnd,
    /// Where the search starts.
    SearchStart,
    /// Whether it is the limit of a word, and whether words have letters of every script.
    Word(bool, bool),
}

/// The slots keep a number for one group, such as where it starts.
#[derive(Clone)]
pub enum Op {
    One(One),
    /// One character several times, and the character that must follow.
    Many(One, u32, u32, Mode, Option<u32>),
    At(Place),
    /// What one of these groups matched, and whether case counts.
    Same(Rc<[u32]>, Option<u32>),
    Newline(bool),
    Cluster,
    /// `\K`
    SetStart,
    /// Goes on with the first, and tries the other if that fails.
    Split(usize, usize),
    Jump(usize),
    /// Keeps the position.
    Mark(usize),
    /// Goes back to repeat a group unless it matched nothing, and whether leaving comes first.
    Loop(usize, usize, bool),
    /// Closes a group that started at a slot. A call of this group returns.
    Capture(u32, usize),
    /// The same for `(*ACCEPT)`, without returning.
    Close(u32, usize),
    /// Keeps how many choices are left to try.
    Hold(usize),
    /// Forgets the choices made since.
    Cut(usize),
    /// Where to go on if what follows fails.
    Guard(usize),
    /// Undoes everything since a slot, and goes on elsewhere from the position of another one.
    Undo(usize, usize, usize),
    /// Goes back to a position, and whether what was read counts as seen.
    Back(usize, bool),
    Behind(usize),
    BehindRange(usize, usize),
    /// Fails unless the position is this one.
    Ends(usize),
    Call(u32),
    /// Goes elsewhere unless one of the groups is set.
    IfSet(Rc<[u32]>, usize),
    /// Goes elsewhere unless one of the groups is being called, or any.
    IfCalled(Option<Rc<[u32]>>, usize),
    Verb(Verb),
    Finish,
}

pub struct Program {
    pub ops: Vec<Op>,
    /// Where the code of each group is, the whole pattern being the first.
    pub starts: Vec<usize>,
    pub slots: usize,
    /// The character that every match starts with.
    pub first: Option<u32>,
    /// One that every match holds. Without it in the text, there is no need to try.
    pub required: Option<One>,
    /// Whether the pattern has a carriage return or a line feed.
    pub has_newline: bool,
}

enum Node {
    One(One),
    Op(Op),
    Group(Box<Group>),
    Repeat(Box<Node>, u32, u32, Mode),
}

struct Group {
    open: Open,
    branches: Vec<Branch>,
    /// The slots it uses.
    slot: usize,
    /// The groups that its condition names.
    groups: Rc<[u32]>,
}
impl Group {
    /// The last character that it always matches.
    fn required(&self) -> Option<One> {
        if !matches!(self.open, Open::Plain | Open::Atomic | Open::Capture(_)) {
            return None;
        }
        let mut each = self.branches.iter().map(|branch| {
            let nodes = branch.nodes.iter().rev();
            nodes.filter_map(Node::required).next()
        });
        let found = each.next()??;
        each.all(|other| match (&found, other) {
            (One::Char(a), Some(One::Char(b))) => *a == b,
            _ => false,
        })
        .then_some(found)
    }
}
impl Node {
    fn required(&self) -> Option<One> {
        match self {
            Self::One(One::Char(c)) => Some(One::Char(*c)),
            Self::One(One::Set(set)) => match &set.items[..] {
                [Item::Range(from, to)] if from == to && !set.negated => {
                    Some(One::Set(set.clone()))
                }
                _ => None,
            },
            Self::Group(group) => group.required(),
            Self::Repeat(node, 1.., ..) => node.required(),
            _ => None,
        }
    }
}
struct Branch {
    nodes: Vec<Node>,
    /// How far it goes back, from the least to the most.
    behind: Option<(usize, usize)>,
}

type Tokens<'a> = Peekable<std::iter::Enumerate<std::slice::Iter<'a, (Token, u32)>>>;

struct Compiler<'a> {
    pattern: &'a Parser<'a>,
    behinds: Behinds<'a>,
    newline: Newline,
    any_newline: bool,
    program: Program,
    /// The groups that are open, and where each starts.
    open: Vec<(u32, usize)>,
    /// For each assertion, the groups open around it and the jumps to its end.
    looks: Vec<(usize, Vec<usize>)>,
}

/// The errors that PCRE2 finds while it compiles, and the offset.
fn check(pattern: &Parser) -> Result<(), (u32, usize)> {
    let mut looks = Vec::new();
    let exists = |group, offset| match group > pattern.groups {
        true => Err((15, offset)),
        false => Ok(()),
    };
    for (token, _) in &pattern.tokens {
        match token {
            Token::Open(open) => {
                looks.push(matches!(open, Open::Look(_)));
                match open {
                    Open::If(offset, group) => exists(*group, *offset)?,
                    Open::IfName(name) | Open::IfCalled(name)
                        if named(pattern, *name).is_none() =>
                    {
                        return Err((15, name.0));
                    }
                    Open::IfCalledNumber(name) if named(pattern, *name).is_none() => {
                        let mut group = 0;
                        for at in 1..name.1 {
                            group = group * 10 + (pattern.text[name.0 + at] - u32::from(b'0'));
                            if group > 65535 {
                                return Err((61, name.0 + at));
                            }
                        }
                        exists(group, name.0)?;
                    }
                    _ => {}
                }
            }
            Token::Close => {
                looks.pop();
            }
            Token::Same(group, offset) | Token::Call(group, offset) => exists(*group, *offset)?,
            Token::SameName(name) | Token::CallName(name) if named(pattern, *name).is_none() => {
                return Err((15, name.0));
            }
            Token::Letter(b'K') if looks.contains(&true) => {
                return Err((99, pattern.text.len()));
            }
            _ => {}
        }
    }
    // The choices of each condition. The offset is that of the last reference before.
    let mut groups: Vec<(Option<&Open>, u32, usize)> = vec![(None, 1, 0)];
    for (token, _) in &pattern.tokens {
        let Some((_, choices, offset)) = groups.last_mut() else {
            break;
        };
        match token {
            Token::Open(open) => {
                match open {
                    Open::Define(at) => *offset = *at,
                    Open::If(at, _) => *offset = at.saturating_sub(2),
                    _ => {}
                }
                groups.push((Some(open), 1, 0));
            }
            Token::Or => {
                *choices += 1;
                *offset = 0;
            }
            Token::Same(_, at) | Token::Call(_, at) => *offset = *at,
            Token::SameName(name) | Token::CallName(name) => *offset = name.0,
            Token::Close => {
                let closed = groups.pop();
                let offset = groups.last().map_or(0, |group| group.2);
                match closed {
                    Some((Some(Open::Define(_)), 2.., _)) => return Err((54, offset)),
                    Some((Some(open), 3.., _)) if open.is_condition() => {
                        return Err((27, offset));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(())
}

impl Open {
    fn is_condition(&self) -> bool {
        !matches!(
            self,
            Self::Capture(_) | Self::Plain | Self::Atomic | Self::Look(_) | Self::Define(_)
        )
    }
}

pub fn compile(
    pattern: &Parser,
    newline: Newline,
    any_newline: bool,
) -> Result<Program, (Stop, usize)> {
    let mut behinds = Behinds::new(pattern);
    if pattern.looks_behind {
        let checked = behinds.check(0, &[]);
        checked.map_err(|code| (Stop::Wrong(code), behinds.wrong.unwrap_or(usize::MAX)))?;
    }
    check(pattern).map_err(|(code, offset)| (Stop::Wrong(code), offset))?;
    let mut compiler = Compiler {
        pattern,
        behinds,
        newline,
        any_newline,
        program: Program {
            ops: Vec::new(),
            starts: vec![usize::MAX; pattern.groups as usize + 1],
            slots: 0,
            first: None,
            required: None,
            has_newline: false,
        },
        open: Vec::new(),
        looks: Vec::new(),
    };
    let mut tokens = pattern.tokens.iter().enumerate().peekable();
    let whole = compiler.group(Open::Plain, None, &mut tokens);
    let mut emit = || {
        compiler.branches(&whole)?;
        compiler.add(Op::Finish)
    };
    emit().map_err(|stop| (stop, 0))?;
    let mut program = compiler.program;
    let accept = |token: &(Token, u32)| matches!(token.0, Token::Verb(Verb::Accept));
    if !pattern.tokens.iter().any(accept) {
        program.required = whole.required();
    }
    program.starts[0] = 0;
    let mut starts = program.ops.iter().filter(|op| !matches!(op, Op::Mark(_)));
    program.first = match starts.next() {
        Some(Op::One(One::Char(c)) | Op::Many(One::Char(c), 1.., ..)) => Some(*c),
        _ => None,
    };
    // What a repetition must find next, if it is a character.
    for at in 1..program.ops.len() {
        let Op::One(One::Char(c)) = program.ops[at] else {
            continue;
        };
        if let Op::Many(.., next) = &mut program.ops[at - 1] {
            *next = Some(c);
        }
    }
    Ok(program)
}

impl Compiler<'_> {
    fn slots(&mut self, count: usize) -> usize {
        self.program.slots += count;
        self.program.slots - count
    }

    /// Every group with this name.
    fn named(&self, (start, length): Name) -> Rc<[u32]> {
        let name = &self.pattern.text[start..start + length];
        let same = self.pattern.names.iter().filter(|named| named.name == name);
        same.map(|named| named.group).collect()
    }

    /// The group that opened before the next token, `at` being the place of its own.
    fn group(&mut self, open: Open, at: Option<usize>, tokens: &mut Tokens) -> Group {
        let groups = match open {
            Open::If(_, group) => [group].into(),
            Open::IfName(name) | Open::IfCalled(name) => self.named(name),
            Open::IfCalledNumber((start, length)) => {
                let digits = &self.pattern.text[start + 1..start + length];
                let add = |n: u32, c: &u32| n * 10 + (c - u32::from(b'0'));
                match self.named((start, length)) {
                    // `R` alone is any call.
                    groups if groups.is_empty() && digits.is_empty() => groups,
                    groups if groups.is_empty() => [digits.iter().fold(0, add)].into(),
                    groups => groups,
                }
            }
            _ => [].into(),
        };
        // A name has priority on a number.
        let open = match open {
            Open::IfCalledNumber(name) if named(self.pattern, name).is_some() => Open::IfName(name),
            open => open,
        };
        let slot = self.slots(3);
        let mut branches = Vec::new();
        let least = at.and_then(|at| self.behinds.shortest.get(&at).copied());
        let mut start = at;
        loop {
            let most = start.and_then(|start| self.behinds.longest.get(&start).copied());
            let behind = most.filter(|most| *most > 0);
            let behind = behind.map(|most| (least.unwrap_or(most), most));
            let nodes = self.nodes(tokens);
            branches.push(Branch { nodes, behind });
            match tokens.next() {
                Some((at, (Token::Or, _))) => start = Some(at),
                _ => break,
            }
        }
        Group {
            open,
            branches,
            slot,
            groups,
        }
    }

    /// What comes before the next choice or the end of the group.
    fn nodes(&mut self, tokens: &mut Tokens) -> Vec<Node> {
        let mut nodes: Vec<Node> = Vec::new();
        while let Some((at, (token, options))) =
            tokens.next_if(|(_, (token, _))| !matches!(token, Token::Or | Token::Close))
        {
            let has = |option| options & option != 0;
            let set = |item| One::Set(Set::new(vec![item], false, *options).into());
            let same = |groups| Op::Same(groups, has(CASELESS).then_some(*options));
            let node = match token {
                Token::Char(c) => {
                    self.program.has_newline |= matches!(c, 10 | 13);
                    let varies = has(CASELESS) && other_case(*c, *options, |_| true);
                    Node::One(match varies {
                        true => set(Item::Range(*c, *c)),
                        false => One::Char(*c),
                    })
                }
                Token::Dot if has(DOTALL) => Node::One(One::Any),
                Token::Dot | Token::Letter(b'N') => Node::One(match self.newline {
                    Newline::Feed => One::Set(Set::new(vec![Item::Range(10, 10)], true, 0).into()),
                    _ => One::NotNewline,
                }),
                Token::Property(property, negated) => {
                    Node::One(set(Item::Property(*property, *negated)))
                }
                Token::Class(items, negated) => {
                    self.program.has_newline |= items.iter().any(
                        |item| matches!(item, Item::Range(a, b) if [a, b].iter().any(|c| matches!(c, 10 | 13))),
                    );
                    Node::One(One::Set(Set::new(items.clone(), *negated, *options).into()))
                }
                Token::Start => Node::Op(Op::At(match has(MULTILINE) {
                    true => Place::LineStart,
                    false => Place::TextStart,
                })),
                Token::End => Node::Op(Op::At(match has(MULTILINE) {
                    true => Place::LineEnd,
                    false => Place::LastLineEnd,
                })),
                Token::Letter(letter) => match letter {
                    b'A' => Node::Op(Op::At(Place::TextStart)),
                    b'G' => Node::Op(Op::At(Place::SearchStart)),
                    b'Z' => Node::Op(Op::At(Place::LastLineEnd)),
                    b'z' => Node::Op(Op::At(Place::TextEnd)),
                    b'b' | b'B' => {
                        let unicode = has(UCP) && !has(ASCII_WORDS);
                        Node::Op(Op::At(Place::Word(*letter == b'b', unicode)))
                    }
                    b'K' => Node::Op(Op::SetStart),
                    b'R' => Node::Op(Op::Newline(self.any_newline)),
                    b'X' => Node::Op(Op::Cluster),
                    b'C' => Node::One(One::Any),
                    letter => Node::One(set(Item::Letter(*letter))),
                },
                Token::Same(group, _) => Node::Op(same([*group].into())),
                Token::SameName(name) => Node::Op(same(self.named(*name))),
                Token::Call(group, _) => Node::Op(Op::Call(*group)),
                Token::CallName(name) => {
                    Node::Op(Op::Call(named(self.pattern, *name).unwrap_or(0)))
                }
                Token::Verb(verb) => Node::Op(Op::Verb(*verb)),
                Token::Open(open) => Node::Group(self.group(*open, Some(at), tokens).into()),
                Token::Repeat(min, max, mode) => {
                    let mode = match mode {
                        Mode::Greedy if has(UNGREEDY) => Mode::Lazy,
                        Mode::Lazy if has(UNGREEDY) => Mode::Greedy,
                        mode => *mode,
                    };
                    let Some(node) = nodes.pop() else {
                        continue;
                    };
                    Node::Repeat(node.into(), *min, *max, mode)
                }
                Token::Or | Token::Close => continue,
            };
            nodes.push(node);
        }
        nodes
    }

    // ---- The operations ----

    fn here(&self) -> usize {
        self.program.ops.len()
    }
    fn add(&mut self, op: Op) -> Result<(), Stop> {
        if self.here() >= MOST {
            return Err(Stop::Unsupported("a pattern this large"));
        }
        self.program.ops.push(op);
        Ok(())
    }
    /// Adds an operation that goes elsewhere, and returns its place for [`Self::land`].
    fn leap(&mut self, op: Op) -> Result<usize, Stop> {
        self.add(op)?;
        Ok(self.here() - 1)
    }
    /// Makes an operation go here.
    fn land(&mut self, at: usize) {
        let here = self.here();
        match &mut self.program.ops[at] {
            Op::Split(_, to)
            | Op::Jump(to)
            | Op::Guard(to)
            | Op::Undo(.., to)
            | Op::IfSet(_, to)
            | Op::IfCalled(_, to) => *to = here,
            _ => {}
        }
    }

    fn sequence(&mut self, nodes: &[Node]) -> Result<(), Stop> {
        nodes.iter().try_for_each(|node| self.node(node))
    }

    fn branches(&mut self, group: &Group) -> Result<(), Stop> {
        let mut ends = Vec::new();
        for (n, branch) in group.branches.iter().enumerate() {
            let next = match n + 1 < group.branches.len() {
                true => Some(self.leap(Op::Split(self.here() + 1, 0))?),
                false => None,
            };
            match branch.behind {
                Some((least, most)) if least < most => {
                    self.add(Op::BehindRange(least, most))?;
                    self.sequence(&branch.nodes)?;
                    self.add(Op::Ends(group.slot))?;
                }
                behind => {
                    if let Some((_, most)) = behind {
                        self.add(Op::Behind(most))?;
                    }
                    self.sequence(&branch.nodes)?;
                }
            }
            if let Some(next) = next {
                ends.push(self.leap(Op::Jump(0))?);
                self.land(next);
            }
        }
        ends.into_iter().for_each(|end| self.land(end));
        Ok(())
    }

    fn node(&mut self, node: &Node) -> Result<(), Stop> {
        match node {
            Node::One(one) => self.add(Op::One(one.clone())),
            Node::Op(Op::Verb(Verb::Accept)) => self.accept(),
            Node::Op(op) => self.add(op.clone()),
            Node::Group(group) => self.add_group(group),
            Node::Repeat(node, min, max, mode) => self.repeat(node, *min, *max, *mode),
        }
    }

    fn accept(&mut self) -> Result<(), Stop> {
        let outside = self.looks.last().map_or(0, |look| look.0);
        for at in (outside..self.open.len()).rev() {
            let (group, slot) = self.open[at];
            self.add(Op::Close(group, slot))?;
        }
        if self.looks.is_empty() {
            return self.add(Op::Verb(Verb::Accept));
        }
        let jump = self.leap(Op::Jump(0))?;
        if let Some(look) = self.looks.last_mut() {
            look.1.push(jump);
        }
        Ok(())
    }

    /// The choices of an assertion, where `(*ACCEPT)` only goes to its end.
    fn look(&mut self, group: &Group) -> Result<(), Stop> {
        self.looks.push((self.open.len(), Vec::new()));
        self.branches(group)?;
        let (_, jumps) = self.looks.pop().unwrap_or_default();
        jumps.into_iter().for_each(|jump| self.land(jump));
        Ok(())
    }

    fn add_group(&mut self, group: &Group) -> Result<(), Stop> {
        let (start, held) = (group.slot, group.slot + 1);
        match group.open {
            Open::Plain => self.branches(group),
            Open::Capture(number) => {
                let first = &mut self.program.starts[number as usize];
                *first = (*first).min(self.program.ops.len());
                self.add(Op::Mark(start))?;
                self.open.push((number, start));
                self.branches(group)?;
                self.open.pop();
                self.add(Op::Capture(number, start))
            }
            Open::Atomic => {
                self.add(Op::Hold(held))?;
                self.branches(group)?;
                self.add(Op::Cut(held))
            }
            Open::Look(look) if look.negative => {
                self.add(Op::Mark(start))?;
                self.add(Op::Hold(held))?;
                let guard = self.leap(Op::Guard(0))?;
                self.look(group)?;
                let undo = self.leap(Op::Undo(held, start, 0))?;
                self.land(undo);
                self.add(Op::Verb(Verb::Fail))?;
                self.land(guard);
                Ok(())
            }
            Open::Look(look) => {
                self.add(Op::Mark(start))?;
                if look.atomic {
                    self.add(Op::Hold(held))?;
                }
                self.look(group)?;
                if look.atomic {
                    self.add(Op::Cut(held))?;
                }
                self.add(Op::Back(start, true))
            }
            // Only calls go there.
            Open::Define(_) => {
                let over = self.leap(Op::Jump(0))?;
                self.branches(group)?;
                self.land(over);
                Ok(())
            }
            _ => self.condition(group),
        }
    }

    fn condition(&mut self, group: &Group) -> Result<(), Stop> {
        let mut nodes = &*group.branches[0].nodes;
        let groups = || group.groups.clone();
        let mut otherwise = None;
        match group.open {
            Open::If(..) | Open::IfName(_) => {
                otherwise = Some(self.leap(Op::IfSet(groups(), 0))?);
            }
            Open::IfCalledNumber(_) if group.groups.is_empty() => {
                otherwise = Some(self.leap(Op::IfCalled(None, 0))?);
            }
            Open::IfCalled(_) | Open::IfCalledNumber(_) => {
                otherwise = Some(self.leap(Op::IfCalled(Some(groups()), 0))?);
            }
            Open::IfTrue(true) => {}
            Open::IfTrue(false) => otherwise = Some(self.leap(Op::Jump(0))?),
            _ => {
                let Some((Node::Group(look), rest)) = nodes.split_first() else {
                    return Err(Stop::Unsupported("this condition"));
                };
                nodes = rest;
                let (start, held) = (look.slot, look.slot + 1);
                self.add(Op::Mark(start))?;
                self.add(Op::Hold(held))?;
                let guard = self.leap(Op::Guard(0))?;
                self.look(look)?;
                if matches!(look.open, Open::Look(look) if look.negative) {
                    otherwise = Some(self.leap(Op::Undo(held, start, 0))?);
                    self.land(guard);
                } else {
                    self.add(Op::Cut(held))?;
                    self.add(Op::Back(start, false))?;
                    otherwise = Some(guard);
                }
            }
        }
        self.sequence(nodes)?;
        let end = self.leap(Op::Jump(0))?;
        if let Some(otherwise) = otherwise {
            self.land(otherwise);
        }
        if let Some(branch) = group.branches.get(1) {
            self.sequence(&branch.nodes)?;
        }
        self.land(end);
        Ok(())
    }

    fn repeat(&mut self, node: &Node, min: u32, mut max: u32, mode: Mode) -> Result<(), Stop> {
        if let Node::One(one) = node {
            return match (min, max) {
                (_, 0) => Ok(()),
                (1, 1) => self.node(node),
                _ => self.add(Op::Many(one.clone(), min, max, mode, None)),
            };
        }
        let group = match node {
            Node::Group(group) => Some(group),
            _ => None,
        };
        let open = group.map(|group| group.open);
        if matches!(open, Some(Open::Define(_))) {
            return self.node(node);
        }
        // `(*ACCEPT)` ends the match each time.
        if matches!(open, Some(Open::Look(_))) && max == UNLIMITED {
            max = min + 1;
        }
        if max == 0 {
            let over = self.leap(Op::Jump(0))?;
            self.node(node)?;
            self.land(over);
            return Ok(());
        }
        let slot = self.slots(2);
        if mode == Mode::Possessive {
            self.add(Op::Hold(slot))?;
        }
        let split = |compiler: &mut Self| {
            let next = compiler.here() + 1;
            compiler.leap(match mode {
                Mode::Lazy => Op::Split(usize::MAX, next),
                _ => Op::Split(next, usize::MAX),
            })
        };
        let mut ends = Vec::new();
        if max == UNLIMITED {
            for _ in 1..min {
                self.node(node)?;
            }
            if min == 0 {
                ends.push(split(self)?);
            }
            let start = self.here();
            self.add(Op::Mark(slot + 1))?;
            self.node(node)?;
            self.add(Op::Loop(slot + 1, start, mode == Mode::Lazy))?;
        } else {
            for _ in 0..min {
                self.node(node)?;
            }
            for _ in min..max {
                ends.push(split(self)?);
                self.node(node)?;
            }
        }
        let here = self.here();
        for end in ends {
            if let Op::Split(first, second) = &mut self.program.ops[end] {
                let end = if mode == Mode::Lazy { first } else { second };
                *end = here;
            }
        }
        if mode == Mode::Possessive {
            self.add(Op::Cut(slot))?;
        }
        Ok(())
    }
}

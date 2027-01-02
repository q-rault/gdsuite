//! From the text of a pattern to its parts: `parse_regex` of `pcre2_compile.c`. It finds
//! the same errors in the same order, and leaves the same offset with each.
use super::{
    Newline, Stop,
    escape::Escape,
    unicode::{self, Property},
};

/// The maximum of a repetition that has none.
pub const UNLIMITED: u32 = 65536;

// The options, which can change inside a pattern.
pub const CASELESS: u32 = 1;
pub const MULTILINE: u32 = 1 << 1;
pub const DOTALL: u32 = 1 << 2;
const EXTENDED: u32 = 1 << 3;
const EXTENDED_MORE: u32 = 1 << 4;
pub const UNGREEDY: u32 = 1 << 5;
const NO_AUTO_CAPTURE: u32 = 1 << 6;
pub const UTF: u32 = 1 << 7;
pub const UCP: u32 = 1 << 8;
const ASCII_DIGITS: u32 = 1 << 9;
const ASCII_SPACES: u32 = 1 << 10;
pub const ASCII_WORDS: u32 = 1 << 11;
const ASCII_POSIX: u32 = 1 << 12;
const ASCII_HEX: u32 = 1 << 13;
const RESTRICTED: u32 = 1 << 14;

/// Where a name starts in the pattern, and its length.
pub type Name = (usize, usize);

#[derive(Clone, Debug)]
pub enum Item {
    Range(u32, u32),
    /// `\d`, `\h` and the like.
    Letter(u8),
    Property(Property, bool),
    /// A POSIX class, by its place in [`POSIX`], and whether it is negated.
    Posix(usize, bool),
}

#[derive(Clone, Debug)]
pub enum Token {
    Char(u32),
    Dot,
    /// `^`
    Start,
    /// `$`
    End,
    Letter(u8),
    Property(Property, bool),
    Class(Vec<Item>, bool),
    /// A group, and where an error is when there is no such group.
    Same(u32, usize),
    SameName(Name),
    Call(u32, usize),
    CallName(Name),
    Open(Open),
    Or,
    Close,
    Repeat(u32, u32, Mode),
    Verb(Verb),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Greedy,
    Lazy,
    Possessive,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verb {
    Accept,
    Fail,
    Commit,
    Prune,
    Skip,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Open {
    Capture(u32),
    Plain,
    Atomic,
    Look(Look),
    /// The next group is the condition.
    IfLook,
    /// Whether a group is set.
    If(usize, u32),
    IfName(Name),
    /// Whether the pattern calls itself through this group.
    IfCalled(Name),
    /// The same with a number, which a name like `R1` may also be.
    IfCalledNumber(Name),
    Define(usize),
    IfTrue(bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub negative: bool,
    /// What it holds can't be tried again.
    pub atomic: bool,
    /// For one that looks behind, where an error is.
    pub behind: Option<usize>,
}

pub const POSIX: [&str; 14] = [
    "alpha", "lower", "upper", "alnum", "ascii", "blank", "cntrl", "digit", "graph", "print",
    "punct", "space", "word", "xdigit",
];

pub struct Named {
    pub name: Vec<u32>,
    pub group: u32,
}

/// What a group gives back when it closes.
struct Nest {
    depth: u32,
    options: u32,
    /// In `(?|`, the number of groups before each choice, and the most that one had.
    reset: Option<(u32, u32)>,
    is_condition: bool,
}

pub struct Parser<'a> {
    pub text: &'a [u32],
    pub options: u32,
    newline: Newline,
    /// The groups so far.
    pub groups: u32,
    pub names: Vec<Named>,
    /// Where each group below 10 is first referred to.
    pub first_uses: [Option<usize>; 10],
    /// Whether two groups share a number.
    pub shares: bool,
    pub looks_behind: bool,
    pub tokens: Vec<(Token, u32)>,
}

/// How far a range of a class is.
#[derive(Clone, Copy, PartialEq)]
enum Range {
    No,
    Started,
    /// What comes before can't start a range.
    Forbidden,
    ForbiddenStarted(usize),
    Ready,
}

impl<'a> Parser<'a> {
    pub fn new(text: &'a [u32], options: u32, newline: Newline) -> Self {
        Self {
            text,
            options,
            newline,
            groups: 0,
            names: Vec::new(),
            first_uses: [None; 10],
            shares: false,
            looks_behind: false,
            tokens: Vec::new(),
        }
    }

    fn push(&mut self, token: Token) {
        self.tokens.push((token, self.options));
    }

    /// Parses from `at`, which an error leaves where it was found.
    pub fn parse(&mut self, at: &mut usize) -> Result<(), Stop> {
        let end = self.text.len();
        let wrong = |code| Err(Stop::Wrong(code));
        let mut depth = 0_u32;
        let mut nests: Vec<Nest> = Vec::new();
        let mut is_literal = false;
        // Whether the last token can be repeated, and whether it is a repetition.
        let mut can_repeat = false;
        let mut repeats = false;
        // 2 when a condition comes next, 1 after its callout.
        let mut wants_condition = 0;

        while *at < end {
            if depth > 250 {
                return wrong(19);
            }
            let c = self.text[*at];
            *at += 1;
            if is_literal {
                if c == 0x5c && self.is(*at, b'E') {
                    is_literal = false;
                    *at += 1;
                } else {
                    self.push(Token::Char(c));
                    can_repeat = true;
                    repeats = false;
                }
                continue;
            }
            if c == 0x5c && (self.is(*at, b'Q') || self.is(*at, b'E')) {
                is_literal = self.is(*at, b'Q');
                if wants_condition > 0 && is_literal && !self.has(*at + 1, "\\E") {
                    *at -= 1;
                    return wrong(28);
                }
                *at += 1;
                continue;
            }
            if self.options & EXTENDED != 0 {
                if matches!(c, 9..=13 | 0x20 | 0x85 | 0x200e | 0x200f | 0x2028 | 0x2029) {
                    continue;
                }
                if c == u32::from(b'#') {
                    while *at < end {
                        let length = self.newline.at(self.text, *at, end);
                        *at += length.unwrap_or(1);
                        if length.is_some() {
                            break;
                        }
                    }
                    continue;
                }
            }
            let c = u8::try_from(c).unwrap_or(0);
            if c == b'(' && self.has(*at, "?#") {
                *at += 1;
                while *at < end && !self.is(*at, b')') {
                    *at += 1;
                }
                if *at >= end {
                    return wrong(18);
                }
                *at += 1;
                continue;
            }
            if wants_condition > 0 {
                let ok = c == b'('
                    && end - *at >= 3
                    && if self.is(*at, b'*') {
                        let c = self.text[*at + 1];
                        u8::try_from(c).is_ok_and(|c| c.is_ascii_lowercase())
                    } else {
                        self.has(*at, "?=")
                            || self.has(*at, "?!")
                            || self.has(*at, "?<=")
                            || self.has(*at, "?<!")
                            || self.has(*at, "?C") && wants_condition == 2
                    };
                if !ok {
                    *at -= usize::from(wants_condition == 1);
                    return wrong(28);
                }
            }
            let is_condition = wants_condition > 0;
            let condition = std::mem::take(&mut wants_condition);
            let could_repeat = std::mem::take(&mut can_repeat);
            if std::mem::take(&mut repeats) && matches!(c, b'?' | b'+') {
                if let Some((Token::Repeat(_, _, mode), _)) = self.tokens.last_mut() {
                    *mode = match c {
                        b'?' => Mode::Lazy,
                        _ => Mode::Possessive,
                    };
                }
                continue;
            }
            let counts = match c {
                b'*' => Some((0, UNLIMITED)),
                b'+' => Some((1, UNLIMITED)),
                b'?' => Some((0, 1)),
                b'{' => self.counts(at).map_err(Stop::Wrong)?,
                _ => None,
            };
            if let Some((min, max)) = counts {
                if !could_repeat {
                    return wrong(9);
                }
                self.push(Token::Repeat(min, max, Mode::Greedy));
                repeats = true;
                continue;
            }
            match c {
                b'\\' => can_repeat = self.backslash(at)?,
                b'^' => self.push(Token::Start),
                b'$' => self.push(Token::End),
                b'.' => {
                    self.push(Token::Dot);
                    can_repeat = true;
                }
                b'[' => {
                    self.class(at)?;
                    can_repeat = true;
                }
                b'|' => {
                    if let Some(nest) = nests.last_mut()
                        && nest.depth == depth
                        && let Some((before, most)) = &mut nest.reset
                    {
                        *most = self.groups.max(*most);
                        self.groups = *before;
                    }
                    self.push(Token::Or);
                }
                b')' => {
                    can_repeat = true;
                    if nests.last().is_some_and(|nest| nest.depth == depth)
                        && let Some(nest) = nests.pop()
                    {
                        self.options = nest.options;
                        if let Some((_, most)) = nest.reset {
                            self.groups = self.groups.max(most);
                        }
                        can_repeat = !nest.is_condition;
                    }
                    if depth == 0 {
                        return wrong(22);
                    }
                    depth -= 1;
                    self.push(Token::Close);
                }
                b'(' if *at >= end => return wrong(14),
                b'(' if self.is(*at, b'*') && (*at + 1 >= end || self.is(*at + 1, b')')) => {
                    // An ordinary group that starts with a star, which can't repeat anything.
                }
                b'(' if self.is(*at, b'*') => {
                    let c = u8::try_from(self.text[*at + 1]).unwrap_or(0);
                    if c.is_ascii_lowercase() {
                        let open = self.spelled(at, is_condition)?;
                        depth += 1;
                        self.open(open, depth, is_condition, &mut nests);
                    } else {
                        can_repeat = self.verb(at)?;
                    }
                }
                b'(' if !self.is(*at, b'?') => {
                    depth += 1;
                    if self.options & NO_AUTO_CAPTURE == 0 {
                        self.capture()?;
                    } else {
                        self.push(Token::Open(Open::Plain));
                    }
                }
                b'(' => {
                    *at += 1;
                    let Some(&c) = self.text.get(*at) else {
                        return wrong(14);
                    };
                    let c = u8::try_from(c).unwrap_or(0);
                    let next_is = |text| self.has(*at + 1, text);
                    match c {
                        b'P' if *at + 1 >= end => {
                            *at += 1;
                            return wrong(14);
                        }
                        b'P' if next_is("=") => {
                            *at += 1;
                            let name = self.name(at, Some(b')')).map_err(Stop::Wrong)?;
                            self.push(Token::SameName(name));
                            can_repeat = true;
                        }
                        b'P' if !next_is("<") && !next_is(">") => {
                            *at += 2;
                            return wrong(41);
                        }
                        b'&' | b'P' if c == b'&' || next_is(">") => {
                            *at += usize::from(c == b'P');
                            let name = self.name(at, None).map_err(Stop::Wrong)?;
                            self.push(Token::CallName(name));
                            self.end_call(at)?;
                            can_repeat = true;
                        }
                        b'R' => {
                            *at += 1;
                            if !self.is(*at, b')') && !self.is(*at, b'(') {
                                return wrong(58);
                            }
                            self.push(Token::Call(0, *at));
                            self.end_call(at)?;
                            can_repeat = true;
                        }
                        b'+' if *at + 1 >= end => {
                            *at += 1;
                            return wrong(14);
                        }
                        b'+' if !self.is_digit(*at + 1) => {
                            *at += 2;
                            return wrong(29);
                        }
                        b'+' | b'-' | b'0'..=b'9' if c != b'-' || self.is_digit(*at + 1) => {
                            let sign = (!c.is_ascii_digit()).then_some(self.groups);
                            let group = self.number(at, sign, 65535, 61).map_err(Stop::Wrong)?;
                            self.push(Token::Call(group.unwrap_or(0), *at));
                            self.end_call(at)?;
                            can_repeat = true;
                        }
                        b'C' => {
                            // Godot has no function for the callouts.
                            self.callout(at)?;
                            wants_condition = (condition - 1).max(0);
                        }
                        b'(' => {
                            *at += 1;
                            if *at >= end {
                                return wrong(14);
                            }
                            depth += 1;
                            if self.is(*at, b'?') || self.is(*at, b'*') {
                                self.push(Token::Open(Open::IfLook));
                                *at -= 1;
                                wants_condition = 2;
                            } else {
                                let open = self.condition(at)?;
                                self.push(Token::Open(open));
                                if !self.is(*at, b')') {
                                    return wrong(24);
                                }
                                *at += 1;
                            }
                        }
                        b'>' => {
                            *at += 1;
                            depth += 1;
                            self.push(Token::Open(Open::Atomic));
                        }
                        b'=' | b'*' | b'!' => {
                            *at += 1;
                            depth += 1;
                            let look = Look {
                                negative: c == b'!',
                                atomic: c != b'*',
                                behind: None,
                            };
                            self.open(Open::Look(look), depth, is_condition, &mut nests);
                        }
                        b'<' if next_is("=") || next_is("!") || next_is("*") => {
                            let look = Look {
                                negative: next_is("!"),
                                atomic: !next_is("*"),
                                behind: Some(*at - 2),
                            };
                            *at += 2;
                            depth += 1;
                            self.looks_behind = true;
                            self.open(Open::Look(look), depth, is_condition, &mut nests);
                        }
                        b'<' | b'\'' | b'P' => {
                            *at += usize::from(c == b'P');
                            let close = if c == b'\'' { b'\'' } else { b'>' };
                            let name = self.name(at, Some(close)).map_err(Stop::Wrong)?;
                            self.capture()?;
                            depth += 1;
                            self.define(name)?;
                        }
                        b'[' => return Err(Stop::Unsupported("an extended class, `(?[`")),
                        _ => {
                            depth += 1;
                            let mut nest = Nest {
                                depth,
                                options: self.options,
                                reset: None,
                                is_condition: false,
                            };
                            if c == b'|' {
                                nest.reset = Some((self.groups, self.groups));
                                nests.push(nest);
                                self.shares = true;
                                self.push(Token::Open(Open::Plain));
                                *at += 1;
                                continue;
                            }
                            self.change(at)?;
                            if *at >= end {
                                return wrong(14);
                            }
                            *at += 1;
                            if !self.is(*at - 1, b')') {
                                nests.push(nest);
                                self.push(Token::Open(Open::Plain));
                                continue;
                            }
                            // The options hold until the group around it closes.
                            depth -= 1;
                            if nests.last().is_none_or(|nest| nest.depth != depth) {
                                nest.depth = depth;
                                nests.push(nest);
                            }
                        }
                    }
                }
                _ => {
                    self.push(Token::Char(self.text[*at - 1]));
                    can_repeat = true;
                }
            }
        }
        if depth > 0 {
            return wrong(14);
        }
        Ok(())
    }

    fn open(&mut self, open: Open, depth: u32, is_condition: bool, nests: &mut Vec<Nest>) {
        if is_condition {
            nests.push(Nest {
                depth,
                options: self.options,
                reset: None,
                is_condition: true,
            });
        }
        self.push(Token::Open(open));
    }

    fn capture(&mut self) -> Result<(), Stop> {
        if self.groups >= 65535 {
            return Err(Stop::Wrong(97));
        }
        self.groups += 1;
        self.push(Token::Open(Open::Capture(self.groups)));
        Ok(())
    }

    /// Gives a name to the last group.
    fn define(&mut self, (start, length): Name) -> Result<(), Stop> {
        if self.names.len() >= 10000 {
            return Err(Stop::Wrong(49));
        }
        let (name, group) = (&self.text[start..start + length], self.groups);
        for named in &self.names {
            if named.name == name {
                let mut same = self.names.iter().filter(|named| named.name == name);
                if same.any(|named| named.group == group) {
                    return Ok(());
                }
                break;
            }
            if named.group == group {
                return Err(Stop::Wrong(65));
            }
        }
        let name = name.to_vec();
        self.names.push(Named { name, group });
        Ok(())
    }

    /// After a backslash. Whether it can be repeated.
    fn backslash(&mut self, at: &mut usize) -> Result<bool, Stop> {
        let letter = match self.escape(at, false).map_err(Stop::Wrong)? {
            Escape::Char(c) => {
                self.push(Token::Char(c));
                return Ok(true);
            }
            Escape::Group(group) => {
                let mut offset = *at;
                if let Some(first) = self.first_uses.get_mut(group as usize) {
                    offset = *first.get_or_insert(offset);
                }
                self.push(Token::Same(group, offset));
                return Ok(true);
            }
            Escape::Letter(letter) => letter,
        };
        match letter {
            b'C' | b'X' | b'H' | b'h' | b'N' | b'R' | b'V' | b'v' => {
                self.push(Token::Letter(letter));
            }
            b'd' | b'D' | b's' | b'S' | b'w' | b'W' => {
                let token = match self.in_unicode(letter) {
                    Some((property, negated)) => Token::Property(property, negated),
                    None => Token::Letter(letter),
                };
                self.push(token);
            }
            b'p' | b'P' => {
                let (property, negated) = self.property(at).map_err(Stop::Wrong)?;
                self.push(Token::Property(property, negated != (letter == b'P')));
            }
            b'g' | b'k' => {
                let close = match self.text.get(*at).and_then(|c| u8::try_from(*c).ok()) {
                    Some(b'{') => b'}',
                    Some(b'<') => b'>',
                    Some(b'\'') => b'\'',
                    _ => return Err(Stop::Wrong(if letter == b'g' { 57 } else { 69 })),
                };
                if letter == b'g' && close != b'}' {
                    let mut number = *at + 1;
                    let groups = Some(self.groups);
                    let group = self.number(&mut number, groups, 65535, 61);
                    if let Some(group) = group.map_err(Stop::Wrong)? {
                        *at = number;
                        if !self.is(number, close) {
                            return Err(Stop::Wrong(119));
                        }
                        *at += 1;
                        self.push(Token::Call(group, *at));
                        return Ok(true);
                    }
                }
                let name = self.name(at, Some(close)).map_err(Stop::Wrong)?;
                self.push(match letter == b'k' || close == b'}' {
                    true => Token::SameName(name),
                    false => Token::CallName(name),
                });
            }
            _ => {
                self.push(Token::Letter(letter));
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The property that `\d`, `\s` or `\w` is with `(*UCP)`, and whether it is negated.
    fn in_unicode(&self, letter: u8) -> Option<(Property, bool)> {
        let (ascii, property) = match letter.to_ascii_lowercase() {
            b'd' => (ASCII_DIGITS, Property::Category(unicode::ND)),
            b's' => (ASCII_SPACES, Property::Space),
            _ => (ASCII_WORDS, Property::Word),
        };
        let applies = self.options & UCP != 0 && self.options & ascii == 0;
        applies.then_some((property, letter.is_ascii_uppercase()))
    }

    /// `(*name:`
    fn spelled(&mut self, at: &mut usize, is_condition: bool) -> Result<Open, Stop> {
        let (start, length) = self.name(at, None).map_err(Stop::Wrong)?;
        if *at >= self.text.len() {
            return Err(Stop::Wrong(14));
        }
        if !self.is(*at, b':') {
            *at += 1;
            return Err(Stop::Wrong(95));
        }
        let name: String = self.text[start..start + length]
            .iter()
            .filter_map(|c| char::from_u32(*c))
            .collect();
        let look = |negative, atomic, behind| {
            Some(Open::Look(Look {
                negative,
                atomic,
                behind,
            }))
        };
        // Where `(?<=` would have its offset.
        let behind = Some((*at).saturating_sub(3));
        let open = match &*name {
            "pla" | "positive_lookahead" => look(false, true, None),
            "plb" | "positive_lookbehind" => look(false, true, behind),
            "napla" | "non_atomic_positive_lookahead" => look(false, false, None),
            "naplb" | "non_atomic_positive_lookbehind" => look(false, false, behind),
            "nla" | "negative_lookahead" => look(true, true, None),
            "nlb" | "negative_lookbehind" => look(true, true, behind),
            "atomic" => Some(Open::Atomic),
            "scs" | "scan_substring" | "sr" | "asr" | "script_run" | "atomic_script_run" => None,
            _ => return Err(Stop::Wrong(95)),
        };
        if is_condition && !matches!(open, Some(Open::Look(look)) if look.atomic) {
            return Err(Stop::Wrong(28));
        }
        let Some(open) = open else {
            return Err(Stop::Unsupported("a script run or a scan of a group"));
        };
        *at += 1;
        self.looks_behind |= matches!(open, Open::Look(look) if look.behind.is_some());
        Ok(open)
    }

    /// `(*VERB)`: whether it can be repeated.
    fn verb(&mut self, at: &mut usize) -> Result<bool, Stop> {
        let (start, length) = self.name(at, None).map_err(Stop::Wrong)?;
        if !self.is(*at, b':') && !self.is(*at, b')') {
            return Err(Stop::Wrong(60));
        }
        let is = |name: &str| name.len() == length && self.has(start, name);
        let verb = match () {
            () if is("ACCEPT") => Some(Verb::Accept),
            () if is("F") || is("FAIL") => Some(Verb::Fail),
            () if is("COMMIT") => Some(Verb::Commit),
            () if is("PRUNE") => Some(Verb::Prune),
            () if is("SKIP") => Some(Verb::Skip),
            () if is("") || is("MARK") || is("THEN") => None,
            () => return Err(Stop::Wrong(60)),
        };
        *at += usize::from(self.has(*at, ":)"));
        if self.is(*at, b':') {
            if !self.text[*at..].contains(&u32::from(b')')) {
                *at = self.text.len();
                return Err(Stop::Wrong(60));
            }
            return Err(Stop::Unsupported(
                "a verb with a name, such as `(*MARK:name)`",
            ));
        }
        let Some(verb) = verb else {
            return Err(match is("THEN") {
                true => Stop::Unsupported("the verb `(*THEN)`"),
                false => Stop::Wrong(66),
            });
        };
        *at += 1;
        self.push(Token::Verb(verb));
        Ok(verb == Verb::Accept)
    }

    /// What follows the number or the name of a call.
    fn end_call(&mut self, at: &mut usize) -> Result<(), Stop> {
        if self.is(*at, b'(') {
            return Err(Stop::Unsupported("a call that returns groups"));
        }
        if !self.is(*at, b')') {
            return Err(Stop::Wrong(14));
        }
        *at += 1;
        Ok(())
    }

    fn callout(&mut self, at: &mut usize) -> Result<(), Stop> {
        let end = self.text.len();
        *at += 1;
        let Some(&c) = self.text.get(*at) else {
            return Err(Stop::Wrong(14));
        };
        if c != u32::from(b')') && !self.is_digit(*at) {
            let close = match u8::try_from(c).unwrap_or(0) {
                c @ (b'`' | b'\'' | b'"' | b'^' | b'%' | b'#' | b'$') => c,
                b'{' => b'}',
                _ => {
                    *at += 1;
                    return Err(Stop::Wrong(82));
                }
            };
            let start = *at;
            loop {
                *at += 1;
                if *at >= end {
                    *at = start;
                    return Err(Stop::Wrong(81));
                }
                if self.is(*at, close) {
                    *at += 1;
                    if !self.is(*at, close) {
                        break;
                    }
                }
            }
        } else {
            let mut n = 0;
            while self.is_digit(*at) {
                n = n * 10 + (self.text[*at] - u32::from(b'0'));
                *at += 1;
                if n > 255 {
                    return Err(Stop::Wrong(38));
                }
            }
        }
        if !self.is(*at, b')') {
            return Err(Stop::Wrong(39));
        }
        *at += 1;
        Ok(())
    }

    /// The condition of `(?(...)`, up to its parenthesis.
    fn condition(&mut self, at: &mut usize) -> Result<Open, Stop> {
        let groups = Some(self.groups);
        if let Some(group) = self.number(at, groups, 65535, 61).map_err(Stop::Wrong)? {
            if group == 0 {
                return Err(Stop::Wrong(15));
            }
            return Ok(Open::If(*at - 2, group));
        }
        let end = self.text.len();
        if end - *at >= 10 && self.has(*at, "VERSION") && !self.is(*at + 7, b')') {
            return self.version(at);
        }
        let is_call = self.has(*at, "R&");
        let close = match () {
            () if is_call => {
                *at += 1;
                b')'
            }
            () if self.is(*at, b'<') => b'>',
            () if self.is(*at, b'\'') => b'\'',
            () => {
                *at -= 1;
                b')'
            }
        };
        let name = self.name(at, Some(close)).map_err(Stop::Wrong)?;
        let (start, length) = name;
        *at -= usize::from(close == b')');
        Ok(match () {
            () if is_call => Open::IfCalled(name),
            () if close != b')' => Open::IfName(name),
            () if length == 6 && self.has(start, "DEFINE") => Open::Define(start),
            () if self.is(start, b'R') && (1..length).all(|n| self.is_digit(start + n)) => {
                Open::IfCalledNumber(name)
            }
            () => Open::IfName(name),
        })
    }

    fn version(&mut self, at: &mut usize) -> Result<Open, Stop> {
        let forward = |at: &mut usize| {
            *at = (*at + 1).min(self.text.len());
            Err(Stop::Wrong(79))
        };
        *at += 7;
        let or_later = self.is(*at, b'>');
        *at += usize::from(or_later);
        let is_equal = self.is(*at, b'=');
        *at += usize::from(is_equal);
        if !is_equal || !self.is_digit(*at) {
            return match or_later {
                true => Err(Stop::Wrong(79)),
                false => forward(at),
            };
        }
        let read = |at: &mut usize| self.number(at, None, 1000, 79).map_err(Stop::Wrong);
        let major = read(at)?.unwrap_or(0);
        let mut minor = 0;
        if self.is(*at, b'.') {
            *at += 1;
            if !self.is_digit(*at) {
                return forward(at);
            }
            minor = read(at)?.unwrap_or(0);
        }
        if !self.is(*at, b')') {
            return forward(at);
        }
        // The version of Godot's copy.
        const VERSION: (u32, u32) = (10, 49);
        Ok(Open::IfTrue(match or_later {
            true => VERSION >= (major, minor),
            false => VERSION == (major, minor),
        }))
    }

    /// The options of `(?i-m)` or `(?i-m:`.
    fn change(&mut self, at: &mut usize) -> Result<(), Stop> {
        let (mut set, mut unset) = (0, 0);
        let mut can_unset = true;
        let mut unsets = false;
        if self.is(*at, b'^') {
            self.options &= !(CASELESS
                | MULTILINE
                | NO_AUTO_CAPTURE
                | DOTALL
                | EXTENDED
                | EXTENDED_MORE
                | RESTRICTED);
            can_unset = false;
            *at += 1;
        }
        while *at < self.text.len() && !self.is(*at, b')') && !self.is(*at, b':') {
            let c = u8::try_from(self.text[*at]).unwrap_or(0);
            *at += 1;
            let options = match c {
                b'-' if !can_unset => return Err(Stop::Wrong(94)),
                b'-' => {
                    unsets = true;
                    can_unset = false;
                    continue;
                }
                b'a' => {
                    let one = match self.text.get(*at).and_then(|c| u8::try_from(*c).ok()) {
                        Some(b'D') => Some(ASCII_DIGITS),
                        Some(b'P') => Some(ASCII_POSIX | ASCII_HEX),
                        Some(b'S') => Some(ASCII_SPACES),
                        Some(b'T') => Some(ASCII_HEX),
                        Some(b'W') => Some(ASCII_WORDS),
                        _ => None,
                    };
                    *at += usize::from(one.is_some());
                    one.unwrap_or(
                        ASCII_DIGITS | ASCII_SPACES | ASCII_WORDS | ASCII_HEX | ASCII_POSIX,
                    )
                }
                // Two groups can always have the same name, unless this takes it away.
                b'J' if unsets => {
                    return Err(Stop::Unsupported("`(?-J)`"));
                }
                b'J' => 0,
                b'i' => CASELESS,
                b'm' => MULTILINE,
                b'n' => NO_AUTO_CAPTURE,
                b'r' => RESTRICTED,
                b's' => DOTALL,
                b'U' => UNGREEDY,
                b'x' if self.is(*at, b'x') => {
                    *at += 1;
                    EXTENDED | EXTENDED_MORE
                }
                b'x' => EXTENDED,
                _ => return Err(Stop::Wrong(11)),
            };
            *(if unsets { &mut unset } else { &mut set }) |= options;
        }
        if set & (EXTENDED | EXTENDED_MORE) == EXTENDED || unset & EXTENDED != 0 {
            unset |= EXTENDED_MORE;
        }
        self.options = (self.options | set) & !unset;
        if self.options & RESTRICTED != 0 && self.options & (UTF | UCP) != 0 {
            return Err(Stop::Unsupported("`(?r)` with Unicode"));
        }
        Ok(())
    }

    /// `check_posix_syntax`: where `:]` is, for a class that starts at `at` with a colon.
    fn posix_end(&self, at: usize) -> Option<usize> {
        let close = *self.text.get(at)?;
        if !b":.=".map(u32::from).contains(&close) {
            return None;
        }
        let mut next = at + 1;
        while next + 2 <= self.text.len() {
            let (c, after) = (self.text[next], self.text[next + 1]);
            let bracket = u32::from(b']');
            if c == 0x5c && (after == bracket || after == 0x5c) {
                next += 1;
            } else if c == u32::from(b'[') && after == close || c == bracket {
                return None;
            } else if c == close && after == bracket {
                return Some(next);
            }
            next += 1;
        }
        None
    }

    fn class(&mut self, at: &mut usize) -> Result<(), Stop> {
        let wrong = |code| Err(Stop::Wrong(code));
        let end = self.text.len();
        // The start and the end of a word.
        for (text, behind) in [("[:<:]]", None), ("[:>:]]", Some(0))] {
            if self.has(*at, text) {
                let word = match self.options & UCP {
                    0 => Token::Letter(b'w'),
                    _ => Token::Property(Property::Word, false),
                };
                let look = Look {
                    negative: false,
                    atomic: true,
                    behind,
                };
                self.looks_behind |= behind.is_some();
                let open = Token::Open(Open::Look(look));
                for token in [Token::Letter(b'b'), open, word, Token::Close] {
                    self.push(token);
                }
                *at += 6;
                return Ok(());
            }
        }
        if let Some(after) = self.posix_end(*at) {
            let code = if self.is(*at, b':') { 12 } else { 13 };
            *at = after + 2;
            return wrong(code);
        }
        let skips = |c: u32| matches!(c, 9 | 0x20) && self.options & EXTENDED_MORE != 0;
        let next = |at: &mut usize| {
            let c = self.text.get(*at).copied();
            *at += usize::from(c.is_some());
            c.ok_or(Stop::Wrong(6))
        };
        let mut negated = false;
        let mut c = loop {
            let c = next(at)?;
            match c {
                0x5c if self.is(*at, b'E') => *at += 1,
                0x5c if self.has(*at, "Q\\E") => *at += 3,
                c if skips(c) => {}
                0x5e if !negated => negated = true,
                _ => break c,
            }
        };
        let mut items = Vec::new();
        let mut range = Range::No;
        let mut is_literal = false;
        // A bracket that comes first is an ordinary character.
        let mut is_first = true;
        loop {
            let first = std::mem::take(&mut is_first);
            let mut char = None;
            if is_literal {
                if c == 0x5c && self.is(*at, b'E') {
                    is_literal = false;
                    *at += 1;
                } else {
                    char = Some(c);
                }
            } else if first && c == u32::from(b']') {
                char = Some(c);
            } else if skips(c) {
            } else if c == u32::from(b'[')
                && end - *at >= 3
                && let Some(after) = self.posix_end(*at)
            {
                match range {
                    Range::Started => {
                        *at = after + 2;
                        return wrong(50);
                    }
                    Range::ForbiddenStarted(place) => {
                        *at = place;
                        return wrong(50);
                    }
                    _ => {}
                }
                if !self.is(*at, b':') {
                    *at = after + 2;
                    return wrong(13);
                }
                *at += 1;
                let negated = self.is(*at, b'^');
                let name = *at + usize::from(negated);
                *at = after + 2;
                let length = after - name;
                let class = POSIX
                    .iter()
                    .position(|posix| posix.len() == length && self.has(name, posix));
                let Some(class) = class else {
                    return wrong(30);
                };
                range = Range::Forbidden;
                items.push(self.posix(class, negated));
            } else if c == u32::from(b']') {
                if range == Range::Started {
                    items.push(Item::Range(0x2d, 0x2d));
                }
                self.push(Token::Class(items, negated));
                return Ok(());
            } else if c == 0x5c {
                let letter = match self.escape(at, true).map_err(Stop::Wrong)? {
                    Escape::Char(c) => {
                        char = Some(c);
                        None
                    }
                    Escape::Letter(b'b') => {
                        char = Some(8);
                        None
                    }
                    Escape::Letter(b'k') => {
                        char = Some(u32::from(b'k'));
                        None
                    }
                    Escape::Letter(b'Q') => {
                        is_literal = true;
                        None
                    }
                    Escape::Letter(b'E') => None,
                    Escape::Letter(letter) => Some(letter),
                    Escape::Group(_) => return wrong(7),
                };
                if let Some(letter) = letter {
                    let item = match letter {
                        b'N' => return wrong(71),
                        b'H' | b'h' | b'V' | b'v' => Item::Letter(letter),
                        b'd' | b'D' | b's' | b'S' | b'w' | b'W' => match self.in_unicode(letter) {
                            Some((property, negated)) => Item::Property(property, negated),
                            None => Item::Letter(letter),
                        },
                        b'p' | b'P' => {
                            let (property, negated) = self.property(at).map_err(Stop::Wrong)?;
                            Item::Property(property, negated != (letter == b'P'))
                        }
                        _ => return wrong(7),
                    };
                    match range {
                        Range::Started => return wrong(50),
                        Range::ForbiddenStarted(place) => {
                            *at = place;
                            return wrong(50);
                        }
                        _ => {}
                    }
                    range = Range::Forbidden;
                    items.push(item);
                }
            } else if c == 0x2d && range == Range::Ready {
                range = Range::Started;
            } else if c == 0x2d && range == Range::Forbidden {
                items.push(Item::Range(0x2d, 0x2d));
                range = Range::ForbiddenStarted(*at);
            } else {
                char = Some(c);
            }
            if let Some(c) = char {
                match (range, items.last_mut()) {
                    (Range::Started, Some(Item::Range(first, last))) => {
                        if *first > c {
                            return wrong(8);
                        }
                        *last = c;
                        range = Range::No;
                    }
                    (Range::ForbiddenStarted(place), _) => {
                        *at = place;
                        return wrong(50);
                    }
                    _ => {
                        items.push(Item::Range(c, c));
                        range = Range::Ready;
                    }
                }
            }
            c = next(at)?;
        }
    }

    /// A POSIX class, which is a property with `(*UCP)`.
    fn posix(&self, class: usize, negated: bool) -> Item {
        let name = POSIX[class];
        let options = self.options;
        let is_ascii = options & ASCII_POSIX != 0
            || options & ASCII_HEX != 0 && matches!(name, "digit" | "xdigit");
        if options & UCP == 0 || is_ascii {
            return Item::Posix(class, negated);
        }
        let property = match name {
            "alpha" => Property::General(unicode::LETTER),
            "lower" => Property::Category(unicode::LL),
            "upper" => Property::Category(unicode::LU),
            "alnum" => Property::Alnum,
            "blank" => return Item::Letter(if negated { b'H' } else { b'h' }),
            "cntrl" => Property::Category(unicode::CC),
            "digit" => Property::Category(unicode::ND),
            "graph" => Property::Graph,
            "print" => Property::Print,
            "punct" => Property::Punct,
            "space" => Property::Space,
            "word" => Property::Word,
            "xdigit" => Property::Hex,
            _ => return Item::Posix(class, negated),
        };
        Item::Property(property, negated)
    }
}

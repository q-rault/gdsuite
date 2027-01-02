//! How far each lookbehind goes back: `check_lookbehinds` and `get_branchlength` of
//! `pcre2_compile.c`.
use super::parse::{Mode, Name, Open, Parser, Token, UNLIMITED};
use std::collections::HashMap;

/// The longest and the shortest text that something matches.
type Lengths = (i64, i64);

pub struct Behinds<'a> {
    pattern: &'a Parser<'a>,
    /// For the token that starts each choice of a lookbehind, its longest text.
    pub longest: HashMap<usize, usize>,
    /// For the token that opens one, the shortest text of all, when they aren't equal.
    pub shortest: HashMap<usize, usize>,
    /// The groups measured so far.
    groups: HashMap<u32, Lengths>,
    steps: u32,
    /// Where the error is, once it is known.
    pub wrong: Option<usize>,
}

/// The first group with this name.
pub fn named(pattern: &Parser, (start, length): Name) -> Option<u32> {
    let name = &pattern.text[start..start + length];
    let found = pattern.names.iter().find(|named| named.name == name);
    found.map(|named| named.group)
}

impl<'a> Behinds<'a> {
    pub fn new(pattern: &'a Parser<'a>) -> Self {
        Self {
            pattern,
            longest: HashMap::new(),
            shortest: HashMap::new(),
            groups: HashMap::new(),
            steps: 0,
            wrong: None,
        }
    }
    fn token(&self, at: usize) -> Option<&'a Token> {
        self.pattern.tokens.get(at).map(|(token, _)| token)
    }

    /// Measures every lookbehind from `at` to where the group closes, which it returns.
    pub fn check(&mut self, mut at: usize, calls: &[usize]) -> Result<usize, u32> {
        self.wrong = None;
        let mut depth = 0;
        while let Some(token) = self.token(at) {
            match token {
                Token::Open(Open::Look(look)) if look.behind.is_some() => {
                    at = self.behind(at, calls)?;
                }
                Token::Open(_) => depth += 1,
                Token::Close if depth == 0 => return Ok(at),
                Token::Close => depth -= 1,
                _ => {}
            }
            at += 1;
        }
        Ok(at)
    }

    /// The lookbehind that opens at `at`. Where it closes.
    fn behind(&mut self, at: usize, calls: &[usize]) -> Result<usize, u32> {
        let Some(Token::Open(Open::Look(look))) = self.token(at) else {
            return Ok(at);
        };
        let (mut start, mut longest, mut shortest) = (at, 0, i64::MAX);
        let mut varies = false;
        loop {
            let mut end = start + 1;
            let (most, least) = self.branch(&mut end, calls).inspect_err(|_| {
                self.wrong = self.wrong.or(look.behind);
            })?;
            varies |= most != least;
            longest = longest.max(most);
            shortest = shortest.min(least);
            self.longest.insert(start, most as usize);
            start = end;
            if !matches!(self.token(end), Some(Token::Or)) {
                break;
            }
        }
        if varies {
            self.shortest.insert(at, shortest as usize);
            if longest > 255 {
                self.wrong = look.behind;
                return Err(100);
            }
        }
        Ok(start)
    }

    /// Goes to where the group around `at` closes, or also to its next choice.
    fn skip(&self, mut at: usize, to_choice: bool) -> usize {
        let mut depth = 0;
        while let Some(token) = self.token(at) {
            match token {
                Token::Open(_) => depth += 1,
                Token::Or if depth == 0 && to_choice => break,
                Token::Close if depth == 0 => break,
                Token::Close => depth -= 1,
                _ => {}
            }
            at += 1;
        }
        at
    }

    /// A group from its first choice, which `at` leaves for where it closes.
    fn group(
        &mut self,
        at: &mut usize,
        group: Option<u32>,
        calls: &[usize],
    ) -> Result<Lengths, u32> {
        let group = group.filter(|_| !self.pattern.shares);
        if let Some(known) = group.and_then(|group| self.groups.get(&group)) {
            let known = *known;
            *at = self.skip(*at, false);
            return Ok(known);
        }
        let (mut longest, mut shortest) = (-1, i64::MAX);
        loop {
            let (most, least) = self.branch(at, calls)?;
            longest = longest.max(most);
            shortest = shortest.min(least);
            if !matches!(self.token(*at), Some(Token::Or)) {
                break;
            }
            *at += 1;
        }
        if let Some(group) = group {
            self.groups.insert(group, (longest, shortest));
        }
        Ok((longest, shortest))
    }

    /// One choice from `at`, which goes to where it ends.
    fn branch(&mut self, at: &mut usize, calls: &[usize]) -> Result<Lengths, u32> {
        const NOT_LIMITED: u32 = 25;
        const TOO_LONG: u32 = 87;
        let (mut most, mut least) = (0, 0);
        let mut last = (0, 0);
        self.steps += 1;
        if self.steps > 2001 {
            return Err(35);
        }
        while let Some(token) = self.token(*at) {
            let item = match token {
                Token::Close | Token::Or => break,
                // PCRE2 puts one that is repeated in a group.
                Token::Verb(super::parse::Verb::Accept)
                    if matches!(self.token(*at + 1), Some(Token::Repeat(..))) =>
                {
                    (0, 0)
                }
                Token::Verb(super::parse::Verb::Accept | super::parse::Verb::Fail) => {
                    *at = self.skip(*at, true);
                    break;
                }
                Token::Verb(_) | Token::Start | Token::End => (0, 0),
                Token::Char(_) | Token::Dot | Token::Class(..) | Token::Property(..) => (1, 1),
                Token::Letter(b'X') => return Err(NOT_LIMITED),
                Token::Letter(b'R') => (2, 1),
                Token::Letter(b'A' | b'G' | b'K' | b'B' | b'b' | b'Z' | b'z') => (0, 0),
                Token::Letter(_) => (1, 1),
                Token::Open(Open::Look(look)) => {
                    match look.behind {
                        Some(_) => *at = self.behind(*at, calls)?,
                        None => {
                            *at = self.check(*at + 1, calls)?;
                            // Repeating it changes nothing.
                            let repeats = matches!(self.token(*at + 1), Some(Token::Repeat(..)));
                            *at += usize::from(repeats);
                        }
                    }
                    (0, 0)
                }
                Token::Open(Open::Define(_)) => {
                    *at = self.skip(*at + 1, false);
                    (0, 0)
                }
                Token::Open(open) => {
                    *at += 1;
                    let group = match open {
                        Open::Capture(group) => Some(*group),
                        _ => None,
                    };
                    self.group(at, group, calls)?
                }
                Token::SameName(name) | Token::CallName(name) => {
                    let Some(group) = named(self.pattern, *name) else {
                        self.wrong = Some(name.0);
                        return Err(15);
                    };
                    let text = &self.pattern.text[name.0..name.0 + name.1];
                    let same = self.pattern.names.iter().filter(|n| n.name == text);
                    let is_unique = same.count() == 1 && !self.pattern.shares;
                    if matches!(token, Token::SameName(_)) && !is_unique {
                        return Err(NOT_LIMITED);
                    }
                    self.elsewhere(*at, group, name.0, calls)?
                }
                Token::Same(..) if self.pattern.shares => return Err(NOT_LIMITED),
                Token::Same(group, offset) | Token::Call(group, offset) => {
                    self.elsewhere(*at, *group, *offset, calls)?
                }
                Token::Repeat(_, UNLIMITED, _) => return Err(NOT_LIMITED),
                Token::Repeat(min, max, Mode::Greedy | Mode::Lazy | Mode::Possessive) => {
                    let (min, max) = (i64::from(*min), i64::from(*max));
                    let mut item = (0, 0);
                    match min {
                        0 => least -= last.1,
                        _ => item.1 = (min - 1) * last.1,
                    }
                    match max {
                        0 => most -= last.0,
                        _ => item.0 = (max - 1) * last.0,
                    }
                    item
                }
            };
            most += item.0;
            if most > 65535 {
                return Err(TOO_LONG);
            }
            least += item.1;
            last = item;
            *at += 1;
        }
        Ok((most, least))
    }

    /// What a reference to a group matches.
    fn elsewhere(
        &mut self,
        at: usize,
        group: u32,
        offset: usize,
        calls: &[usize],
    ) -> Result<Lengths, u32> {
        if group > self.pattern.groups {
            self.wrong = Some(offset);
            return Err(15);
        }
        let opens = |(token, _): &(Token, u32)| matches!(token, Token::Open(Open::Capture(n)) if *n == group);
        let start = self.pattern.tokens.iter().position(opens);
        let Some(start) = start.filter(|_| group > 0) else {
            return Err(25);
        };
        let end = self.skip(start + 1, false);
        if start < at && at < end || calls.contains(&start) {
            return Err(25);
        }
        let calls = [calls, &[start]].concat();
        self.group(&mut (start + 1), Some(group), &calls)
    }
}

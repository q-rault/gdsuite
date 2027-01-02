//! Regular expressions as Godot has them: those of PCRE2, whose code this follows. It is
//! under its own [licence](LICENCE-PCRE2.md). What it doesn't do stops with a clear error.
mod compile;
mod escape;
mod lengths;
mod matcher;
mod parse;
mod unicode;

pub use matcher::UNSET;
use matcher::{Failure, Search};
use std::{collections::HashMap, sync::LazyLock};

/// Why a pattern isn't compiled.
enum Stop {
    /// The error of PCRE2 with this number.
    Wrong(u32),
    Unsupported(&'static str),
}

/// What ends a line, which the start of a pattern can change.
#[derive(Clone, Copy, PartialEq)]
enum Newline {
    Feed,
    Return,
    Both,
    Any,
    /// A carriage return, a line feed, or both.
    Each,
    Nul,
}
impl Newline {
    /// The length of the end of line at a position.
    fn at(self, text: &[u32], at: usize, end: usize) -> Option<usize> {
        let c = *text[..end].get(at)?;
        let is_pair = c == 13 && at + 1 < end && text[at + 1] == 10;
        let is = match self {
            Self::Feed => c == 10,
            Self::Return => return (c == 13).then_some(1),
            Self::Both => is_pair,
            Self::Any => unicode::is_vertical(c),
            Self::Each => matches!(c, 10 | 13),
            Self::Nul => c == 0,
        };
        is.then_some(1 + usize::from(is_pair))
    }
    /// Whether one ends at a position after the first.
    fn before(self, text: &[u32], at: usize) -> bool {
        let c = text[at - 1];
        match self {
            Self::Feed => c == 10,
            Self::Return => c == 13,
            Self::Both => at >= 2 && text[at - 2..at] == [13, 10],
            Self::Any => unicode::is_vertical(c),
            Self::Each => matches!(c, 10 | 13),
            Self::Nul => c == 0,
        }
    }
    /// Whether a carriage return and a line feed are one end.
    fn has_pairs(self) -> bool {
        matches!(self, Self::Both | Self::Any | Self::Each)
    }
}

/// The message of an error of compilation.
fn message(code: u32) -> &'static str {
    let line = include_str!("errors.txt").lines().nth(code as usize);
    line.unwrap_or_default()
}
/// The message of an error of a search or a replacement.
fn failure(code: u32) -> &'static str {
    match code {
        33 => "bad offset value",
        35 => "invalid replacement string",
        49 => "unknown substring",
        52 => "nested recursion at the same subject position",
        58 => "expected closing curly bracket in replacement string",
        60 => "match with end before start or start moved backwards is not supported",
        75 => "disallowed use of \\K in lookaround",
        _ => "no error",
    }
}

pub struct Regex {
    program: compile::Program,
    newline: Newline,
    not_empty: (bool, bool),
    /// Every name and its group, in the order of PCRE2's table.
    pub names: Vec<(String, usize)>,
    unicode: bool,
}

/// Why a pattern, a search or a replacement doesn't go on.
#[derive(Debug)]
pub enum Error {
    /// What PCRE2 says, and for a pattern, where.
    Pcre(&'static str, usize),
    Unsupported(&'static str),
}
impl From<Failure> for Error {
    fn from(why: Failure) -> Self {
        match why {
            Failure::Wrong(code) => Self::Pcre(failure(code), 0),
            Failure::Unsupported(what) => Self::Unsupported(what),
        }
    }
}

pub type Groups = Vec<(usize, usize)>;

impl Regex {
    pub fn new(text: &[u32]) -> Result<Self, Error> {
        static STARTS: LazyLock<HashMap<&str, Start>> = LazyLock::new(|| {
            HashMap::from([
                ("UTF)", Start::Option(parse::UTF)),
                ("UTF32)", Start::Option(parse::UTF)),
                ("UCP)", Start::Option(parse::UCP)),
                ("NOTEMPTY)", Start::NotEmpty(false)),
                ("NOTEMPTY_ATSTART)", Start::NotEmpty(true)),
                // These only make PCRE2 slower.
                ("NO_AUTO_POSSESS)", Start::Option(0)),
                ("NO_DOTSTAR_ANCHOR)", Start::Option(0)),
                ("NO_JIT)", Start::Option(0)),
                ("NO_START_OPT)", Start::Option(0)),
                ("CASELESS_RESTRICT)", Start::Unsupported),
                ("TURKISH_CASING)", Start::Unsupported),
                ("LIMIT_HEAP=", Start::Unsupported),
                ("LIMIT_MATCH=", Start::Unsupported),
                ("LIMIT_DEPTH=", Start::Unsupported),
                ("LIMIT_RECURSION=", Start::Unsupported),
                ("CR)", Start::Newline(Newline::Return)),
                ("LF)", Start::Newline(Newline::Feed)),
                ("CRLF)", Start::Newline(Newline::Both)),
                ("ANY)", Start::Newline(Newline::Any)),
                ("NUL)", Start::Newline(Newline::Nul)),
                ("ANYCRLF)", Start::Newline(Newline::Each)),
                ("BSR_ANYCRLF)", Start::AnyNewline(false)),
                ("BSR_UNICODE)", Start::AnyNewline(true)),
            ])
        });
        let (mut options, mut newline, mut any_newline) = (0, Newline::Feed, true);
        let mut not_empty = (false, false);
        let mut at = 0;
        let starts_with = |at: usize, name: &str| {
            let rest = text.get(at..).unwrap_or_default();
            rest.len() >= name.len() && name.bytes().zip(rest).all(|(a, b)| u32::from(a) == *b)
        };
        while starts_with(at, "(*") {
            let Some((name, start)) = STARTS.iter().find(|(name, _)| starts_with(at + 2, name))
            else {
                break;
            };
            at += 2 + name.len();
            match start {
                Start::Option(option) => options |= option,
                Start::NotEmpty(true) => not_empty.1 = true,
                Start::NotEmpty(false) => not_empty.0 = true,
                Start::Newline(new) => newline = *new,
                Start::AnyNewline(any) => any_newline = *any,
                Start::Unsupported => {
                    return Err(Error::Unsupported("this option at the start of a pattern"));
                }
            }
        }
        let mut parser = parse::Parser::new(text, options, newline);
        let stopped = |(stop, offset)| match stop {
            Stop::Wrong(code) => Error::Pcre(message(code), offset),
            Stop::Unsupported(what) => Error::Unsupported(what),
        };
        let parsed = parser.parse(&mut at);
        parsed.map_err(|stop| stopped((stop, at)))?;
        let program = compile::compile(&parser, newline, any_newline).map_err(stopped)?;
        // PCRE2 compares the bytes of each name.
        let mut names = std::mem::take(&mut parser.names);
        let bytes = |c: &u32| c.to_le_bytes();
        names.sort_by(|a, b| {
            let (a, b) = (a.name.iter().flat_map(bytes), b.name.iter().flat_map(bytes));
            a.cmp(b)
        });
        // Those with the same name follow each other, from where the first one goes.
        let names = names.into_iter().map(|named| {
            let name = named.name.iter().filter_map(|c| char::from_u32(*c));
            (name.collect(), named.group as usize)
        });
        Ok(Self {
            program,
            newline,
            not_empty,
            names: names.collect(),
            unicode: options & parse::UTF != 0,
        })
    }

    pub fn group_count(&self) -> usize {
        self.program.starts.len() - 1
    }

    /// The groups of the first match from a position, in the text before `end`.
    pub fn search(&self, text: &[u32], from: usize, end: usize) -> Result<Option<Groups>, Error> {
        Ok(self.find(text, from, end, false)?)
    }
    fn find(
        &self,
        text: &[u32],
        from: usize,
        end: usize,
        not_empty: bool,
    ) -> Result<Option<Groups>, Failure> {
        let (never, at_start) = self.not_empty;
        let search = Search {
            program: &self.program,
            newline: self.newline,
            text,
            end,
            from,
            not_empty: (never, at_start || not_empty),
        };
        search.run()
    }

    /// `pcre2_substitute`, up to `end`. `lenient` takes a group that doesn't exist as empty.
    pub fn replace(
        &self,
        text: &[u32],
        by: &[u32],
        all: bool,
        from: usize,
        end: usize,
        lenient: bool,
    ) -> Result<Vec<u32>, Error> {
        if from > end {
            return Err(Failure::Wrong(33).into());
        }
        let mut out = text[..from].to_vec();
        let (mut at, mut not_empty) = (from, false);
        while let Some(groups) = self.find(text, at, end, not_empty)? {
            let (start, stop) = groups[0];
            if stop < start || start < at {
                return Err(Failure::Wrong(60).into());
            }
            out.extend(&text[at..start]);
            self.expand(&mut out, text, by, &groups, end, lenient)?;
            at = stop;
            not_empty = start == stop;
            if !all || not_empty && at >= end {
                break;
            }
        }
        out.extend(&text[at..end]);
        Ok(out)
    }

    /// The replacement of one match.
    fn expand(
        &self,
        out: &mut Vec<u32>,
        text: &[u32],
        by: &[u32],
        groups: &Groups,
        end: usize,
        lenient: bool,
    ) -> Result<(), Failure> {
        const BAD: Failure = Failure::Wrong(35);
        const UNKNOWN: Failure = Failure::Wrong(49);
        let is = |at: usize, c: u8| by.get(at) == Some(&u32::from(c));
        let digit = |at: usize| by.get(at).and_then(|c| char::from_u32(*c)?.to_digit(10));
        let mut at = 0;
        while let Some(&c) = by.get(at) {
            at += 1;
            if c != u32::from(b'$') {
                out.push(c);
                continue;
            }
            let Some(next) = by.get(at) else {
                return Err(BAD);
            };
            let whole = groups[0];
            let simple = match u8::try_from(*next).unwrap_or(0) {
                b'$' => {
                    out.push(*next);
                    at += 1;
                    continue;
                }
                b'&' => Some(whole),
                b'`' => Some((0, whole.0)),
                b'\'' => Some((whole.1, end)),
                b'_' => Some((0, end)),
                b'+' if !is(at + 1, b'{') => {
                    if groups.len() == 1 && !lenient {
                        return Err(UNKNOWN);
                    }
                    let set = groups[1..].iter().rev().find(|group| group.0 != UNSET);
                    Some(set.copied().unwrap_or((0, 0)))
                }
                _ => None,
            };
            if let Some((start, stop)) = simple {
                at += 1;
                out.extend(&text[start..stop.max(start)]);
                continue;
            }
            let close = match () {
                () if is(at, b'{') => Some(b'}'),
                () if is(at, b'<') => Some(b'>'),
                () => None,
            };
            at += usize::from(close.is_some());
            let is_mark = close != Some(b'>') && is(at, b'*');
            at += usize::from(is_mark);
            if at >= by.len() {
                return Err(BAD);
            }
            let mut group = None;
            let mut name = "";
            let start = at;
            let word: String;
            if !is_mark
                && close != Some(b'>')
                && let Some(first) = digit(at)
            {
                let mut n = first as usize;
                at += 1;
                while let Some(next) = digit(at) {
                    n = n * 10 + next as usize;
                    at += 1;
                    if n >= groups.len() {
                        if !lenient {
                            return Err(UNKNOWN);
                        }
                        while digit(at).is_some() {
                            at += 1;
                        }
                    }
                }
                group = Some(n);
            } else {
                while by.get(at).is_some_and(|c| self.names_have(*c)) {
                    at += 1;
                }
                if at == start || at - start > 128 {
                    return Err(BAD);
                }
                word = by[start..at]
                    .iter()
                    .filter_map(|c| char::from_u32(*c))
                    .collect();
                name = &word;
            }
            if let Some(close) = close {
                if !is(at, close) {
                    return Err(if close == b'}' {
                        Failure::Wrong(58)
                    } else {
                        BAD
                    });
                }
                at += 1;
            }
            if is_mark {
                // No verb gives a name.
                if name != "MARK" {
                    return Err(BAD);
                }
                continue;
            }
            let group = group.or_else(|| {
                let mut same = self.names.iter().filter(|(other, _)| other == name);
                let first = same.clone().next();
                let set = same.find(|(_, group)| groups[*group].0 != UNSET);
                set.or(first).map(|(_, group)| *group)
            });
            match group.and_then(|group| groups.get(group)) {
                None if !lenient => return Err(UNKNOWN),
                None | Some((UNSET, _)) => {}
                Some((start, stop)) => out.extend(&text[*start..*stop.max(start)]),
            }
        }
        Ok(())
    }

    /// Whether a name in a replacement can have this character.
    fn names_have(&self, c: u32) -> bool {
        if !self.unicode {
            return escape::is_word(c);
        }
        let record = unicode::record(c);
        record.is_letter() || record.category == unicode::ND || c == u32::from(b'_')
    }
}

/// What can come before a pattern.
enum Start {
    Option(u32),
    NotEmpty(bool),
    Newline(Newline),
    AnyNewline(bool),
    Unsupported,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(text: &str) -> Vec<u32> {
        text.chars().map(u32::from).collect()
    }
    fn first(pattern: &str, text: &str) -> Result<Option<Groups>, Error> {
        let text = codes(text);
        Regex::new(&codes(pattern))?.search(&text, 0, text.len())
    }

    #[test]
    fn what_it_does_not_know_stops() {
        for pattern in [
            "(?[[a-z]-[b]])",
            "(*sr:a)",
            "a(*THEN)b",
            "(*MARK:x)a",
            "(a)(?1(1))",
            "(?-J)a",
            "(*TURKISH_CASING)a",
            "(*LIMIT_MATCH=5)a",
            "(*COMMIT)b",
        ] {
            let found = first(pattern, "ab");
            assert!(matches!(found, Err(Error::Unsupported(_))), "{pattern}");
        }
    }

    #[test]
    fn a_missing_character_ends_a_long_search() {
        let text = "a".repeat(40);
        assert!(first("(a+)+b", &text).unwrap().is_none());
        assert!(first("(a+)+(?:c|d)", &text).is_err());
    }

    #[test]
    fn long_texts_need_no_deep_recursion() {
        let text = "ab".repeat(100_000);
        let found = first("(?:(a)|b)*$", &text).unwrap().unwrap();
        assert_eq!(found[0], (0, 200_000));
    }
}

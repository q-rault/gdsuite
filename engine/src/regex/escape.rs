//! What follows a backslash, the counts of a repetition and the names: the functions of
//! `pcre2_compile.c` that its parser calls. Each leaves `at` where PCRE2 does, since an
//! error is told with its offset.
use super::{
    parse::{Parser, UNLIMITED, UTF},
    unicode::{self, Property},
};

const MAX_GROUP: u32 = 65535;

/// What a backslash makes.
pub enum Escape {
    Char(u32),
    /// A letter with a meaning of its own.
    Letter(u8),
    /// A reference to a group.
    Group(u32),
}

fn digit(c: u32) -> Option<u32> {
    char::from_u32(c)?.to_digit(10)
}
fn hex(c: u32) -> Option<u32> {
    char::from_u32(c)?.to_digit(16)
}
fn octal(c: u32) -> Option<u32> {
    char::from_u32(c)?.to_digit(8)
}
/// `ctype_word`: PCRE2 was built with the characters of the C locale.
pub fn is_word(c: u32) -> bool {
    c == u32::from(b'_') || char::from_u32(c).is_some_and(|c| c.is_ascii_alphanumeric())
}

impl Parser<'_> {
    pub fn is(&self, at: usize, c: u8) -> bool {
        self.text.get(at) == Some(&u32::from(c))
    }
    pub fn is_digit(&self, at: usize) -> bool {
        self.text.get(at).is_some_and(|c| digit(*c).is_some())
    }
    pub fn has(&self, at: usize, text: &str) -> bool {
        let rest = self.text.get(at..).unwrap_or_default();
        rest.len() >= text.len() && text.bytes().zip(rest).all(|(a, b)| u32::from(a) == *b)
    }
    /// The number of digits read at `at`, which moves after them.
    fn digits(&self, at: &mut usize, read: fn(u32) -> Option<u32>) -> bool {
        let start = *at;
        while self.text.get(*at).is_some_and(|c| read(*c).is_some()) {
            *at += 1;
        }
        *at > start
    }
    fn blanks(&self, at: &mut usize) {
        while self.is(*at, b' ') || self.is(*at, b'\t') {
            *at += 1;
        }
    }

    /// `read_number`: nothing when there is none. `sign` is the number of groups so far
    /// when a sign makes the number relative.
    pub fn number(
        &self,
        at: &mut usize,
        sign: Option<u32>,
        mut max: u32,
        too_big: u32,
    ) -> Result<Option<u32>, u32> {
        let start = *at;
        let mut way = 0;
        if let Some(groups) = sign {
            if self.is(*at, b'+') {
                way = 1;
                max -= groups;
                *at += 1;
            } else if self.is(*at, b'-') {
                way = -1;
                *at += 1;
            }
        }
        if !self.is_digit(*at) {
            *at = start;
            return Ok(None);
        }
        let mut n = 0;
        while let Some(value) = self.text.get(*at).and_then(|c| digit(*c)) {
            n = n * 10 + value;
            *at += 1;
            if n > max {
                self.digits(at, digit);
                return Err(too_big);
            }
        }
        match (sign, way) {
            (Some(_), 1 | -1) if n == 0 => Err(26),
            (Some(groups), 1) => Ok(Some(n + groups)),
            (Some(groups), -1) if n > groups => Err(15),
            (Some(groups), -1) => Ok(Some(groups + 1 - n)),
            _ => Ok(Some(n)),
        }
    }

    /// `read_repeat_counts`, after the brace: nothing when it isn't a repetition.
    pub fn counts(&self, at: &mut usize) -> Result<Option<(u32, u32)>, u32> {
        let mut end = *at;
        self.blanks(&mut end);
        let least = self.digits(&mut end, digit);
        self.blanks(&mut end);
        if self.is(end, b'}') {
            if !least {
                return Ok(None);
            }
        } else {
            if !self.is(end, b',') {
                return Ok(None);
            }
            end += 1;
            self.blanks(&mut end);
            let most = self.digits(&mut end, digit);
            self.blanks(&mut end);
            if !(least || most) || !self.is(end, b'}') {
                return Ok(None);
            }
        }
        self.blanks(at);
        let min = self.number(at, None, 65535, 5)?;
        self.blanks(at);
        let max = if self.is(*at, b'}') {
            min.unwrap_or(0)
        } else {
            *at += 1;
            self.blanks(at);
            self.number(at, None, 65535, 5)?.unwrap_or(UNLIMITED)
        };
        let min = min.unwrap_or(0);
        if max < min {
            return Err(4);
        }
        self.blanks(at);
        *at += 1;
        Ok(Some((min, max)))
    }

    /// `check_escape`, after the backslash.
    pub fn escape(&self, at: &mut usize, in_class: bool) -> Result<Escape, u32> {
        let Some(&c) = self.text.get(*at) else {
            return Err(1);
        };
        *at += 1;
        let utf = self.options & UTF != 0;
        let Some(letter) = u8::try_from(c).ok().filter(|c| (b'0'..=b'z').contains(c)) else {
            return Ok(Escape::Char(c));
        };
        let plain = |c: u8| Ok(Escape::Char(c.into()));
        match letter {
            b'a' => plain(7),
            b'e' => plain(27),
            b'f' => plain(12),
            b'n' => plain(10),
            b'r' => plain(13),
            b't' => plain(9),
            b'N' if self.is(*at, b'{') => {
                let mut name = *at + 1;
                self.blanks(&mut name);
                if self.is(name, b'U') && self.is(name + 1, b'+') {
                    *at = name + 2;
                    if utf {
                        return self.code_point(at, hex, 4).map(Escape::Char);
                    }
                    self.digits(at, hex);
                    self.blanks(at);
                    *at += usize::from(self.is(*at, b'}'));
                    return Err(93);
                }
                if in_class || self.counts(&mut name)?.is_none() {
                    *at += 1;
                    return Err(37);
                }
                Ok(Escape::Letter(letter))
            }
            b'A' | b'B' | b'C' | b'D' | b'E' | b'G' | b'H' | b'K' | b'N' | b'P' | b'Q' | b'R'
            | b'S' | b'V' | b'W' | b'X' | b'Z' | b'b' | b'd' | b'h' | b'k' | b'p' | b's' | b'v'
            | b'w' | b'z' => Ok(Escape::Letter(letter)),
            b'F' | b'l' | b'L' | b'u' | b'U' => Err(37),
            b'g' if in_class => plain(letter),
            b'g' => self.group(at),
            b'1'..=b'9' if !in_class => {
                let after = *at;
                *at -= 1;
                let group = self.number(at, None, MAX_GROUP, 61).ok().flatten();
                let is_group = group.is_some_and(|n| n < 10 || n <= self.groups);
                if is_group || letter >= b'8' {
                    return group.map(Escape::Group).ok_or(61);
                }
                *at = after;
                Ok(Escape::Char(self.octal(at, letter)))
            }
            b'0'..=b'7' => Ok(Escape::Char(self.octal(at, letter))),
            b'8' | b'9' => plain(letter),
            b'o' => {
                if !self.is(*at, b'{') {
                    return Err(55);
                }
                *at += 1;
                self.blanks(at);
                self.code_point(at, octal, 3).map(Escape::Char)
            }
            b'x' if self.is(*at, b'{') => {
                *at += 1;
                self.blanks(at);
                self.code_point(at, hex, 4).map(Escape::Char)
            }
            b'x' => {
                let next = |at: usize| self.text.get(at).and_then(|c| hex(*c));
                let Some(first) = next(*at) else {
                    return Err(78);
                };
                *at += 1;
                let Some(second) = next(*at) else {
                    return Ok(Escape::Char(first));
                };
                *at += 1;
                Ok(Escape::Char(first << 4 | second))
            }
            b'c' => {
                let Some(&c) = self.text.get(*at) else {
                    return Err(2);
                };
                *at += 1;
                match u8::try_from(c) {
                    Ok(c @ 32..=126) => plain(c.to_ascii_uppercase() ^ 0x40),
                    _ => Err(68),
                }
            }
            c if c.is_ascii_alphanumeric() => Err(3),
            c => plain(c),
        }
    }

    /// Up to two more digits after the first one.
    fn octal(&self, at: &mut usize, first: u8) -> u32 {
        let mut c = u32::from(first - b'0');
        for _ in 0..2 {
            let Some(next) = self.text.get(*at).and_then(|c| octal(*c)) else {
                break;
            };
            c = c * 8 + next;
            *at += 1;
        }
        c
    }

    /// The digits of `\x{}`, `\o{}` and `\N{U+}`, `bits` being what each one gives.
    fn code_point(
        &self,
        at: &mut usize,
        read: fn(u32) -> Option<u32>,
        bits: u32,
    ) -> Result<u32, u32> {
        if *at >= self.text.len() || self.is(*at, b'}') {
            return Err(78);
        }
        let most = if self.options & UTF == 0 {
            u32::MAX
        } else {
            0x10ffff
        };
        let mut c = 0_u64;
        while let Some(value) = self.text.get(*at).and_then(|c| read(*c)) {
            *at += 1;
            c = c << bits | u64::from(value);
            if c > u64::from(most) {
                self.blanks(at);
                self.digits(at, read);
                return Err(34);
            }
        }
        let c = c as u32;
        self.blanks(at);
        if self.options & UTF != 0 && (0xd800..=0xdfff).contains(&c) {
            return Err(73);
        }
        if self.is(*at, b'}') {
            *at += 1;
            return Ok(c);
        }
        *at = (*at + 1).min(self.text.len());
        Err(if bits == 3 { 64 } else { 67 })
    }

    /// `\g` with a number. Another name is left to the parser.
    fn group(&self, at: &mut usize) -> Result<Escape, u32> {
        if *at >= self.text.len() {
            return Err(57);
        }
        if self.is(*at, b'<') || self.is(*at, b'\'') {
            return Ok(Escape::Letter(b'g'));
        }
        let groups = Some(self.groups);
        let group = if self.is(*at, b'{') {
            let mut number = *at + 1;
            self.blanks(&mut number);
            let Some(group) = self.number(&mut number, groups, MAX_GROUP, 61)? else {
                return Ok(Escape::Letter(b'k'));
            };
            self.blanks(&mut number);
            if !self.is(number, b'}') {
                *at = number;
                return Err(119);
            }
            *at = number + 1;
            group
        } else {
            self.number(at, groups, MAX_GROUP, 61)?.ok_or(57_u32)?
        };
        if group == 0 {
            return Err(15);
        }
        Ok(Escape::Group(group))
    }

    /// `get_ucp`, after `\p` or `\P`: the property, and whether `^` negates it.
    pub fn property(&self, at: &mut usize) -> Result<(Property, bool), u32> {
        let next = |at: &mut usize| {
            let c = self.text.get(*at).copied();
            *at += usize::from(c.is_some());
            c.ok_or(46_u32)
        };
        let mut negated = false;
        let mut name = String::new();
        let mut split = None;
        match next(at)? {
            0x7b => loop {
                let c = next(at)?;
                match u8::try_from(c).map_err(|_| 46_u32)? {
                    b'_' | b'-' | b' ' | 9..=13 => continue,
                    b'^' if name.is_empty() && !negated => negated = true,
                    b'}' => break,
                    c @ b'&'..=b'z' if name.len() < 48 => {
                        if matches!(c, b':' | b'=') && split.is_none() {
                            split = Some(name.len());
                        }
                        name.push(c.to_ascii_lowercase().into());
                    }
                    _ => return Err(46),
                }
            },
            c => match u8::try_from(c) {
                Ok(c) if c.is_ascii_alphabetic() => name.push(c.to_ascii_lowercase().into()),
                _ => return Err(46),
            },
        }
        let found = match split.map(|at| (&name[..at], &name[at + 1..])) {
            None => unicode::property(&name),
            Some(("bidiclass" | "bc", value)) => unicode::property(&format!("bidi{value}")),
            Some(("script" | "sc", value)) => match unicode::property(value) {
                Some(Property::Script(n) | Property::Extended(n)) => Some(Property::Script(n)),
                _ => None,
            },
            Some(("scriptextensions" | "scx", value)) => match unicode::property(value) {
                Some(Property::Script(n) | Property::Extended(n)) => Some(Property::Extended(n)),
                _ => None,
            },
            _ => None,
        };
        found.map(|found| (found, negated)).ok_or(47)
    }

    /// `read_name`: where the name starts and its length. `at` is before the character that
    /// comes before the name, and `end` is what must follow it.
    pub fn name(&self, at: &mut usize, end: Option<u8>) -> Result<(usize, usize), u32> {
        let is_group = !self.is(*at, b'*');
        let braced = end == Some(b'}');
        *at += 1;
        if braced {
            self.blanks(at);
        }
        let Some(&first) = self.text.get(*at) else {
            return Err(if is_group { 62 } else { 60 });
        };
        let start = *at;
        let unicode = is_group && self.options & UTF != 0;
        let is_number = match unicode {
            true => unicode::record(first).category == unicode::ND,
            false => is_group && digit(first).is_some(),
        };
        if is_number {
            *at += 1;
            return Err(44);
        }
        let belongs = |c: u32| match unicode {
            true => {
                let record = unicode::record(c);
                record.category == unicode::ND || record.is_letter() || c == u32::from(b'_')
            }
            false => is_word(c),
        };
        while self.text.get(*at).is_some_and(|c| belongs(*c)) {
            *at += 1;
        }
        let length = *at - start;
        if length > 128 {
            return Err(48);
        }
        if is_group {
            if length == 0 {
                return Err(62);
            }
            if braced {
                self.blanks(at);
            }
            if let Some(end) = end {
                if !self.is(*at, end) {
                    return Err(42);
                }
                *at += 1;
            }
        }
        Ok((start, length))
    }
}

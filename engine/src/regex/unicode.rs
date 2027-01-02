//! What PCRE2 knows of each character, from the tables of Godot's copy.
use std::{collections::HashMap, sync::LazyLock};

/// What some characters have in common.
#[derive(Clone, Copy)]
pub struct Record {
    script: u32,
    /// Its particular category, such as `Lu`, in the order of [`GENERAL`].
    pub category: u32,
    /// How it takes part in an extended grapheme cluster.
    grapheme: u32,
    cases: usize,
    other: i64,
    scripts: usize,
    direction: u32,
    flags: usize,
}

#[derive(Default)]
struct Tables {
    names: HashMap<&'static str, (u32, u32)>,
    cases: Vec<u32>,
    scripts: Vec<u32>,
    flags: Vec<u32>,
    records: Vec<Record>,
    /// The first character of each run, and its record.
    runs: Vec<(u32, u32)>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let number = |s: &str| i64::from_str_radix(s, 16).unwrap_or_default();
    let mut tables = Tables::default();
    // Written by conformance/unicode.py.
    for line in include_str!("unicode.txt").lines() {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut items = rest.split(' ');
        let words = || rest.split(' ').map(|n| number(n) as u32).collect();
        match kind {
            "name" => {
                let name = items.next().unwrap_or_default();
                let mut next = || items.next().map_or(0, number) as u32;
                tables.names.insert(name, (next(), next()));
            }
            "cases" => tables.cases = words(),
            "scripts" => tables.scripts = words(),
            "flags" => tables.flags = words(),
            "record" => {
                let mut next = || items.next().map_or(0, number);
                let (script, category, grapheme) = (next() as u32, next() as u32, next() as u32);
                let (cases, other, both) = (next() as usize, next(), next());
                tables.records.push(Record {
                    script,
                    category,
                    grapheme,
                    cases,
                    other,
                    scripts: (both & 0x3ff) as usize,
                    direction: (both >> 11) as u32,
                    flags: (next() & 0xfff) as usize,
                });
            }
            _ => {
                let runs = items.filter_map(|item| item.split_once(':'));
                tables.runs = runs
                    .map(|(c, record)| (number(c) as u32, number(record) as u32))
                    .collect();
            }
        }
    }
    tables
});

pub fn record(c: u32) -> Record {
    let tables = &*TABLES;
    let after = tables.runs.partition_point(|(first, _)| *first <= c);
    tables.records[tables.runs[after.max(1) - 1].1 as usize]
}

/// The property with this name.
pub fn property(name: &str) -> Option<Property> {
    let (kind, value) = TABLES.names.get(name)?;
    Some(Property::new(*kind, *value))
}

/// The general category, such as `L`, of each particular one.
const GENERAL: &[u8; 30] = b"CCCCCLLLLLMMMNNNPPPPPPPSSSSZZZ";
const ORDER: &[u8; 7] = b"CLMNPSZ";

pub const CC: u32 = 0;
const CF: u32 = 1;
pub const LL: u32 = 5;
const LT: u32 = 8;
pub const LU: u32 = 9;
const MN: u32 = 12;
pub const ND: u32 = 13;
const PC: u32 = 16;
const ZL: u32 = 27;
const ZP: u32 = 28;
pub const LETTER: u32 = 1;

impl Record {
    fn general(&self) -> u8 {
        GENERAL[self.category as usize]
    }
    pub fn is_letter(&self) -> bool {
        self.general() == b'L'
    }
}

/// A property of `\p{}`, or what Unicode mode gives to `\w` and the like.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Property {
    /// A letter with a case.
    Cased,
    General(u32),
    Category(u32),
    Script(u32),
    /// A script, or one of those the character is also used with.
    Extended(u32),
    Alnum,
    Space,
    Word,
    /// It can be written as `\u` in C.
    Nameable,
    Direction(u32),
    Flag(u32),
    Any,
    Graph,
    Print,
    Punct,
    Hex,
}
impl Property {
    /// From the numbers of PCRE2.
    fn new(kind: u32, value: u32) -> Self {
        match kind {
            0 => Self::Cased,
            1 => Self::General(value),
            2 => Self::Category(value),
            3 => Self::Script(value),
            4 => Self::Extended(value),
            5 => Self::Alnum,
            6 | 7 => Self::Space,
            8 => Self::Word,
            10 => Self::Nameable,
            11 => Self::Direction(value),
            12 => Self::Flag(value),
            _ => Self::Any,
        }
    }

    /// Without regard to case, every letter with a case is like the others.
    pub fn caseless(self) -> Self {
        match self {
            Self::Category(LL | LT | LU) => Self::Cased,
            other => other,
        }
    }

    pub fn holds(self, c: u32) -> bool {
        let record = record(c);
        let general = record.general();
        let has = |sets: &[u32], at: usize, bit: u32| {
            let word = sets.get(at + bit as usize / 32);
            word.is_some_and(|word| word >> (bit % 32) & 1 == 1)
        };
        let isolates = (0x2066..=0x2069).contains(&c);
        match self {
            Self::Cased => matches!(record.category, LL | LT | LU),
            Self::General(value) => general == ORDER[value as usize],
            Self::Category(value) => record.category == value,
            Self::Script(value) => record.script == value,
            Self::Extended(value) => {
                record.script == value || has(&TABLES.scripts, record.scripts, value)
            }
            Self::Alnum => matches!(general, b'L' | b'N'),
            Self::Space => is_horizontal(c) || is_vertical(c) || general == b'Z',
            Self::Word => matches!(general, b'L' | b'N') || matches!(record.category, MN | PC),
            Self::Nameable if c < 0xa0 => matches!(c, 0x24 | 0x40 | 0x60),
            Self::Nameable => !(0xd800..=0xdfff).contains(&c),
            Self::Direction(value) => record.direction == value,
            Self::Flag(value) => has(&TABLES.flags, record.flags, value),
            Self::Any => true,
            Self::Graph => match general {
                b'Z' => false,
                b'C' => record.category == CF && c != 0x61c && c != 0x180e && !isolates,
                _ => true,
            },
            Self::Print => match general {
                b'C' => record.category == CF && c != 0x61c && !isolates,
                _ => !matches!(record.category, ZL | ZP),
            },
            Self::Punct => general == b'P' || c < 128 && general == b'S',
            Self::Hex => {
                // The wide forms too.
                let narrow = if c >= 0xff01 { c - 0xfee0 } else { c };
                char::from_u32(narrow).is_some_and(|c| c.is_ascii_hexdigit())
            }
        }
    }
}

/// What `\h` matches.
pub fn is_horizontal(c: u32) -> bool {
    matches!(
        c,
        9 | 0x20 | 0xa0 | 0x1680 | 0x180e | 0x2000..=0x200a | 0x202f | 0x205f | 0x3000
    )
}
/// What `\v` matches.
pub fn is_vertical(c: u32) -> bool {
    matches!(c, 10..=13 | 0x85 | 0x2028 | 0x2029)
}

/// Whether `f` accepts one of the other cases of a character.
pub fn any_case(c: u32, mut f: impl FnMut(u32) -> bool) -> bool {
    let record = record(c);
    if record.cases != 0 {
        let set = TABLES.cases[record.cases..].iter();
        return set
            .take_while(|other| **other != u32::MAX)
            .any(|other| *other != c && f(*other));
    }
    record.other != 0 && f((i64::from(c) + record.other) as u32)
}

// How a character takes part in an extended grapheme cluster.
const RETURN: u32 = 0;
const FEED: u32 = 1;
const CONTROL: u32 = 2;
const EXTEND: u32 = 3;
const PREPEND: u32 = 4;
const SPACING: u32 = 5;
// The parts of a Korean syllable, then its whole forms.
const LEAD: u32 = 6;
const VOWEL: u32 = 7;
const TAIL: u32 = 8;
const OPEN: u32 = 9;
const CLOSED: u32 = 10;
const FLAG: u32 = 11;
const OTHER: u32 = 12;
const JOINER: u32 = 13;
const PICTURE: u32 = 14;

/// Where the extended grapheme cluster that starts at `at` ends.
pub fn cluster(text: &[u32], at: usize, end: usize) -> usize {
    let grapheme = |at: usize| record(text[at]).grapheme;
    let mut left = grapheme(at);
    let mut joined = false;
    let mut next = at + 1;
    while next < end {
        let right = grapheme(next);
        let goes_on = match (left, right) {
            (RETURN, _) => right == FEED,
            (FEED | CONTROL, _) => false,
            (FLAG, _) => right == FLAG,
            (_, EXTEND | SPACING | JOINER) => true,
            (PREPEND, _) => matches!(right, PREPEND..=OTHER),
            (LEAD, _) => matches!(right, LEAD | VOWEL | OPEN | CLOSED),
            (OPEN | VOWEL, _) => matches!(right, VOWEL | TAIL),
            (CLOSED | TAIL, _) => right == TAIL,
            (JOINER, _) => right == PICTURE && joined,
            _ => false,
        };
        if !goes_on {
            break;
        }
        if right == FLAG && left == FLAG {
            let before = (0..next - 1).rev().take_while(|at| grapheme(*at) == FLAG);
            if before.count() % 2 == 1 {
                break;
            }
        }
        joined = left == PICTURE && right == JOINER;
        if right != EXTEND || left != PICTURE {
            left = right;
        }
        next += 1;
    }
    next
}

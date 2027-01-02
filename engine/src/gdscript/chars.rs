//! What Godot knows of each character, from the tables of its source. Rust's own
//! follow another version of Unicode, and change the case of more characters.
use std::{collections::HashMap, sync::LazyLock};

type Ranges = Vec<(u32, u32)>;

struct Tables {
    ranges: HashMap<&'static str, Ranges>,
    /// The characters that have another case, and that case.
    cases: HashMap<&'static str, HashMap<u32, u32>>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let number = |s: &str| i64::from_str_radix(s, 16).unwrap_or_default();
    let span = |s: &str| {
        let (first, last) = s.split_once('-').unwrap_or((s, s));
        (number(first) as u32, number(last) as u32)
    };
    let mut tables = Tables {
        ranges: HashMap::new(),
        cases: HashMap::new(),
    };
    // Written by conformance/chars.py.
    for line in include_str!("chars.txt").lines() {
        let (name, items) = line.split_once(' ').unwrap_or((line, ""));
        let items = items.split(' ');
        if !items.clone().any(|item| item.contains(':')) {
            tables.ranges.insert(name, items.map(span).collect());
            continue;
        }
        let case = tables.cases.entry(name).or_default();
        for (chars, (step, change)) in items
            .filter_map(|item| item.split_once('/'))
            .filter_map(|(chars, rest)| Some((chars, rest.split_once(':')?)))
        {
            let (first, last) = span(chars);
            let other = |c: u32| (i64::from(c) + number(change)) as u32;
            let chars = (first..=last).step_by(number(step).max(1) as usize);
            case.extend(chars.map(|c| (c, other(c))));
        }
    }
    tables
});

fn within(table: &str, c: char) -> bool {
    let c = u32::from(c);
    TABLES.ranges.get(table).is_some_and(|ranges| {
        let after = ranges.partition_point(|(first, _)| *first <= c);
        after > 0 && c <= ranges[after - 1].1
    })
}
fn changed(table: &str, c: char) -> char {
    let cases = TABLES.cases.get(table);
    let other = cases.and_then(|cases| cases.get(&u32::from(c)));
    other.and_then(|c| char::from_u32(*c)).unwrap_or(c)
}

pub fn upper(c: char) -> char {
    match c.is_ascii() {
        true => c.to_ascii_uppercase(),
        false => changed("to_upper", c),
    }
}
pub fn lower(c: char) -> char {
    match c.is_ascii() {
        true => c.to_ascii_lowercase(),
        false => changed("to_lower", c),
    }
}
pub fn is_upper(c: char) -> bool {
    within("uppercase_letter", c)
}
pub fn is_lower(c: char) -> bool {
    within("lowercase_letter", c)
}
pub fn starts_identifier(c: char) -> bool {
    within("xid_start", c)
}
pub fn continues_identifier(c: char) -> bool {
    within("xid_continue", c)
}

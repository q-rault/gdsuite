//! The methods of String and StringName, the `%` operator and the text of paths.
use super::{
    chars::{self, lower},
    faults::{self, print_error, refused, report, warn},
    grisu, input, multibyte, ops,
    value::{Callable, Value, escape, num, packed_ints, rtos, text},
    vectors::Args,
    vm,
};
use anyhow::{Result, ensure};
use gdanalyzer::types::VariantType as T;
use md5::Digest;
use std::{cell::Cell, cmp::Ordering};

thread_local! {
    /// Whether `String.format` told that arrays in an array are deprecated.
    static WARNED: Cell<bool> = const { Cell::new(false) };
}

/// The longest text a method makes, in characters.
const MOST: usize = 1 << 28;

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}
fn string(chars: &[char]) -> String {
    chars.iter().collect()
}
/// What changes the case of a character, or leaves it.
type Change = fn(char) -> char;
/// How two texts compare, by what each character changes to.
type Order = fn(&[char], &[char], Change) -> Ordering;

/// A character, or the zero that ends a text in Godot.
fn at(s: &[char], i: usize) -> char {
    s.get(i).copied().unwrap_or('\0')
}
pub fn upper(s: &str) -> String {
    s.chars().map(chars::upper).collect()
}
fn count_of(s: &str) -> usize {
    match s.is_ascii() {
        true => s.len(),
        false => s.chars().count(),
    }
}

/// `String.substr`, for what can be out of the text.
fn part(s: &[char], from: i64, count: i64) -> &[char] {
    let len = s.len() as i64;
    let count = if count == -1 { len - from } else { count };
    if !(0..len).contains(&from) || count <= 0 {
        return &[];
    }
    &s[from as usize..(from + count).min(len) as usize]
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Same,
    Any,
}

fn same(a: &[char], b: &[char], case: Case) -> bool {
    a.iter()
        .zip(b)
        .all(|(a, b)| a == b || case == Case::Any && lower(*a) == lower(*b))
}

/// Where a text is in another, from a position that counts from the end when it is negative.
fn search(s: &[char], what: &[char], from: i64, case: Case, backwards: bool) -> Option<usize> {
    let last = s.len() as i64 - what.len() as i64;
    let from = if from < 0 { last + from + 1 } else { from };
    if !(0..=last).contains(&from) || what.is_empty() {
        return None;
    }
    let (from, last) = (from as usize, last as usize);
    let found = |at: &usize| same(&s[*at..*at + what.len()], what, case);
    match backwards {
        true => (0..=from).rev().find(found),
        false => (from..=last).find(found),
    }
}

fn replaced_any_case(s: &str, key: &str, with: &str) -> String {
    let (all, key) = (chars(s), chars(key));
    let (mut out, mut from) = (String::new(), 0);
    while let Some(at) = search(&all, &key, from as i64, Case::Any, false) {
        out.extend(&all[from..at]);
        out += with;
        from = at + key.len();
    }
    out.extend(&all[from..]);
    out
}
fn replaced(s: &str, key: &str, with: &str) -> String {
    match key.is_empty() {
        true => s.into(),
        false => s.replace(key, with),
    }
}

/// `String::get_slice_count`.
fn slices(s: &str, by: &str) -> usize {
    match s.is_empty() || by.is_empty() {
        true => 0,
        false => s.split(by).count(),
    }
}

/// How the zero-ended texts of Godot compare, character by character.
fn compared(a: &[char], b: &[char], of: Change) -> Ordering {
    a.iter().map(|c| of(*c)).cmp(b.iter().map(|c| of(*c)))
}

/// Numbers by their value and the rest by characters. What starts with a dot comes first.
fn natural(a: &[char], b: &[char], of: Change) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while at(a, i) == '.' || at(b, j) == '.' {
        if at(a, i) != '.' {
            return Ordering::Greater;
        }
        if at(b, j) != '.' {
            return Ordering::Less;
        }
        (i, j) = (i + 1, j + 1);
        if j >= b.len() {
            return Ordering::Greater;
        }
        if i >= a.len() {
            return Ordering::Less;
        }
    }
    // A number without the zeros that start it, and where it ends.
    let number = |s: &[char], from: usize| {
        let end = (from..s.len()).find(|i| !s[*i].is_ascii_digit());
        let end = end.unwrap_or(s.len());
        let start = (from..end).find(|i| s[*i] != '0').unwrap_or(end);
        (string(&s[start..end]), end)
    };
    while i < a.len() {
        if j >= b.len() {
            return Ordering::Greater;
        }
        let order = match (a[i].is_ascii_digit(), b[j].is_ascii_digit()) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (true, true) => {
                let ((x, after_x), (y, after_y)) = (number(a, i), number(b, j));
                (i, j) = (after_x, after_y);
                x.len().cmp(&y.len()).then(x.cmp(&y))
            }
            (false, false) => {
                (i, j) = (i + 1, j + 1);
                of(a[i - 1]).cmp(&of(b[j - 1]))
            }
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    match j < b.len() {
        true => Ordering::Less,
        false => Ordering::Equal,
    }
}

/// How files are sorted: `_` comes before everything but `.`.
fn file_order(a: &[char], b: &[char], of: Change) -> Ordering {
    let mut i = 0;
    while at(a, i) == '_' && i < b.len() || at(b, i) == '_' && i < a.len() {
        match (a[i], b[i]) {
            ('_', '_') => i += 1,
            ('.', _) => return Ordering::Less,
            (_, '.') => return Ordering::Greater,
            ('_', _) => return Ordering::Less,
            _ => return Ordering::Greater,
        }
    }
    natural(&a[i..], &b[i..], of)
}

/// The words of a name, in lowercase and with a space between them.
fn words(s: &str) -> String {
    let all = chars(s);
    let mut out = String::new();
    for (i, c) in all.iter().enumerate() {
        if let Some(before) = i.checked_sub(1).map(|i| all[i]) {
            let (was_upper, was_lower) = (chars::is_upper(before), chars::is_lower(before));
            let was_digit = before.is_ascii_digit();
            let (is_upper, is_lower) = (chars::is_upper(*c), chars::is_lower(*c));
            let then_lower = all.get(i + 1).is_some_and(|c| chars::is_lower(*c));
            if was_lower && is_upper
                || (was_upper || was_digit) && is_upper && then_lower
                || was_digit && is_lower && then_lower
                || (was_upper || was_lower) && c.is_ascii_digit()
            {
                out.push(' ');
            }
        }
        out.push(match c {
            ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200b}' | '\u{202f}' | '\u{205f}' => ' ',
            '\u{3000}' | '\u{2028}' | '\u{2029}' | '\t'..='\r' | '\u{85}' => ' ',
            '_' | '-' | '\u{2010}' | '\u{2011}' => ' ',
            c => lower(*c),
        });
    }
    out
}
fn with_first(word: &str, change: Change) -> String {
    let mut chars = word.chars();
    let first = chars.next().map(change);
    first.into_iter().chain(chars).collect()
}

/// The parts of a text, and the rest in the last one after `most` of them.
fn split(s: &str, by: &str, empty: bool, most: i64) -> Vec<String> {
    if s.is_empty() {
        return if empty { vec!["".into()] } else { vec![] };
    }
    let mut parts = vec![];
    let mut rest = s;
    loop {
        let end = match by.is_empty() {
            true => rest.chars().next().map(char::len_utf8),
            false => rest.find(by),
        };
        let end = end.unwrap_or(rest.len());
        if empty || end > 0 {
            if most > 0 && most == parts.len() as i64 {
                parts.push(rest.into());
                return parts;
            }
            parts.push(rest[..end].into());
        }
        // Without a separator, no empty part comes after the last character.
        if end == rest.len() {
            return parts;
        }
        rest = &rest[end + by.len()..];
    }
}
fn split_from_end(s: &str, by: &str, empty: bool, most: i64) -> Vec<String> {
    let mut parts: Vec<String> = vec![];
    let mut rest = s;
    loop {
        if rest.len() < by.len() || most > 0 && most == parts.len() as i64 {
            if empty || !rest.is_empty() {
                parts.push(rest.into());
            }
            break;
        }
        let edge = match by.is_empty() {
            true => rest.char_indices().last().map(|(at, _)| at),
            false => rest.rfind(by),
        };
        let Some(edge) = edge.filter(|at| *at > 0 || !by.is_empty()) else {
            parts.push(rest.into());
            break;
        };
        let last = &rest[edge + by.len()..];
        if empty || !last.is_empty() {
            parts.push(last.into());
        }
        rest = &rest[..edge];
    }
    parts.reverse();
    parts
}

/// `String::to_int`: the digits before the first dot, whatever is between.
pub fn to_int(s: &str) -> i64 {
    let (mut n, mut digits, mut positive) = (0u64, 0u8, true);
    let most = i64::MAX as u64 / 10;
    for c in s.split('.').next().unwrap_or_default().chars() {
        if let Some(digit) = c.to_digit(10) {
            let last = if positive { 7 } else { 8 };
            if digits > 18 && (n > most || n == most && digit > last) {
                let (limit, value, condition) = match positive {
                    true => ("large", i64::MAX, "INT64_MAX"),
                    false => ("small", i64::MIN, "INT64_MIN"),
                };
                report(
                    &format!("Condition \"overflow\" is true. Returning: {condition}"),
                    &too_far(s, limit),
                );
                return value;
            }
            n = n.wrapping_mul(10).wrapping_add(digit.into());
            digits = digits.wrapping_add(1);
        } else if n == 0 && c == '-' {
            positive = !positive;
        }
    }
    if positive {
        n as i64
    } else {
        n.wrapping_neg() as i64
    }
}
fn too_far(s: &str, limit: &str) -> String {
    format!("Cannot represent {s} as a 64-bit signed integer, since the value is too {limit}.")
}

/// `String::hex_to_int` and `String::bin_to_int`.
fn to_int_in(s: &str, base: u32) -> i64 {
    let (negative, body) = match s.strip_prefix('-') {
        Some(body) => (true, body),
        None => (false, s),
    };
    let mark = if base == 16 { 'x' } else { 'b' };
    let after_mark = body
        .strip_prefix('0')
        .and_then(|rest| rest.strip_prefix([mark, mark.to_ascii_uppercase()]));
    // The sign counts in the length that Godot looks at.
    let body = match after_mark {
        Some(rest) if count_of(s) > 2 => rest,
        _ => body,
    };
    let most = i64::MAX as u64 / u64::from(base);
    let mut n = 0u64;
    for c in body.chars() {
        let Some(digit) = c.to_digit(base) else {
            if base == 16 {
                report(
                    "Method/function failed. Returning: 0",
                    &format!(
                        "Invalid hexadecimal notation character \"{c}\" (U+{:04X}) in string \
                         \"{s}\".",
                        u32::from(c)
                    ),
                );
            }
            return 0;
        };
        let least = negative && n == most + 1;
        if n > most && !least || least && digit > 0 {
            let (limit, value, condition) = match negative {
                false => ("large", i64::MAX, "INT64_MAX"),
                true => ("small", i64::MIN, "INT64_MIN"),
            };
            report(
                &format!(
                    "Condition \"overflow\" is true. Returning: sign == 1 ? INT64_MAX : {condition}"
                ),
                &too_far(s, limit),
            );
            return value;
        }
        n = n.wrapping_mul(base.into()).wrapping_add(digit.into());
    }
    let n = n as i64;
    if negative { n.wrapping_neg() } else { n }
}

/// `String::to_float`.
pub fn to_float(s: &str) -> f64 {
    strtod(s).0
}
/// `built_in_strtod`, which reads at most 18 digits. Gives how many bytes it read, too.
pub fn strtod(whole: &str) -> (f64, usize) {
    let s = whole.trim_start_matches([' ', '\t', '\n']);
    let (negative, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let mut point = None;
    let mut size = 0;
    for c in s.bytes() {
        match c {
            b'0'..=b'9' => {}
            b'.' if point.is_none() => point = Some(size),
            _ => break,
        }
        size += 1;
    }
    let digits = s[..size].bytes().filter(|c| *c != b'.');
    let count = size - usize::from(point.is_some());
    let point = point.unwrap_or(size) as i64;
    let taken = count.min(18);
    let signed = |n: f64| if negative { -n } else { n };
    if count == 0 {
        return (signed(0.), 0);
    }
    // Two integers of nine digits, which are then one number.
    let (mut high, mut low) = (0u32, 0u32);
    for (i, c) in digits.take(taken).enumerate() {
        let half = if taken - i > 9 { &mut high } else { &mut low };
        *half = *half * 10 + u32::from(c - b'0');
    }
    let fraction = 1e9 * f64::from(high) + f64::from(low);
    let mut exponent = 0i32;
    let mut read = whole.len() - s.len() + size;
    if let Some(rest) = s[size..].strip_prefix(['e', 'E']) {
        let (minus, rest) = match rest.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, rest.strip_prefix('+').unwrap_or(rest)),
        };
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            // Godot then forgets where the point was.
            return (signed(fraction), read);
        }
        read = whole.len() - rest.len() + digits;
        for c in rest.bytes().take_while(u8::is_ascii_digit) {
            exponent = exponent.wrapping_mul(10).wrapping_add(i32::from(c - b'0'));
        }
        exponent = if minus {
            exponent.wrapping_neg()
        } else {
            exponent
        };
    }
    let exponent = exponent.wrapping_add((point - taken as i64) as i32);
    let mut left = exponent.wrapping_abs();
    if left > 511 {
        left = 511;
        warn("Exponent too high");
    }
    let mut scale = 1.;
    for (i, power) in [1e1, 1e2, 1e4, 1e8, 1e16, 1e32, 1e64, 1e128, 1e256]
        .into_iter()
        .enumerate()
    {
        if left & 1 << i != 0 {
            scale *= power;
        }
    }
    let found = match exponent < 0 {
        true => fraction / scale,
        false => fraction * scale,
    };
    (signed(found), read)
}

/// `String::num_int64` and `String::num_uint64`.
fn in_base(mut n: u64, negative: bool, base: i64, capital: bool) -> Result<String> {
    if !(2..=36).contains(&base) {
        let why = match base < 2 {
            true => "less than 2.",
            false => "greater than 36.",
        };
        return refused(
            String::new(),
            "Condition \"p_base < 2 || p_base > 36\" is true. Returning: \"\"",
            &format!("Cannot convert to base {base}, since the value is {why}"),
        );
    }
    let mut digits = vec![];
    loop {
        let digit = char::from_digit((n % base as u64) as u32, base as u32).unwrap_or('0');
        digits.push(if capital {
            digit.to_ascii_uppercase()
        } else {
            digit
        });
        n /= base as u64;
        if n == 0 {
            break;
        }
    }
    digits.extend(negative.then_some('-'));
    Ok(digits.iter().rev().collect())
}

/// What Godot prints of a text it can't read, when some characters are then replaced.
fn unreadable(why: &str, replaced: bool) {
    print_error(&match replaced {
        true => format!(
            "Unicode parsing error, some characters were replaced with \u{fffd} (U+FFFD): {why}\n"
        ),
        false => format!("Unicode parsing error: {why}\n"),
    });
}
/// `String::ascii`: one byte for each character, or a space for one that has none.
pub fn latin1(s: &str, extended: bool) -> Vec<u8> {
    let byte = |c: char| {
        let code = u32::from(c);
        if code <= if extended { 0xff } else { 0x7f } {
            return code as u8;
        }
        let why = "cannot represent as ASCII/Latin-1";
        unreadable(
            &format!("Invalid unicode codepoint ({code:x}), {why}"),
            false,
        );
        b' '
    };
    s.chars().map(byte).collect()
}
/// `String::chr`.
pub fn chr(code: i64) -> String {
    let code = code as u32;
    let why = match char::from_u32(code) {
        Some('\0') => "Unexpected NUL character".into(),
        Some(c) => return c.into(),
        None if code > 0x10_ffff => format!("Invalid unicode codepoint ({code:x})"),
        None => format!("Unpaired surrogate ({code:x})"),
    };
    unreadable(&why, true);
    "\u{fffd}".into()
}

/// The BBCode of `print_rich` as the codes of a terminal: `__print_line_rich`.
pub fn ansi(s: &str) -> Result<String> {
    // The codes of a color, for text and for what is behind it.
    let colors = |name: &str| -> Result<[String; 2]> {
        let (front, back) = match name {
            "black" => ("30", "40"),
            "red" => ("91", "101"),
            "green" | "lime" => ("92", "102"),
            "yellow" => ("93", "103"),
            "blue" => ("94", "104"),
            "magenta" => ("95", "105"),
            "pink" => ("38;5;218", "48;5;218"),
            "purple" => ("38;5;98", "48;5;98"),
            "cyan" => ("96", "106"),
            "white" => ("97", "107"),
            "orange" => ("38;5;208", "48;5;208"),
            "gray" => ("90", "100"),
            name => {
                let parts = super::colors::named_or(name, [0., 0., 0., 1.])?;
                let parts = parts[..3].iter().map(|c| ((c * 255.) as i64).to_string());
                let parts = parts.collect::<Vec<_>>().join(";");
                return Ok(["38", "48"].map(|kind| format!("{kind};2;{parts}")));
            }
        };
        Ok([front.into(), back.into()])
    };
    let mut out = String::new();
    let mut rest = s;
    let mut in_link = false;
    while let Some((before, after)) = rest.split_once('[') {
        let Some((tag, next)) = after.split_once(']') else {
            break;
        };
        out += before;
        rest = next;
        let (name, value) = tag.split_once('=').unwrap_or((tag, ""));
        let code = match (tag, name) {
            ("b", _) => "1".into(),
            ("/b" | "/code", _) => "22".into(),
            ("i", _) => "3".into(),
            ("/i", _) => "23".into(),
            ("u", _) => "4".into(),
            ("/u", _) => "24".into(),
            ("s", _) => "9".into(),
            ("/s", _) => "29".into(),
            ("code", _) => "2".into(),
            ("/color", _) => "39".into(),
            ("/bgcolor", _) => "49".into(),
            ("/fgcolor", _) => "39;49".into(),
            (_, "color") if tag != name => colors(value)?[0].clone(),
            (_, "bgcolor") if tag != name => colors(value)?[1].clone(),
            (_, "fgcolor") if tag != name => colors(value)?.join(";"),
            _ => {
                match (tag, name) {
                    ("indent", _) => out += "    ",
                    ("center", _) => out += "\n\t\t\t",
                    ("right", _) => out += "\n\t\t\t\t\t\t",
                    ("/url", _) if in_link => {
                        out += "\x1b]8;;\x1b\\";
                        in_link = false;
                    }
                    ("/indent" | "/center" | "/right" | "url" | "/url", _) => {}
                    (_, "url") => {
                        out += &format!("\x1b]8;;{value}\x1b\\");
                        in_link = true;
                    }
                    _ => {
                        out.push('[');
                        rest = after;
                    }
                }
                continue;
            }
        };
        out += &format!("\x1b[{code}m");
    }
    Ok(out + rest + "\x1b[0m")
}

/// `String::utf16`, which stops at a zero. The first unit can tell the order of the bytes.
pub fn from_utf16(units: &[u16]) -> Result<String> {
    let (swapped, units) = match units {
        [0xfeff, rest @ ..] => (false, rest),
        [0xfffe, rest @ ..] => (true, rest),
        units => (false, units),
    };
    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    let units = units[..end].iter();
    let units = units.map(|u| if swapped { u.swap_bytes() } else { *u });
    let read: Result<String, _> = char::decode_utf16(units).collect();
    read.map_err(|_| anyhow::anyhow!("text with half of a UTF-16 pair is unsupported"))
}

/// `String::is_valid_filename`.
pub fn is_file_name(s: &str) -> bool {
    !s.is_empty() && trimmed(s, true, true) == s && !s.contains(NOT_IN_FILES)
}
/// `String::utf8`, which stops at a zero and replaces what isn't UTF-8.
pub fn from_utf8(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    let mut out = String::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (valid, after) = match std::str::from_utf8(rest) {
            Ok(valid) => (valid, rest.len()),
            Err(e) => {
                let valid = std::str::from_utf8(&rest[..e.valid_up_to()]);
                (valid.unwrap_or_default(), e.valid_up_to())
            }
        };
        out += valid;
        rest = &rest[after..];
        if rest.is_empty() {
            break;
        }
        out.push('\u{fffd}');
        rest = &rest[misread(rest)..];
    }
    out
}
/// Tells why some bytes don't start with a character, and how many it replaces.
fn misread(bytes: &[u8]) -> usize {
    let byte = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let follows = |b: u8| b & 0xc0 == 0x80;
    let c = bytes[0];
    let (size, first) = match c {
        0xc0..=0xdf => (2, 0x80..=0xbf),
        0xe0 => (3, 0xa0..=0xbf),
        0xed => (3, 0x80..=0x9f),
        0xe1..=0xef => (3, 0x80..=0xbf),
        0xf0 => (4, 0x90..=0xbf),
        0xf4 => (4, 0x80..=0x8f),
        0xf1..=0xf7 => (4, 0x80..=0xbf),
        _ => {
            unreadable(&format!("Invalid UTF-8 leading byte ({c:x})"), true);
            return 1;
        }
    };
    if size == 2 && follows(byte(1)) {
        unreadable(&format!("Overlong encoding ({c:x} {:x})", byte(1)), false);
        return 1;
    }
    let mut known = format!("{c:x}");
    for i in 1..size {
        let b = byte(i);
        if b == 0 {
            unreadable(&format!("Missing {known} UTF-8 continuation byte"), true);
            return 1;
        }
        if !(if i == 1 {
            first.contains(&b)
        } else {
            follows(b)
        }) {
            let why = format!("Byte {b:x} is not a correct continuation byte after {known}");
            unreadable(&why, false);
            return i;
        }
        known += &format!(" {b:x}");
    }
    // 0xf5 to 0xf7 start characters after the last one.
    unreadable("Invalid unicode codepoint (65533)", true);
    1
}

/// What a `String.match` pattern accepts. `?` is any character but a dot.
pub fn matches(s: &str, pattern: &str, any_case: bool) -> bool {
    fn all(s: &[char], pattern: &[char], of: Change) -> bool {
        // Where to go on when what follows the last `*` doesn't match.
        let (mut i, mut p, mut star) = (0, 0, None);
        while i < s.len() {
            match pattern.get(p) {
                Some('*') => {
                    star = Some((p, i));
                    p += 1;
                }
                Some('?') if s[i] != '.' => (i, p) = (i + 1, p + 1),
                Some(c) if *c != '?' && of(*c) == of(s[i]) => (i, p) = (i + 1, p + 1),
                _ => match star {
                    Some((at, from)) => {
                        star = Some((at, from + 1));
                        (i, p) = (from + 1, at + 1);
                    }
                    None => return false,
                },
            }
        }
        pattern[p..].iter().all(|c| *c == '*')
    }
    let of = if any_case { chars::upper } else { |c| c };
    !s.is_empty() && !pattern.is_empty() && all(&chars(s), &chars(pattern), of)
}

fn file_start(s: &str) -> usize {
    s.rfind(['/', '\\']).map_or(0, |at| at + 1)
}
/// Where the extension starts, with its dot.
fn extension_start(s: &str) -> Option<usize> {
    s.rfind('.').filter(|dot| dot + 1 >= file_start(s))
}
fn is_share(s: &str) -> bool {
    s.starts_with("//") || s.starts_with("\\\\")
}
fn is_absolute(s: &str) -> bool {
    s.starts_with(['/', '\\']) || s.contains(":/") || s.contains(":\\")
}
fn base_dir(s: &str) -> String {
    let scheme = s.find("://").map(|at| at + 3);
    let drive = || s.find(":/").or_else(|| s.find(":\\")).map(|at| at + 2);
    let share = || {
        let separator = |from: usize| {
            let rest = s.get(from..).unwrap_or_default();
            let at = rest.find('/').or_else(|| rest.find('\\'));
            at.map(|at| from + at + 1)
        };
        let server = is_share(s).then(|| separator(2).unwrap_or(0));
        server.and_then(separator)
    };
    let root = || s.starts_with('/').then_some(1);
    let end = scheme.or_else(drive).or_else(share).or_else(root);
    let (base, rest) = s.split_at(end.unwrap_or(0));
    match rest.rfind(['/', '\\']) {
        Some(at) => format!("{base}{}", &rest[..at]),
        None => base.into(),
    }
}
fn simplified(s: &str) -> String {
    let scheme = s.find("://").filter(|at| {
        let scheme = &s[..*at];
        !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric())
    });
    let drive = || {
        let at = s.find(":/").or_else(|| s.find(":\\"))?;
        s.find('/').filter(|slash| at < *slash).map(|_| at + 2)
    };
    let root = match scheme {
        Some(at) => at + 3,
        None if is_share(s) => 2,
        None if s.starts_with(['/', '\\']) => 1,
        None => drive().unwrap_or(0),
    };
    let (root, rest) = s.split_at(root);
    let rest = rest.replace('\\', "/");
    // Files can be reached above the project.
    let stays = is_absolute(s) && !s.starts_with("res://");
    let mut folders: Vec<&str> = vec![];
    for folder in rest.split('/') {
        match folder {
            "" | "." => {}
            ".." if folders.last().is_some_and(|f| *f != "..") => {
                folders.pop();
            }
            ".." if stays && folders.is_empty() => {}
            folder => folders.push(folder),
        }
    }
    format!("{root}{}", folders.join("/"))
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<_> = s.split('.').collect();
    let number = |part: &&str| {
        let digits = part.trim_start_matches('0');
        !part.is_empty()
            && part.bytes().all(|c| c.is_ascii_digit())
            && digits.len() <= 3
            && digits.parse().unwrap_or(0u32) <= 255
    };
    parts.len() == 4 && parts.iter().all(number)
}
fn is_ipv6(s: &str) -> bool {
    let s = chars(s);
    let mut fields = [0u16; 9];
    let (mut cur, mut shift, mut i) = (0, None, 0);
    while i < s.len() {
        let mut j = i;
        while j < s.len() {
            let c = s[j];
            if c == ':' {
                if j + 1 == s.len() {
                    return false;
                }
                if s[j + 1] == ':' {
                    if shift.is_some() {
                        return false;
                    }
                    shift = Some(if j == 0 { cur } else { cur + 1 });
                    j += 1;
                } else if i == j {
                    return false;
                }
                i = j;
                break;
            }
            if j - i > 3 {
                return false;
            }
            if let Some(digit) = c.to_digit(16) {
                fields[cur] = fields[cur] << 4 | digit as u16;
            } else if c == '.' {
                return cur >= 1
                    && fields[cur - 1] == 0xffff
                    && (shift.is_some() || cur == 6)
                    && fields[..cur - 1].iter().all(|field| *field == 0)
                    && is_ipv4(&string(&s[i..]));
            } else {
                return false;
            }
            if j + 1 == s.len() {
                i = j;
            }
            j += 1;
        }
        fields[cur] = fields[cur].swap_bytes();
        cur += 1;
        if cur > 8 || cur == 8 && i + 1 != s.len() {
            return false;
        }
        i += 1;
    }
    match shift {
        None => cur == 8,
        Some(shift) => shift <= 7,
    }
}

const NOT_IN_FILES: [char; 10] = [':', '/', '\\', '?', '*', '"', '|', '%', '<', '>'];

fn trimmed(s: &str, left: bool, right: bool) -> &str {
    let blank = |c: char| c <= ' ';
    let s = if left { s.trim_start_matches(blank) } else { s };
    if right { s.trim_end_matches(blank) } else { s }
}

/// The lines without what the first one that has text starts with.
fn dedented(s: &str) -> String {
    let all = chars(s);
    let mut out = String::new();
    let mut indent: Option<Vec<char>> = None;
    let (mut has_text, mut line, mut stop) = (false, 0, None);
    let kept = |stop: Option<usize>, end: usize| stop.map_or(&[][..], |stop| &all[stop..end]);
    for (i, c) in all.iter().enumerate() {
        if *c == '\n' {
            if has_text {
                out.extend(kept(stop, i));
            }
            out.push('\n');
            (has_text, line, stop) = (false, i + 1, None);
        } else if !has_text {
            if *c > ' ' {
                has_text = true;
                if indent.is_none() {
                    indent = Some(all[line..i].to_vec());
                    stop = Some(i);
                }
            }
            if let (Some(indent), None) = (&indent, stop)
                && indent.get(i - line) != Some(c)
            {
                stop = Some(i);
            }
        }
    }
    if has_text {
        out.extend(kept(stop, all.len()));
    }
    out
}

fn xml_unescaped(s: &str) -> Result<String> {
    let all = chars(s);
    let mut out = String::new();
    let mut i = 0;
    'all: while i < all.len() {
        let rest = &all[i..];
        if rest[0] != '&' {
            out.push(rest[0]);
            i += 1;
            continue;
        }
        if rest.len() >= 4 && rest[1] == '#' {
            let hex = rest[2] == 'x';
            let start = if hex { 3 } else { 2 };
            let digits = rest[start..]
                .iter()
                .take_while(|c| c.is_digit(if hex { 16 } else { 10 }))
                .count();
            let end = start + digits;
            let digits = string(&rest[start..end]);
            let code = u32::from_str_radix(&digits, if hex { 16 } else { 10 });
            if let (Some(';'), Ok(code @ 1..)) = (rest.get(end), code) {
                let Some(c) = char::from_u32(code) else {
                    anyhow::bail!("the character {code:#x} in a String is unsupported");
                };
                out.push(c);
                i += end + 1;
                continue;
            }
            // What is before the last digit is then too large for another.
            let before = digits.get(1..).map(|_| &digits[..digits.len() - 1]);
            let before = before.map(|n| n.parse::<u128>().unwrap_or(u128::MAX));
            if !hex && rest.get(end) == Some(&';') && before > Some(i64::MAX as u128 / 10) {
                // Godot measures the text, then writes it.
                for _ in 0..2 {
                    report(
                        "Method/function failed. Returning: sign == 1 ? INT64_MAX : INT64_MIN",
                        &too_far(&digits, "large"),
                    );
                }
            }
        } else {
            for (name, c) in [
                ("gt", '>'),
                ("lt", '<'),
                ("amp", '&'),
                ("quot", '"'),
                ("apos", '\''),
            ] {
                let entity = format!("&{name};");
                if rest.iter().copied().take(entity.len()).eq(entity.chars()) {
                    out.push(c);
                    i += entity.len();
                    continue 'all;
                }
            }
        }
        out.push('&');
        i += 1;
    }
    Ok(out)
}

fn uri_encoded(s: &str) -> String {
    let encoded = s.bytes().map(|b| match b {
        b'.' | b'-' | b'~' | b'_' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => {
            char::from(b).to_string()
        }
        b => format!("%{b:02X}"),
    });
    encoded.collect()
}
fn uri_decoded(s: &str, plus: bool) -> String {
    let bytes = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < bytes.len() {
        let digit = |at: usize| char::from(bytes[at]).to_digit(16).map(|d| d as u8);
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => match (digit(i + 1), digit(i + 2)) {
                (Some(high), Some(low)) => {
                    out.push(high << 4 | low);
                    i += 2;
                }
                (Some(_), None) => {}
                (None, _) => out.push(b'%'),
            },
            b'+' if plus => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    from_utf8(&out)
}

fn padded_decimals(s: &str, digits: i64) -> String {
    let (whole, decimals) = match s.split_once('.') {
        None if digits <= 0 => return s.into(),
        Some((whole, _)) if digits <= 0 => return whole.into(),
        None => (s, ""),
        Some(parts) => parts,
    };
    let kept: String = decimals.chars().take(digits as usize).collect();
    let zeros = (digits as usize).saturating_sub(count_of(&kept));
    format!("{whole}.{kept}{}", "0".repeat(zeros))
}
fn padded_zeros(s: &str, digits: i64) -> String {
    let end = s.find('.').unwrap_or(s.len());
    let begin = s[..end].find(|c: char| c.is_ascii_digit()).unwrap_or(end);
    let zeros = digits - (end - begin) as i64;
    if end == 0 || zeros <= 0 {
        return s.into();
    }
    format!(
        "{}{}{}",
        &s[..begin],
        "0".repeat(zeros as usize),
        &s[begin..]
    )
}
/// What makes a text at least this long.
fn padding(s: &str, length: i64, fill: &str) -> Result<String> {
    let missing = (length - count_of(s) as i64).max(0) as usize;
    ensure!(missing.saturating_mul(fill.len()) <= MOST, "text too long");
    Ok(fill.repeat(missing))
}

fn is_float(s: &str) -> bool {
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (mut exponent, mut point, mut sign) = (false, false, false);
    let (mut exponent_digits, mut digits) = (false, false);
    for c in body.chars() {
        match c {
            '0'..='9' if exponent => exponent_digits = true,
            '0'..='9' => digits = true,
            'e' | 'E' if digits && !exponent => exponent = true,
            '.' if !point && !exponent => point = true,
            '+' | '-' if exponent && !exponent_digits && !sign => sign = true,
            _ => return false,
        }
    }
    digits
}
/// A text after its sign, which alone isn't one.
fn unsigned(s: &str) -> &str {
    match count_of(s) {
        1 => s,
        _ => s.strip_prefix(['+', '-']).unwrap_or(s),
    }
}

/// `String.format`.
fn with_values(s: &str, values: &Value, placeholder: &str) -> Result<String> {
    let mut out = s.to_string();
    let name = |key: &str| replaced(placeholder, "_", key);
    match values {
        Value::Array(items) => {
            let items = items.items.borrow().clone();
            for (i, item) in items.iter().enumerate() {
                if let Value::Array(pair) = item {
                    if !WARNED.replace(true) {
                        warn(
                            "In String.format(), Arrays inside another Array are treated as \
                             key-value pairs. This behavior is deprecated. Consider using a \
                             Dictionary instead.",
                        );
                    }
                    match pair.items.borrow().as_slice() {
                        [key, value] => out = replaced(&out, &name(&key.show()?), &value.show()?),
                        _ => report(
                            &format!(
                                "Invalid format: the inner Array at index {i} needs to contain \
                                 only 2 elements, as a key-value pair."
                            ),
                            "",
                        ),
                    }
                    continue;
                }
                let item = item.show()?;
                out = match placeholder {
                    "" => out,
                    p if p.contains('_') => replaced(&out, &name(&i.to_string()), &item),
                    _ => out.replacen(placeholder, &item, 1),
                };
            }
        }
        Value::Dict(pairs) => {
            let pairs: Vec<_> = pairs.map.borrow().values().cloned().collect();
            for (key, value) in pairs {
                out = replaced(&out, &name(&key.show()?), &value.show()?);
            }
        }
        Value::Object(o) if !o.freed.get() => {
            let call = |method: &str, args| {
                let method = Callable::Method(values.clone(), method.into());
                vm::call_value(&Value::Callable(method.into()), args)
            };
            for property in call("get_property_list", vec![])?
                .items()
                .unwrap_or_default()
            {
                let Value::Dict(property) = property else {
                    continue;
                };
                let key = property.get(&text("name")).unwrap_or_default();
                let placeholder = name(&key.show()?);
                if !placeholder.is_empty() && out.contains(&placeholder) {
                    out = replaced(&out, &placeholder, &call("get", vec![key])?.show()?);
                }
            }
        }
        Value::Object(_) | Value::Empty(T::Object) => {
            report("Parameter \"obj\" is null.", "");
        }
        _ => report("Invalid type: use Array, Dictionary or Object.", ""),
    }
    Ok(out)
}

fn bytes(data: impl IntoIterator<Item = u8>) -> Value {
    packed_ints(T::PackedByteArray, data.into_iter().map(i64::from))
}
fn hex(data: &[u8]) -> Value {
    text(data.iter().map(|b| format!("{b:02x}")).collect::<String>())
}
fn strings(parts: impl IntoIterator<Item = String>) -> Result<Value> {
    ops::packed(T::PackedStringArray, parts.into_iter().map(text).collect())
}
fn hex_decoded(s: &str) -> Vec<u8> {
    let nothing = "Returning: Vector<uint8_t>()";
    let all = chars(s);
    if all.len() % 2 != 0 {
        report(
            &format!("Condition \"length() % 2 != 0\" is true. {nothing}"),
            "Hexadecimal string of uneven length.",
        );
        return vec![];
    }
    let wrong = all.iter().position(|c| !c.is_ascii_hexdigit());
    if let Some(at) = wrong {
        // Godot adds the characters of these codes, and not the number.
        let index = chr(at as i64 / 2 * 2) + if at % 2 == 1 { "\u{1}" } else { "" };
        report(
            &format!("Method/function failed. {nothing}"),
            &format!(
                "Invalid hexadecimal character \"{}\" at index {}.",
                all[at], index
            ),
        );
        return vec![];
    }
    let digit = |c: char| c.to_digit(16).unwrap_or(0) as u8;
    all.chunks(2)
        .map(|pair| digit(pair[0]) << 4 | digit(pair[1]))
        .collect()
}

/// The methods of a text. The arguments have the types they declare.
pub fn method(s: &str, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let a = Args(args);
    // The C++ methods take 32 bits.
    let int = |i: usize| -> Result<i64> { Ok(i64::from(a.int(i)? as i32)) };
    let int_or =
        |i: usize, default: i64| -> Result<i64> { Ok(i64::from(a.int_or(i, default)? as i32)) };
    let flag_or = |i: usize, default: bool| args.get(i).map_or(default, Value::truthy);
    let other = args.first().and_then(Value::as_text);
    let o = other.as_deref().unwrap_or_default();
    let other = |i: usize| args.get(i).and_then(Value::as_text);
    let found = |at: Option<usize>| Value::Int(at.map_or(-1, |at| at as i64));
    let case = match name.ends_with('n') || name.contains("nocase") {
        true => Case::Any,
        false => Case::Same,
    };
    let order = |by: Order| {
        let of = if case == Case::Any {
            chars::upper
        } else {
            |c| c
        };
        Value::Int(by(&chars(s), &chars(o), of) as i64)
    };
    // A character that a script gives as a number.
    let code = |i: usize| -> Result<Option<char>> {
        let code = a.int(i)? as u32;
        Ok(char::from_u32(code).filter(|c| *c != '\0'))
    };
    Ok(Some(match name {
        "length" => Value::Int(count_of(s) as i64),
        "is_empty" => Value::Bool(s.is_empty()),
        "hash" => Value::Int(super::hash::string(s).into()),
        "casecmp_to" | "nocasecmp_to" => order(compared),
        "naturalcasecmp_to" | "naturalnocasecmp_to" => order(natural),
        "filecasecmp_to" | "filenocasecmp_to" => order(file_order),
        "begins_with" => Value::Bool(s.starts_with(o)),
        "ends_with" => Value::Bool(s.ends_with(o)),
        "contains" => Value::Bool(!o.is_empty() && s.contains(o)),
        "containsn" => Value::Bool(search(&chars(s), &chars(o), 0, case, false).is_some()),
        "find" if args.len() == 1 || int(1)? == 0 => {
            let at = s.find(o).filter(|_| !o.is_empty());
            found(at.map(|at| count_of(&s[..at])))
        }
        "find" | "findn" => found(search(&chars(s), &chars(o), int_or(1, 0)?, case, false)),
        "rfind" | "rfindn" => found(search(&chars(s), &chars(o), int_or(1, -1)?, case, true)),
        "count" | "countn" => {
            let (all, what) = (chars(s), chars(o));
            let (from, to) = (int_or(1, 0)?, int_or(2, 0)?);
            let to = if to == 0 { all.len() as i64 } else { to };
            if what.is_empty() || from < 0 || to < 0 || from >= to {
                return Ok(Some(Value::Int(0)));
            }
            let part = part(&all, from, to - from);
            let (mut count, mut at) = (0, 0);
            while let Some(next) = search(part, &what, at as i64, case, false) {
                at = next + what.len();
                count += 1;
            }
            Value::Int(count)
        }
        "match" | "matchn" => Value::Bool(matches(s, o, name == "matchn")),
        "is_subsequence_of" | "is_subsequence_ofn" => {
            let case = if name.ends_with("fn") {
                Case::Any
            } else {
                Case::Same
            };
            let mut rest = o.chars();
            Value::Bool(
                s.chars()
                    .all(|c| rest.any(|other| same(&[c], &[other], case))),
            )
        }
        "bigrams" => strings(chars(s).windows(2).map(string))?,
        "similarity" => Value::Float(input::similarity(s, o).into()),
        "format" => {
            let values = args.first().cloned().unwrap_or_default();
            text(with_values(
                s,
                &values,
                &other(1).unwrap_or_else(|| "{_}".into()),
            )?)
        }
        "replace" => text(replaced(s, o, &other(1).unwrap_or_default())),
        "replacen" => match o.is_empty() {
            true => text(s),
            false => text(replaced_any_case(s, o, &other(1).unwrap_or_default())),
        },
        "replace_char" | "replace_chars" => {
            if a.int(1)? as u32 == 0 {
                return refused(
                    Some(text(s)),
                    "Condition \"p_with == 0\" is true. Returning: *this",
                    "`with` must not be the NUL character.",
                );
            }
            let keys = match name {
                "replace_char" => code(0)?.into_iter().collect(),
                _ => chars(o),
            };
            let changes = s.contains(keys.as_slice());
            let with = code(1)?;
            ensure!(
                with.is_some() || !changes,
                "a character that isn't valid in a String is unsupported"
            );
            text(s.replace(keys.as_slice(), &with.map(String::from).unwrap_or_default()))
        }
        "remove_char" => match code(0)? {
            Some(c) => text(s.replace(c, "")),
            None => text(s),
        },
        "remove_chars" => text(s.replace(chars(o).as_slice(), "")),
        "repeat" => {
            let count = int(0)?;
            if count < 0 {
                return refused(
                    Some(text("")),
                    "Condition \"p_count < 0\" is true. Returning: \"\"",
                    "Parameter count should be a positive number.",
                );
            }
            ensure!(
                s.len().saturating_mul(count as usize) <= MOST,
                "text too long"
            );
            text(s.repeat(count as usize))
        }
        "reverse" => text(s.chars().rev().collect::<String>()),
        "insert" => {
            let (all, place) = (chars(s), int(0)?);
            let what = other(1).unwrap_or_default();
            if place < 0 {
                return Ok(Some(text(s)));
            }
            let (head, tail) = all.split_at((place as usize).min(all.len()));
            text(format!("{}{what}{}", string(head), string(tail)))
        }
        "erase" => {
            let (from, count) = (int(0)?, int_or(1, 1)?);
            let refuse = |condition: &str, what: &str, n: i64, must: &str| {
                refused(
                    Some(text("")),
                    &format!("Condition \"{condition} < 0\" is true. Returning: \"\""),
                    &format!("Invalid {what} for `String.erase()`: {n}. {must} zero."),
                )
            };
            if from < 0 {
                let must = "Starting position must be positive or";
                return refuse("p_pos", "starting position", from, must);
            }
            if count < 0 {
                let must = "Character count must be positive or";
                return refuse("p_chars", "character count", count, must);
            }
            let all = chars(s);
            let head = &all[..(from as usize).min(all.len())];
            text(string(head) + &string(part(&all, from + count, -1)))
        }
        "capitalize" | "to_pascal_case" | "to_camel_case" => {
            let words = words(s);
            let words = trimmed(&words, true, true).split(' ').enumerate();
            let words = words.filter(|(_, word)| !word.is_empty()).map(|(i, word)| {
                match name == "to_camel_case" && i == 0 {
                    true => with_first(word, lower),
                    false => with_first(word, chars::upper),
                }
            });
            let words: Vec<_> = words.collect();
            text(words.join(if name == "capitalize" { " " } else { "" }))
        }
        "to_snake_case" => text(words(s).replace(' ', "_")),
        "to_kebab_case" => text(words(s).replace(' ', "-")),
        "split" => strings(split(s, o, flag_or(1, true), int_or(2, 0)?))?,
        "rsplit" => strings(split_from_end(s, o, flag_or(1, true), int_or(2, 0)?))?,
        "split_floats" => {
            let parts = match (s.is_empty(), o.is_empty()) {
                (true, _) => vec![],
                // The whole text is then the only part.
                (_, true) => vec![s.into()],
                _ => split(s, o, flag_or(1, true), 0),
            };
            let parts = parts.iter().map(|part| Value::Float(to_float(part)));
            ops::packed(T::PackedFloat64Array, parts.collect())?
        }
        "join" => {
            let parts = args.first().and_then(Value::items).unwrap_or_default();
            let parts: Vec<_> = parts.iter().map(Value::show).collect::<Result<_>>()?;
            text(parts.join(s))
        }
        "get_slice" => {
            let n = int(1)?;
            let slice = usize::try_from(n).ok().filter(|_| slices(s, o) > 0);
            // A text without the separator is whatever slice is asked.
            text(match slice {
                Some(_) if !s.contains(o) => s,
                Some(n) => s.split(o).nth(n).unwrap_or_default(),
                None => "",
            })
        }
        "get_slicec" => {
            let n = usize::try_from(int(1)?).ok();
            let slice = n.and_then(|n| match code(0) {
                Ok(Some(by)) => s.split(by).nth(n),
                _ => (n == 0).then_some(s),
            });
            text(slice.unwrap_or_default())
        }
        "get_slice_count" => Value::Int(slices(s, o) as i64),
        "to_upper" => text(upper(s)),
        "to_lower" => text(s.chars().map(lower).collect::<String>()),
        "left" | "right" => {
            let all = chars(s);
            let len = all.len() as i64;
            let n = int(0)?;
            let n = if n < 0 { len + n } else { n }.clamp(0, len) as usize;
            text(string(match name {
                "left" => &all[..n],
                _ => &all[all.len() - n..],
            }))
        }
        "substr" => text(string(part(&chars(s), int(0)?, int_or(1, -1)?))),
        "strip_edges" => text(trimmed(s, flag_or(0, true), flag_or(1, true))),
        "strip_escapes" => text(s.replace(|c: char| c < ' ', "")),
        "lstrip" => text(s.trim_start_matches(chars(o).as_slice())),
        "rstrip" => text(s.trim_end_matches(chars(o).as_slice())),
        "get_extension" => text(extension_start(s).map_or("", |dot| &s[dot + 1..])),
        "get_basename" => text(extension_start(s).map_or(s, |dot| &s[..dot])),
        "get_file" => text(&s[file_start(s)..]),
        "get_base_dir" => text(base_dir(s)),
        "path_join" => text(
            match s.is_empty() || s.ends_with('/') || o.starts_with('/') {
                true => format!("{s}{o}"),
                false => format!("{s}/{o}"),
            },
        ),
        "is_absolute_path" => Value::Bool(is_absolute(s)),
        "is_relative_path" => Value::Bool(!is_absolute(s)),
        "simplify_path" => text(simplified(s)),
        "unicode_at" => {
            let (at, length) = (int(0)?, count_of(s));
            let found = usize::try_from(at).ok().and_then(|at| s.chars().nth(at));
            match found {
                Some(c) => Value::Int(i64::from(u32::from(c))),
                None => refused(
                    Value::Int(0),
                    &format!("Index p_idx = {at} is out of bounds (length() = {length})."),
                    "",
                )?,
            }
        }
        "indent" => {
            let lines = s.split_inclusive('\n');
            let lines = lines.map(|line| match line {
                "\n" => line.into(),
                line => format!("{o}{line}"),
            });
            text(lines.collect::<String>())
        }
        "dedent" => text(dedented(s)),
        "md5_text" => hex(&md5::Md5::digest(s)),
        "sha1_text" => hex(&sha1::Sha1::digest(s)),
        "sha256_text" => hex(&sha2::Sha256::digest(s)),
        "md5_buffer" => bytes(md5::Md5::digest(s)),
        "sha1_buffer" => bytes(sha1::Sha1::digest(s)),
        "sha256_buffer" => bytes(sha2::Sha256::digest(s)),
        "xml_escape" => {
            let escaped = s
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            text(match a.flag(0) {
                true => escaped.replace('\'', "&apos;").replace('"', "&quot;"),
                false => escaped,
            })
        }
        "xml_unescape" => text(xml_unescaped(s)?),
        "uri_encode" => text(uri_encoded(s)),
        "uri_decode" => text(uri_decoded(s, true)),
        "uri_file_decode" => text(uri_decoded(s, false)),
        "c_escape" => text(escape(s)),
        "c_unescape" => {
            let escapes = [
                ("\\a", "\x07"),
                ("\\b", "\x08"),
                ("\\f", "\x0c"),
                ("\\n", "\n"),
                ("\\r", "\r"),
                ("\\t", "\t"),
                ("\\v", "\x0b"),
                ("\\'", "'"),
                ("\\\"", "\""),
                ("\\\\", "\\"),
            ];
            let unescaped = escapes.iter();
            text(unescaped.fold(s.to_string(), |s, (from, to)| s.replace(from, to)))
        }
        "json_escape" => {
            let escaped = s.chars().map(|c| match c {
                '\x07' | '\'' => c.into(),
                c => escape(c.encode_utf8(&mut [0; 4])),
            });
            text(escaped.collect::<String>())
        }
        "validate_node_name" => text(s.replace(['.', ':', '@', '/', '"', '%'], "_")),
        "validate_filename" => text(trimmed(s, true, true).replace(NOT_IN_FILES, "_")),
        "is_valid_filename" => Value::Bool(is_file_name(s)),
        "is_valid_ascii_identifier" | "is_valid_identifier" => Value::Bool(
            !s.is_empty()
                && !s.starts_with(|c: char| c.is_ascii_digit())
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        ),
        "is_valid_unicode_identifier" => {
            let mut all = s.chars();
            Value::Bool(
                all.next().is_some_and(chars::starts_identifier)
                    && all.all(chars::continues_identifier),
            )
        }
        "is_valid_int" => {
            let digits = unsigned(s);
            Value::Bool(!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
        }
        "is_valid_float" => Value::Bool(is_float(s)),
        "is_valid_hex_number" => {
            let digits = match a.flag(0) {
                true => unsigned(s).strip_prefix("0x").unwrap_or_default(),
                false => unsigned(s),
            };
            Value::Bool(!digits.is_empty() && digits.chars().all(|c| c.is_ascii_hexdigit()))
        }
        "is_valid_html_color" => {
            let digits = s.strip_prefix('#').unwrap_or(s);
            let hex = digits.chars().all(|c| c.is_ascii_hexdigit());
            Value::Bool(hex && matches!(digits.len(), 3 | 4 | 6 | 8))
        }
        "is_valid_ip_address" => Value::Bool(match count_of(s) {
            ..40 if s.contains(':') => is_ipv6(s),
            ..16 => is_ipv4(s),
            _ => false,
        }),
        "to_int" => Value::Int(to_int(s)),
        "to_float" => Value::Float(to_float(s)),
        "hex_to_int" => Value::Int(to_int_in(s, 16)),
        "bin_to_int" => Value::Int(to_int_in(s, 2)),
        "lpad" | "rpad" => {
            let fill = other(1).unwrap_or_else(|| " ".into());
            let padding = padding(s, int(0)?, &fill)?;
            text(match name {
                "lpad" => padding + s,
                _ => s.to_string() + &padding,
            })
        }
        "pad_decimals" | "pad_zeros" => {
            let digits = int(0)?;
            ensure!(digits <= MOST as i64, "text too long");
            text(match name {
                "pad_decimals" => padded_decimals(s, digits),
                _ => padded_zeros(s, digits),
            })
        }
        "trim_prefix" => text(s.strip_prefix(o).unwrap_or(s)),
        "trim_suffix" => text(s.strip_suffix(o).unwrap_or(s)),
        "to_ascii_buffer" => bytes(latin1(s, false)),
        "to_utf8_buffer" => bytes(s.bytes()),
        "to_utf16_buffer" => bytes(s.encode_utf16().flat_map(u16::to_le_bytes)),
        "to_wchar_buffer" if cfg!(windows) => return method(s, "to_utf16_buffer", args),
        "to_utf32_buffer" | "to_wchar_buffer" => {
            bytes(s.chars().flat_map(|c| u32::from(c).to_le_bytes()))
        }
        "to_multibyte_char_buffer" => bytes(multibyte::encode(o, s)?),
        "hex_decode" => bytes(hex_decoded(s)),
        _ => return Ok(None),
    }))
}

pub fn static_method(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let a = Args(args);
    Ok(Some(text(match name {
        "num" => {
            let n = args.first().map_or(Ok(0.), Value::to_float)?;
            match a.int_or(1, -1)? as i32 {
                ..0 => rtos(n),
                decimals => num(n, decimals.min(32)),
            }
        }
        "num_scientific" => {
            let n = args.first().map_or(Ok(0.), Value::to_float)?;
            if n.is_finite() {
                grisu::text_of(n, false)
            } else {
                num(n, 0)
            }
        }
        "num_int64" | "num_uint64" => {
            let n = a.int(0)?;
            let (n, negative) = match name {
                "num_int64" => (n.unsigned_abs(), n < 0),
                _ => (n as u64, false),
            };
            in_base(n, negative, i64::from(a.int_or(1, 10)? as i32), a.flag(2))?
        }
        "chr" => chr(a.int(0)?),
        "humanize_size" => {
            let size = a.int(0)? as u64;
            let (mut unit, mut magnitude) = (1u64, 0);
            while magnitude < 6 && size > unit * 1024 {
                unit *= 1024;
                magnitude += 1;
            }
            if magnitude == 0 {
                format!("{size} B")
            } else {
                let digits = match size / unit {
                    ..100 => 2,
                    100..1024 => 1,
                    _ => 0,
                };
                let suffix = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"][magnitude - 1];
                let size = rtos(size as f64 / unit as f64);
                format!("{} {suffix}", padded_decimals(&size, digits))
            }
        }
        _ => return Ok(None),
    })))
}

/// A NodePath of this text, without the slashes and colons that mean nothing.
pub fn path(s: &str) -> Value {
    let (names, subnames) = s.split_once(':').unwrap_or((s, ""));
    let names: Vec<_> = names.split('/').filter(|name| !name.is_empty()).collect();
    let subnames = subnames.strip_suffix(':').unwrap_or(subnames);
    let has_subnames = !subnames.is_empty();
    if has_subnames && subnames.split(':').any(str::is_empty) || subnames == ":" {
        report(&format!("Invalid NodePath '{s}'."), "");
        return Value::Path("".into());
    }
    let root = if s.starts_with('/') { "/" } else { "" };
    let colon = if has_subnames { ":" } else { "" };
    Value::Path(format!("{root}{}{colon}{subnames}", names.join("/")).into())
}

/// `String.sprintf`, the `%` operator of strings.
pub fn format(f: &str, args: &[Value]) -> Result<String> {
    let fault = |why: &str| Err(faults::script(why));
    let mut used = vec![false; args.len()];
    let mut out = String::new();
    let (mut next, mut selected) = (0, None);
    let (mut width, mut decimals, mut in_decimals) = (0i32, 6i32, false);
    let (mut zeros, mut left, mut plus, mut unsigned) = (false, false, false, false);
    let mut in_format = false;
    for c in f.chars() {
        if !in_format {
            if c != '%' {
                out.push(c);
                continue;
            }
            in_format = true;
            (width, decimals, in_decimals, selected) = (0, 6, false, None);
            // `u` stays for the formats after.
            (zeros, left, plus) = (false, false, false);
            continue;
        }
        match c {
            '%' => {
                out.push('%');
                in_format = false;
                continue;
            }
            '-' => left = true,
            '+' => plus = true,
            'u' => unsigned = true,
            '0'..='9' => {
                let digit = c as i32 - '0' as i32;
                if in_decimals {
                    decimals = decimals.wrapping_mul(10).wrapping_add(digit);
                } else if digit != 0 || width != 0 {
                    width = width.wrapping_mul(10).wrapping_add(digit);
                } else if left {
                    warn("'0' flag ignored with '-' flag in string format");
                } else {
                    zeros = true;
                }
            }
            '$' => {
                if width > 0 {
                    selected = Some(width as usize - 1);
                }
                (width, zeros) = (0, false);
            }
            '.' if in_decimals => return fault("too many decimal points in format"),
            '.' => (in_decimals, decimals) = (true, 0),
            'd' | 'o' | 'x' | 'X' | 'f' | 'v' | 's' | 'c' | '*' => {
                let at = selected.unwrap_or(next);
                let Some(v) = args.get(at) else {
                    return fault("not enough arguments for format string");
                };
                let is_number = matches!(v, Value::Int(_) | Value::Float(_));
                let is_vector = matches!(v, Value::Math(t, _) if ops::vector(*t));
                // A number or a text in its width, with its sign.
                let pad = |s: String, sign: &str, zeros: bool| -> Result<String> {
                    let fill = if zeros { "0" } else { " " };
                    let fill = padding(&s, i64::from(width) - sign.len() as i64, fill)?;
                    Ok(match (left, zeros) {
                        (true, _) => format!("{sign}{s}{fill}"),
                        (_, true) => format!("{sign}{fill}{s}"),
                        _ => format!("{fill}{sign}{s}"),
                    })
                };
                let sign = |negative: bool| match (negative, plus) {
                    (true, _) => "-",
                    (_, true) => "+",
                    _ => "",
                };
                let real = |n: f64, sign: &str| {
                    let digits = num(n.abs(), decimals);
                    match n.is_finite() {
                        true => pad(padded_decimals(&digits, decimals.into()), sign, zeros),
                        // Spaces then come after the sign when zeros were asked.
                        false if zeros && !left => {
                            let room = i64::from(width) - sign.len() as i64;
                            Ok(format!("{sign}{}{digits}", padding(&digits, room, " ")?))
                        }
                        false => pad(digits, sign, false),
                    }
                };
                match c {
                    'd' | 'o' | 'x' | 'X' | 'f' if !is_number => {
                        return fault("a number is required");
                    }
                    'f' => {
                        let n = v.to_float()?;
                        out += &real(n, sign(n.is_sign_negative()))?;
                    }
                    'd' | 'o' | 'x' | 'X' => {
                        let n = v.to_int()?;
                        let small = (i64::from(i32::MIN)..0).contains(&n);
                        let magnitude = match (unsigned, c) {
                            (true, 'x' | 'X') if small => u64::from(n as u32),
                            (true, _) => n as u64,
                            _ => n.unsigned_abs(),
                        };
                        let digits = match c {
                            'd' => magnitude.to_string(),
                            'o' => format!("{magnitude:o}"),
                            'x' => format!("{magnitude:x}"),
                            _ => format!("{magnitude:X}"),
                        };
                        out += &pad(digits, sign(n < 0 && !unsigned), zeros)?;
                    }
                    'v' => {
                        let Some(parts) = v.components().filter(|_| is_vector) else {
                            return fault("%v requires a vector type (Vector2/3/4/2i/3i/4i)");
                        };
                        let parts = parts
                            .iter()
                            .map(|n| real(*n, if *n < 0. { "-" } else { "" }));
                        let parts: Vec<_> = parts.collect::<Result<_>>()?;
                        out += &format!("({})", parts.join(", "));
                    }
                    's' => out += &pad(v.show()?, "", false)?,
                    'c' => {
                        let s = match v {
                            Value::Int(_) | Value::Float(_) => {
                                let n = v.to_int()?;
                                match n as i32 {
                                    ..0 => {
                                        return fault("unsigned integer is lower than minimum");
                                    }
                                    0xd800..=0xdfff => {
                                        return fault(
                                            "unsigned integer is invalid Unicode character",
                                        );
                                    }
                                    0x11_0000.. => {
                                        return fault("unsigned integer is greater than maximum");
                                    }
                                    _ => chr(n),
                                }
                            }
                            Value::Str(s) if count_of(s) == 1 => s.to_string(),
                            _ => {
                                return fault("%c requires number or single-character string");
                            }
                        };
                        out += &pad(s, "", false)?;
                    }
                    _ => {
                        if !is_number && !is_vector {
                            return fault("* wants number or vector");
                        }
                        let size = if is_number { v.to_int()? as i32 } else { 0 };
                        match in_decimals {
                            true => decimals = size,
                            false => width = size,
                        }
                    }
                }
                if selected.is_none() {
                    next += 1;
                }
                used[at] = true;
                in_format = c == '*';
            }
            _ => return fault("unsupported format character"),
        }
    }
    if in_format {
        return fault("incomplete format");
    }
    if used.contains(&false) {
        return fault("not all arguments converted during string formatting");
    }
    Ok(out)
}

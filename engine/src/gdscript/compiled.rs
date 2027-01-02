//! The scripts of exported games: `GDScriptTokenizerBuffer`, in
//! `modules/gdscript/gdscript_tokenizer_buffer.cpp`. An export keeps the tokens of a
//! script and the lines they are on. This writes a source that has the same ones.
use super::{
    compression::{ZSTD, decompress_block},
    marshalls,
    value::Value,
};
use anyhow::{Context, Result, bail, ensure};
use gdsyntax::literal::float_value;
use std::collections::HashMap;

const VERSION: u32 = 101;
/// Most of a script that Godot would have to hold.
const MOST: usize = 1 << 28;
const HIDDEN: u8 = 0xb6;

const ANNOTATION: usize = 1;
const IDENTIFIER: usize = 2;
const LITERAL: usize = 3;
/// What each token writes, in the order of `GDScriptTokenizer::Token::Type`. None
/// are never in a script, or stand for an error in its source.
#[rustfmt::skip]
const TOKENS: [&str; 100] = [
    "", "", "", "", "<", "<=", ">", ">=", "==", "!=", "and", "or", "not", "&&", "||", "!",
    "&", "|", "~", "^", "<<", ">>", "+", "-", "*", "**", "/", "%", "=", "+=", "-=", "*=", "**=",
    "/=", "%=", "<<=", ">>=", "&=", "|=", "^=", "if", "elif", "else", "for", "while", "break",
    "continue", "pass", "return", "match", "when", "as", "assert", "await", "breakpoint", "class",
    "class_name", "const", "enum", "extends", "func", "in", "is", "namespace", "preload", "self",
    "signal", "static", "super", "trait", "var", "void", "yield", "[", "]", "{", "}", "(", ")",
    ",", ";", ".", "..", "...", ":", "$", "->", "_", "", "", "", "PI", "TAU", "INF", "NAN",
    "<<<<<<<", "`", "?", "", "",
];

fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8]> {
    input.split_off(..len).context("the file is truncated")
}
fn word(input: &mut &[u8]) -> Result<u32> {
    Ok(u32::from_le_bytes(take(input, 4)?.try_into()?))
}

/// The source of a compiled script.
pub fn source(bytes: &[u8]) -> Result<String> {
    let mut header = bytes;
    ensure!(
        take(&mut header, 4)? == b"GDSC",
        "it isn't a compiled script"
    );
    let version = word(&mut header)?;
    ensure!(
        version == VERSION,
        "Binary GDScript is not compatible with this engine version: it has the version \
         {version} of its format, not {VERSION}"
    );
    let size = word(&mut header)? as usize;
    ensure!(size <= MOST, "a compiled script of {size} bytes");
    if size == 0 {
        return write(header);
    }
    let contents = decompress_block(header, size, ZSTD)?;
    write(&contents.context("Error decompressing GDScript tokenizer buffer.")?)
}

fn write(mut input: &[u8]) -> Result<String> {
    let input = &mut input;
    let [names, values, lines, tokens] = [word(input)?, word(input)?, word(input)?, word(input)?];
    let mut identifiers = vec![];
    for _ in 0..names {
        let len = word(input)? as usize;
        let hidden = take(input, len.checked_mul(4).context("the file is truncated")?)?;
        let name: Option<String> = (hidden.as_chunks::<4>().0.iter())
            .map(|c| char::from_u32(u32::from_le_bytes(c.map(|b| b ^ HIDDEN))))
            .collect();
        identifiers.push(name.context("an identifier isn't text")?);
    }
    let mut constants = vec![];
    for _ in 0..values {
        let (value, len) = marshalls::decode(input, false)?.context("a constant can't be read")?;
        take(input, len)?;
        constants.push(literal(&value)?);
    }
    // The tokens that start a line, which ends a statement outside of brackets.
    let mut starts = HashMap::new();
    for _ in 0..lines {
        starts.insert(word(input)?, (word(input)?, 1));
    }
    for _ in 0..lines {
        let (token, column) = (word(input)?, word(input)?);
        starts.get_mut(&token).context("a column without a line")?.1 = column;
    }

    let mut out = String::new();
    let mut line = 1;
    for index in 0..tokens {
        let first = *input.first().context("the file is truncated")?;
        let kind = match first & 0x80 {
            0 => u32::from(take(input, 1)?[0]),
            _ => word(input)?,
        };
        let on = word(input)?;
        let (kind, item) = ((kind & 0x7f) as usize, (kind >> 8) as usize);
        let name = |names: &[String]| {
            let name = names.get(item).cloned();
            name.context("a token without its text")
        };
        let text = match kind {
            ANNOTATION | IDENTIFIER => name(&identifiers)?,
            LITERAL => name(&constants)?,
            _ => TOKENS.get(kind).copied().unwrap_or_default().to_owned(),
        };
        ensure!(!text.is_empty(), "line {on} has an error in its source");
        ensure!(line <= on && on as usize <= MOST, "lines out of order");
        match starts.get(&index) {
            Some((_, column)) => {
                ensure!(line < on, "lines out of order");
                ensure!((1..1 << 16).contains(column), "a column out of range");
                out.extend((line..on).map(|_| '\n'));
                out.extend((1..*column).map(|_| ' '));
            }
            None if index == 0 => out.extend((line..on).map(|_| '\n')),
            // After a backslash, or a string of many lines.
            None => {
                out.extend((line..on).map(|_| " \\\n"));
                out.push(' ');
            }
        }
        line = on;
        out.push_str(&text);
    }
    ensure!(input.is_empty(), "bytes after the last token");
    out.push('\n');
    Ok(out)
}

/// What the source had for a constant, or as good.
fn literal(value: &Value) -> Result<String> {
    Ok(match value {
        Value::Nil => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => {
            float(*n).with_context(|| format!("the constant {n:?} is unsupported"))?
        }
        Value::Str(s) => quoted("", s),
        Value::Name(s) => quoted("&", s),
        Value::Path(s) => quoted("^", s),
        _ => bail!("a constant of a script can't be a {:?}", value.kind()),
    })
}

fn quoted(prefix: &str, s: &str) -> String {
    let mut out = format!("{prefix}\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            // Lines are counted, and marks that turn the direction of text refused.
            c if c.is_control() || matches!(c, '\u{2000}'..='\u{206f}') => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Digits that Godot reads as this number: it rounds twice, so the shortest ones can
/// give another.
fn float(n: f64) -> Option<String> {
    if n.is_infinite() {
        return Some(if n < 0. { "-1e999" } else { "1e999" }.into());
    }
    let same = |text: &String| float_value(text).is_some_and(|v| v.to_bits() == n.to_bits());
    // The number with each count of digits, then those around it.
    let written = |digits: usize, by: i64| {
        let text = format!("{n:.digits$e}");
        let (mantissa, exponent) = text.split_once('e')?;
        let mantissa = mantissa.replace('.', "").parse::<i64>().ok()? + by;
        let exponent = exponent.parse::<i64>().ok()? - digits as i64;
        let sign = if n.is_sign_negative() && mantissa == 0 {
            "-"
        } else {
            ""
        };
        Some(format!("{sign}{mantissa}.e{exponent}"))
    };
    let near = (0..2000).map(|i| if i % 2 == 0 { i / 2 } else { -(i / 2) - 1 });
    let around = near.flat_map(|by| (14..18).map(move |digits| (digits, by)));
    (0..18)
        .map(|digits| (digits, 0))
        .chain(around)
        .filter_map(|(digits, by)| written(digits, by))
        .find(same)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_refused() {
        // `extends Node` on the first line, and `pass` on the third.
        let mut bytes = b"GDSC".to_vec();
        let words = |bytes: &mut Vec<u8>, words: &[u32]| {
            bytes.extend(words.iter().flat_map(|w| w.to_le_bytes()));
        };
        words(&mut bytes, &[VERSION, 0, 1, 0, 1, 3, 4]);
        for c in "Node".chars() {
            words(&mut bytes, &[c as u32 ^ 0xb6b6_b6b6]);
        }
        words(&mut bytes, &[2, 3, 2, 1]);
        let token = |text| TOKENS.iter().position(|t| *t == text).unwrap() as u32 | 0x80;
        words(&mut bytes, &[token("extends"), 1, 2 | 0x80, 1]);
        words(&mut bytes, &[token("pass"), 3]);
        assert_eq!(source(&bytes).unwrap(), "extends Node\n\npass\n");
        for end in 0..bytes.len() {
            assert!(source(&bytes[..end]).is_err(), "accepted {end} bytes");
        }
        bytes[4] = 100;
        let e = source(&bytes).unwrap_err().to_string();
        assert!(e.contains("not compatible with this engine version"), "{e}");
    }

    #[test]
    fn a_number_is_read_again_as_it_was() {
        for n in [
            0.,
            -0.,
            0.1,
            1e300,
            -2.5e-7,
            1234567.,
            1e22,
            f64::INFINITY,
            0.30000000000000004,
            f64::MAX,
            1. / 1e300,
            1.5 / 1e290 / 10.,
        ] {
            let text = float(n).unwrap();
            assert_eq!(float_value(&text).unwrap().to_bits(), n.to_bits(), "{text}");
        }
    }
}

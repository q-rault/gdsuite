//! Values from their text, for `str_to_var`: `VariantParser`, in
//! `core/variant/variant_parser.cpp`. Text that isn't a value gives null, without a word.
use super::{
    classdb, colors, marshalls, ops, resource, scalars, strings, system,
    value::{Arr, Dict, Value, array, components, math, packed_element, packed_ints, rows, text},
    vectors, vm,
    writer::from_base64,
};
use anyhow::{Result, bail, ensure};
use gdanalyzer::types::{DataType, VariantType as T};
use std::rc::Rc;

/// `str_to_var`.
pub fn str_to_var(s: &str) -> Result<Value> {
    let mut reader = Reader::new(s.chars().collect(), false);
    let token = reader.token()?;
    let closes = matches!(&token, Token::Name(name) if CLOSED_LATE.contains(&&**name));
    let value = marshalls::or_told(reader.value(token))?;
    let unclosed = reader.unclosed.take().filter(|_| closes);
    Ok(value.or(unclosed).unwrap_or_default())
}

use marshalls::Stop;
/// What Godot gives even without the parenthesis that would end it.
const CLOSED_LATE: [&str; 4] = ["NodePath", "RID", "Signal", "Callable"];
/// Text that isn't a value.
type Step<V> = Result<V, Stop>;

#[derive(Clone, PartialEq)]
enum Token {
    Mark(char),
    Name(String),
    Text(String),
    /// A number, a color or a StringName.
    Plain(Plain),
    End,
    Wrong,
}
#[derive(Clone)]
enum Plain {
    Number(Value),
    Other(Value),
}
impl PartialEq for Plain {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

pub struct Reader {
    text: Vec<char>,
    at: usize,
    /// A character read too far.
    saved: Option<char>,
    /// Whether something looked after the last character.
    ended: bool,
    /// The last value that `closed` was given.
    unclosed: Option<Value>,
    /// Whether the characters are the bytes of a file.
    is_file: bool,
    /// How many lines are before this one.
    pub line: i64,
    /// What is wrong, and its error.
    pub why: String,
    pub error: i64,
}

/// What a line of a configuration file is.
pub enum Entry {
    Section(String),
    Assign(String, Value),
    End,
}

const CORRUPT: i64 = 16;
const PARSE_ERROR: i64 = 43;

/// The numbers that have a name. That of -1 would be no number for Godot.
fn named(name: &str) -> Option<f64> {
    Some(match name {
        "inf" => f64::INFINITY,
        "-inf" | "inf_neg" => f64::NEG_INFINITY,
        "nan" => f64::NAN,
        _ => return None,
    })
}

impl Reader {
    fn new(text: Vec<char>, is_file: bool) -> Self {
        Self {
            text,
            at: 0,
            saved: None,
            ended: false,
            unclosed: None,
            is_file,
            line: 0,
            why: String::new(),
            error: PARSE_ERROR,
        }
    }
    pub fn of_text(s: &str) -> Self {
        Self::new(s.chars().collect(), false)
    }
    /// Godot takes the bytes of a file for characters, then reads only the texts
    /// between quotes and the names of sections as UTF-8.
    pub fn of_file(bytes: &[u8]) -> Self {
        Self::new(bytes.iter().copied().map(char::from).collect(), true)
    }

    /// Stops, and keeps why.
    fn fail<V>(&mut self, why: &str) -> Step<V> {
        self.why = why.into();
        Err(Stop::Told)
    }
    fn end_inside<V>(&mut self, what: &str) -> Step<V> {
        self.error = CORRUPT;
        self.fail(&format!("Unexpected EOF while parsing {what}"))
    }

    /// The next character, which is a zero at the end.
    fn next(&mut self) -> char {
        let c = self.text.get(self.at).copied();
        self.ended |= c.is_none();
        self.at += 1;
        c.unwrap_or('\0')
    }

    fn token(&mut self) -> Result<Token> {
        loop {
            let c = match self.saved.take().filter(|c| *c != '\0') {
                Some(c) => c,
                None => self.next(),
            };
            if c == '\0' {
                return Ok(Token::End);
            }
            return Ok(match c {
                '{' | '}' | '[' | ']' | '(' | ')' | ':' | ',' | '.' | '=' => Token::Mark(c),
                ';' => {
                    loop {
                        match self.next() {
                            '\0' if self.ended => return Ok(Token::End),
                            '\n' => break,
                            _ => {}
                        }
                    }
                    self.line += 1;
                    continue;
                }
                '\n' => {
                    self.line += 1;
                    continue;
                }
                '#' => {
                    let mut code = String::from(c);
                    let after = loop {
                        match self.next() {
                            '\0' if self.ended => return Ok(Token::End),
                            c if c.is_ascii_hexdigit() => code.push(c),
                            c => break c,
                        }
                    };
                    self.saved = Some(after);
                    let color = vectors::value(T::Color, colors::html(&code)?);
                    Token::Plain(Plain::Other(color))
                }
                '@' | '&' => match self.next() {
                    '"' => match self.string() {
                        Some(s) => Token::Plain(Plain::Other(Value::Name(s.into()))),
                        None => Token::Wrong,
                    },
                    _ => self.wrong("Expected '\"' after '&'"),
                },
                '"' => self.string().map_or(Token::Wrong, Token::Text),
                c if c <= ' ' => continue,
                c => self.word(c),
            });
        }
    }

    /// What `get_token` gives with an error, which its callers can replace.
    fn wrong(&mut self, why: &str) -> Token {
        self.why = why.into();
        Token::Wrong
    }
    /// A token that has to be one.
    fn sure(&mut self) -> Step<Token> {
        match self.token()? {
            Token::Wrong => Err(Stop::Told),
            token => Ok(token),
        }
    }

    /// A number or a name.
    fn word(&mut self, first: char) -> Token {
        let mut word = String::new();
        let mut c = first;
        if c == '-' {
            word.push(c);
            c = self.next();
        }
        if c.is_ascii_digit() {
            let (mut is_float, mut has_exponent, mut signed, mut begun) =
                (false, false, false, false);
            loop {
                match c {
                    '0'..='9' => begun = has_exponent,
                    '.' if !is_float => is_float = true,
                    'e' | 'E' if !has_exponent => (is_float, has_exponent) = (true, true),
                    '-' | '+' if has_exponent && !signed && !begun => signed = true,
                    _ => break,
                }
                word.push(c);
                c = self.next();
            }
            self.saved = Some(c);
            return Token::Plain(Plain::Number(match is_float {
                true => Value::Float(strings::to_float(&word)),
                false => Value::Int(strings::to_int(&word)),
            }));
        }
        if !(c.is_ascii_alphabetic() || c == '_') {
            return self.wrong("Unexpected character");
        }
        while c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            c = self.next();
        }
        self.saved = Some(c);
        Token::Name(word)
    }

    /// What follows a quote, or nothing when it doesn't end or has half of a pair.
    fn string(&mut self) -> Option<String> {
        match self.characters() {
            Ok(s) if self.is_file => Some(strings::from_utf8(&strings::latin1(&s, true))),
            Ok(s) => Some(s),
            Err(why) => {
                self.why = why.into();
                None
            }
        }
    }
    fn characters(&mut self) -> Result<String, &'static str> {
        const UNTERMINATED: &str = "Unterminated string";
        const LEAD: &str = "Invalid UTF-16 sequence in string, unpaired lead surrogate";
        let mut out = String::new();
        let mut lead = 0;
        loop {
            let c = match self.next() {
                '\0' => return Err(UNTERMINATED),
                '"' if lead == 0 => return Ok(out),
                '"' => return Err(LEAD),
                '\\' => match self.next() {
                    '\0' => return Err(UNTERMINATED),
                    'b' => 8,
                    't' => 9,
                    'n' => 10,
                    'f' => 12,
                    'r' => 13,
                    c @ ('u' | 'U') => {
                        let mut code = 0;
                        for _ in 0..if c == 'U' { 6 } else { 4 } {
                            let digit = match self.next() {
                                '\0' => return Err(UNTERMINATED),
                                c => c.to_digit(16),
                            };
                            code = code << 4 | digit.ok_or("Malformed hex constant in string")?;
                        }
                        code
                    }
                    c => u32::from(c),
                },
                // Only an escape can be the second half.
                _ if lead != 0 => return Err(LEAD),
                c => {
                    self.line += i64::from(c == '\n');
                    out.push(c);
                    continue;
                }
            };
            match c & 0xffff_fc00 {
                0xd800 if lead == 0 => lead = c,
                0xdc00 if lead != 0 => {
                    let c = ((lead - 0xd800) << 10) + (c - 0xdc00) + 0x10000;
                    out.extend(char::from_u32(c));
                    lead = 0;
                }
                0xdc00 => {
                    return Err("Invalid UTF-16 sequence in string, unpaired trail surrogate");
                }
                0xd800 => return Err(LEAD),
                _ if lead != 0 => return Err(LEAD),
                _ => out += &strings::chr(c.into()),
            }
        }
    }

    fn expect(&mut self, mark: char) -> Step<()> {
        self.expect_in(mark, "")
    }
    fn expect_in(&mut self, mark: char, place: &str) -> Step<()> {
        match self.token()? == Token::Mark(mark) {
            true => Ok(()),
            false => self.fail(&format!("Expected '{mark}'{place}")),
        }
    }

    /// A value that is there before the parenthesis that ends it.
    fn closed(&mut self, value: Value) -> Step<Value> {
        self.unclosed = Some(value.clone());
        self.expect(')').map(|()| value)
    }
    /// The numbers up to a parenthesis, from this token on.
    fn numbers(&mut self, mut token: Token, wrong: &str) -> Step<Vec<Value>> {
        let mut found = vec![];
        if token == Token::Mark(')') {
            return Ok(found);
        }
        loop {
            found.push(match token {
                Token::Plain(Plain::Number(n)) => n,
                Token::Name(name) if let Some(n) = named(&name) => Value::Float(n),
                _ => return self.fail(wrong),
            });
            match self.token()? {
                Token::Mark(',') => token = self.token()?,
                Token::Mark(')') => return Ok(found),
                _ => return self.fail("Expected ',' or ')' in constructor"),
            }
        }
    }

    fn bytes(&mut self) -> Step<Value> {
        self.expect_in('(', " in constructor")?;
        let found = match self.token()? {
            Token::Text(s) => {
                let Some(bytes) = from_base64(&s) else {
                    return self.fail("Invalid base64-encoded string");
                };
                self.expect_in(')', " in constructor")?;
                return Ok(marshalls::from_raw(T::PackedByteArray, &bytes));
            }
            token @ (Token::Plain(Plain::Number(_)) | Token::Name(_) | Token::Mark(')')) => {
                self.numbers(token, "Expected number in constructor")?
            }
            _ => return self.fail("Expected base64 string, or list of numbers in constructor"),
        };
        let bytes = found.iter().map(|n| Ok(small(n)? & 0xff));
        let bytes = bytes.collect::<Result<Vec<_>>>()?;
        Ok(packed_ints(T::PackedByteArray, bytes))
    }

    fn strings(&mut self) -> Step<Value> {
        self.expect('(')?;
        let mut found = vec![];
        loop {
            if !found.is_empty() {
                match self.token()? {
                    Token::Mark(',') => {}
                    Token::Mark(')') => break,
                    _ => return self.fail("Expected ',' or ')'"),
                }
            }
            match self.token()? {
                Token::Mark(')') => break,
                Token::Text(s) => found.push(text(s)),
                _ => return self.fail("Expected string"),
            }
        }
        Ok(array(found).cast(T::PackedStringArray)?)
    }

    fn array(&mut self) -> Step<Value> {
        let mut found = vec![];
        let mut needs_comma = false;
        loop {
            if self.ended {
                return self.end_inside("array");
            }
            match self.sure()? {
                Token::Mark(']') => return Ok(array(found)),
                Token::Mark(',') if needs_comma => needs_comma = false,
                _ if needs_comma => return self.fail("Expected ','"),
                token => {
                    found.push(self.value(token)?);
                    needs_comma = true;
                }
            }
        }
    }

    /// Pairs up to this mark. An object has them like a dictionary.
    fn pairs(
        &mut self,
        end: char,
        set: &mut dyn FnMut(Value, Value) -> Step<()>,
        key: fn(&mut Self, Token) -> Step<Value>,
    ) -> Step<()> {
        let what = match end {
            ')' => "Object()",
            _ => "dictionary",
        };
        let mut needs_comma = false;
        loop {
            if self.ended {
                return self.end_inside(what);
            }
            let token = self.sure()?;
            if token == Token::Mark(end) {
                return Ok(());
            }
            if needs_comma {
                if token != Token::Mark(',') {
                    return self.fail("Expected '}' or ','");
                }
                needs_comma = false;
                continue;
            }
            let key = key(self, token)?;
            if self.sure()? != Token::Mark(':') {
                return self.fail("Expected ':'");
            }
            if self.ended {
                return self.end_inside(what);
            }
            let token = self.sure()?;
            set(key, self.value(token)?)?;
            needs_comma = true;
        }
    }
    fn dictionary(&mut self) -> Step<Rc<Dict>> {
        let found = Rc::new(Dict::default());
        let mut set = |key, value| Ok(found.set(key, value)?);
        self.pairs('}', &mut set, Self::value)?;
        Ok(found)
    }

    /// `Object(Class,"property":value)`.
    fn object(&mut self) -> Step<Value> {
        self.expect('(')?;
        let Token::Name(class) = self.token()? else {
            return self.fail("Expected identifier with type of object");
        };
        let made = classdb::call("instantiate", &[Value::Name(class.as_str().into())])?;
        let Value::Object(object) = &made else {
            return self.fail(&format!("Can't instantiate Object() of type '{class}'"));
        };
        self.expect_in(',', " after object type")?;
        let mut set = |key: Value, value: Value| {
            let key = key.to_text()?;
            match (&*key, &value) {
                ("script", Value::Class(_)) => marshalls::set_script(object, &value)?,
                _ => resource::assign(object, &key, value)?,
            }
            Ok(())
        };
        self.pairs(')', &mut set, |reader, token| match token {
            Token::Text(s) => Ok(text(s)),
            _ => reader.fail("Expected property name as string"),
        })?;
        Ok(made)
    }

    /// `Resource("uid://...", "res://...")`, or one of the two.
    fn resource(&mut self) -> Step<Value> {
        let Token::Text(first) = self.token()? else {
            return self.fail("Expected string as argument for Resource()");
        };
        let (mut uid, mut path) = match first.starts_with("uid://") {
            true => (first, String::new()),
            false => (String::new(), first),
        };
        let mut token = self.token()?;
        if token == Token::Mark(',') {
            let Token::Text(other) = self.token()? else {
                return self.fail("Expected string in Resource reference");
            };
            let (slot, kind) = match other.starts_with("uid://") {
                true => (&mut uid, "uid://"),
                false => (&mut path, "non-uid"),
            };
            if !slot.is_empty() {
                return self.fail(&format!("Two {kind} paths in one Resource reference"));
            }
            *slot = other;
            token = self.token()?;
        }
        let known = (uid.strip_prefix("uid://"))
            .and_then(crate::project::uid)
            .and_then(system::with_uid);
        let mut found = Value::Nil;
        for path in known.iter().chain(Some(&path)) {
            if !found.truthy() && !path.is_empty() {
                found = vm::load_or_null(path)?;
            }
        }
        if !found.truthy() {
            let why = format!("Can't load resource at path: {path} with uid: {uid}");
            return self.fail(&why);
        }
        match token == Token::Mark(')') {
            true => Ok(found),
            false => self.fail("Expected ')'"),
        }
    }

    /// The type of the elements of a container, and the mark after it. A name that
    /// isn't a type stands for any.
    fn element(&mut self, after: char, role: &str) -> Step<Option<DataType>> {
        let Token::Name(name) = self.token()? else {
            return self.fail(&format!("Expected type identifier{role}"));
        };
        let any = Value::Empty(T::Object);
        let of = |t: T, class: &str, script: &Value| {
            let (t, class) = (Value::Int(t as i64), Value::Name(class.into()));
            ops::element(&t, &class, script).map(Some)
        };
        let found = match T::from_name(&name).filter(|t| *t != T::Nil) {
            Some(t) => of(t, "", &any)?,
            None if matches!(&*name, "Resource" | "SubResource" | "ExtResource") => {
                match self.token()? {
                    Token::Mark('(') => match self.resource()? {
                        script @ Value::Class(_) => of(T::Object, "", &script)?,
                        _ => None,
                    },
                    token if name == "Resource" && token == Token::Mark(after) => {
                        return Ok(of(T::Object, &name, &any)?);
                    }
                    _ => return self.fail("Expected '('"),
                }
            }
            None if classdb::exists(&name)? => of(T::Object, &name, &any)?,
            None => None,
        };
        self.expect_in(after, if after == ',' { " after key type" } else { "" })?;
        Ok(found)
    }

    fn value(&mut self, token: Token) -> Step<Value> {
        let name = match token {
            Token::Mark('{') => return Ok(Value::Dict(self.dictionary()?)),
            Token::Mark('[') => return self.array(),
            Token::Name(name) => name,
            Token::Text(s) => return Ok(text(s)),
            Token::Plain(Plain::Number(v) | Plain::Other(v)) => return Ok(v),
            token => {
                let name = match token {
                    Token::Mark(c) => format!("'{c}'"),
                    Token::End => "EOF".into(),
                    _ => "ERROR".into(),
                };
                return self.fail(&format!("Expected value, got '{name}'"));
            }
        };
        if let Some(n) = named(&name) {
            return Ok(Value::Float(n));
        }
        // The names that Godot 3 had.
        let today = match &*name {
            "Matrix32" => "Transform2D",
            "Quat" => "Quaternion",
            "Rect3" => "AABB",
            "Matrix3" => "Basis",
            "Transform" => "Transform3D",
            "PoolByteArray" | "ByteArray" => "PackedByteArray",
            "PackedIntArray" | "PoolIntArray" | "IntArray" => "PackedInt32Array",
            "PackedRealArray" | "PoolRealArray" | "FloatArray" => "PackedFloat32Array",
            "PoolStringArray" | "StringArray" => "PackedStringArray",
            "PoolVector2Array" | "Vector2Array" => "PackedVector2Array",
            "PoolVector3Array" | "Vector3Array" => "PackedVector3Array",
            "PoolVector4Array" | "Vector4Array" => "PackedVector4Array",
            "PoolColorArray" | "ColorArray" => "PackedColorArray",
            name => name,
        };
        Ok(match today {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "null" | "nil" => Value::Nil,
            "NodePath" => {
                self.expect('(')?;
                let Token::Text(s) = self.token()? else {
                    return self.fail("Expected string as argument for NodePath()");
                };
                self.closed(strings::path(&s))?
            }
            "RID" => {
                self.expect('(')?;
                match self.token()? {
                    Token::Mark(')') => Value::Empty(T::Rid),
                    Token::Plain(Plain::Number(n)) => {
                        self.closed(Value::rid(n.to_int()? as u64))?
                    }
                    _ => return self.fail("Expected number as argument or ')'"),
                }
            }
            "Signal" | "Callable" => {
                self.expect('(')?;
                self.closed(Value::Empty(match today {
                    "Signal" => T::Signal,
                    _ => T::Callable,
                }))?
            }
            "Object" => self.object()?,
            "Resource" | "SubResource" | "ExtResource" => {
                self.expect('(')?;
                self.resource()?
            }
            "Array" => {
                self.expect('[')?;
                let ty = self.element(']', "")?;
                self.expect('(')?;
                self.expect('[')?;
                let items = self.array()?;
                self.expect(')')?;
                let made = Arr {
                    ty: ty.map(Rc::new),
                    ..Default::default()
                };
                made.assign(&items)?;
                Value::Array(made.into())
            }
            "Dictionary" => {
                self.expect('[')?;
                let types = [
                    self.element(',', " for key")?,
                    self.element(']', " for value")?,
                ];
                self.expect('(')?;
                self.expect('{')?;
                let pairs = self.dictionary()?;
                self.expect(')')?;
                let made = Dict {
                    ty: (types.iter().any(Option::is_some))
                        .then(|| types.map(|ty| ty.unwrap_or_else(DataType::variant)).into()),
                    ..Default::default()
                };
                made.assign(&pairs)?;
                Value::Dict(made.into())
            }
            "PackedByteArray" => self.bytes()?,
            "PackedStringArray" => self.strings()?,
            known => match T::from_name(known) {
                Some(t) if components(t).is_some() || packed_element(t).0 != T::Nil => {
                    self.expect_in('(', " in constructor")?;
                    let first = self.token()?;
                    let numbers = self.numbers(first, "Expected float in constructor")?;
                    match made_of(t, &numbers)? {
                        Some(made) => made,
                        None => {
                            let size = components(t).map_or(0, |c| c.0);
                            let why = format!("Expected {size} arguments for constructor");
                            return self.fail(&why);
                        }
                    }
                }
                _ => return self.fail(&format!("Unexpected identifier '{name}'")),
            },
        })
    }

    /// `parse_tag_assign_eof` with simple tags, as `ConfigFile` reads.
    pub fn entry(&mut self) -> Result<Option<Entry>> {
        marshalls::or_told(self.section_or_value())
    }
    fn section_or_value(&mut self) -> Step<Entry> {
        let mut what = String::new();
        loop {
            let c = match self.saved.take().filter(|c| *c != '\0') {
                Some(c) => c,
                None => self.next(),
            };
            if self.ended {
                return Ok(Entry::End);
            }
            match c {
                ';' => {
                    while self.next() != '\n' {
                        if self.ended {
                            return Ok(Entry::End);
                        }
                    }
                    self.line += 1;
                }
                '[' if what.is_empty() => return self.section(),
                '"' => match self.string() {
                    Some(s) => what = s,
                    None => return Err(Stop::Told),
                },
                '=' => {
                    let token = self.token()?;
                    return Ok(Entry::Assign(what, self.value(token)?));
                }
                '\n' => self.line += 1,
                c if c > ' ' => what.push(c),
                _ => {}
            }
        }
    }
    fn section(&mut self) -> Step<Entry> {
        let mut name = String::new();
        let mut escapes = false;
        loop {
            let c = self.next();
            if self.ended {
                return self.fail("Unexpected EOF while parsing simple tag");
            }
            if c == ']' && !escapes {
                break;
            }
            escapes = c == '\\';
            name.push(c);
        }
        if self.is_file {
            name = strings::from_utf8(&strings::latin1(&name, true));
        }
        // `String::strip_edges`.
        Ok(Entry::Section(name.trim_matches(|c| c <= ' ').into()))
    }
}

/// `Variant::operator int32_t`.
pub fn small(n: &Value) -> Result<i64> {
    Ok(match n {
        Value::Float(f) => scalars::to_i32(*f).into(),
        n => i64::from(n.to_int()? as i32),
    })
}

/// A value of this type with these numbers, unless there are too many or too few.
fn made_of(t: T, numbers: &[Value]) -> Result<Option<Value>> {
    let of = |t: T, numbers: &[Value]| -> Result<Value> {
        let integers = components(t).is_some_and(|c| c.1);
        let parts = numbers.iter().map(|n| match integers {
            true => Ok(small(n)? as f64),
            false => Ok(f64::from(n.to_float()? as f32)),
        });
        let parts = parts.collect::<Result<Vec<_>>>()?;
        // Text has rows where values have columns.
        Ok(math(
            t,
            match t {
                T::Basis | T::Transform3D => rows(&parts),
                _ => parts,
            },
        ))
    };
    if let Some((size, _)) = components(t) {
        return match numbers.len() == size {
            true => of(t, numbers).map(Some),
            false => Ok(None),
        };
    }
    let (element, _) = packed_element(t);
    let items = match components(element) {
        // What is left over doesn't count.
        Some((size, _)) => (numbers.chunks_exact(size))
            .map(|n| of(element, n))
            .collect::<Result<Vec<_>>>()?,
        None => numbers.to_vec(),
    };
    ensure!(t != T::PackedStringArray, "expected numbers");
    if items.len() > 1 << 27 {
        bail!("too many numbers");
    }
    array(items).cast(t).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_becomes_a_value() {
        for (text, shown) in [
            ("1", "1"),
            ("-2.5e1 ", "-25.0"),
            ("[1, \"a\", ]", "[1, \"a\"]"),
            ("{\"a\": Vector2(1, 2)}", "{ \"a\": (1.0, 2.0) }"),
            ("Vector2(1)", "<null>"),
            ("[1", "<null>"),
            ("\"\\u00e9\\ud83d\\ude00\"", "é😀"),
            ("PackedByteArray(1, 257)", "[1, 1]"),
            // Godot doesn't see a color that ends the text.
            ("#ff0000", "<null>"),
        ] {
            assert_eq!(str_to_var(text).unwrap().show().unwrap(), shown, "{text}");
        }
    }
}

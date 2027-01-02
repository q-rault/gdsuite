//! JSON: `core/io/json.cpp`.
use super::{
    classdb,
    faults::{refused, report, warn},
    files, grisu,
    marshalls::{self, Stop},
    object::Obj,
    ops, reader, resource, saver, sorting, strings, system, typing,
    value::{Arr, Dict, Value, array, components, math, num, packed_element, text, typed},
    vm,
};
use anyhow::Result;
use gdanalyzer::types::{ALL_VARIANT_TYPES, DataType, TypeKind, VariantType as T};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const MAX_RECURSION: usize = 1024;
const OUT_OF_MEMORY: i64 = 6;
const PARSE_ERROR: i64 = 43;
type Step<V> = Result<V, Stop>;

thread_local! {
    static TOLD_OF_NAN: Cell<bool> = const { Cell::new(false) };
}

// ---- Writing ----

struct Writer<'a> {
    out: String,
    indent: &'a str,
    sorts: bool,
    precise: bool,
    /// The containers that hold the one being written.
    around: Vec<usize>,
}
impl Writer<'_> {
    fn line(&mut self, depth: usize) {
        if !self.indent.is_empty() {
            self.out.push('\n');
            self.out += &self.indent.repeat(depth);
        }
    }
    fn number(&mut self, n: f64) {
        self.out += &match n {
            f64::INFINITY => "1e99999".into(),
            f64::NEG_INFINITY => "-1e99999".into(),
            n if n.is_nan() => {
                if !TOLD_OF_NAN.replace(true) {
                    warn(
                        "`NaN` (\"Not a Number\") found in argument passed to JSON.stringify(). \
                         `NaN` cannot be represented in JSON, so the value has been replaced with \
                         `null`. This warning will not be printed for any later NaN occurrences.",
                    );
                }
                "null".into()
            }
            0. => "0.0".into(),
            n if self.precise => match grisu::text(n) {
                s if s.contains(['.', 'e']) => s,
                s => s + ".0",
            },
            n => num(n, (14 - n.abs().log10().floor() as i32).max(1)),
        };
    }
    fn quoted(&mut self, s: &str) -> Result<()> {
        let escaped = strings::method(s, "json_escape", &[])?.unwrap_or_default();
        self.out += &format!("\"{}\"", escaped.to_text()?);
        Ok(())
    }

    /// Tells whether a container can be written here, and not inside itself.
    fn enter(&mut self, address: usize, mark: &str) -> bool {
        if self.around.contains(&address) {
            self.out += &format!("\"{mark}\"");
            report(
                "Method/function failed.",
                "Converting circular structure to JSON.",
            );
            return false;
        }
        self.around.push(address);
        true
    }
    fn list(&mut self, items: &[Value], depth: usize) -> Result<()> {
        if items.is_empty() {
            self.out += "[]";
            return Ok(());
        }
        self.out.push('[');
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            self.line(depth + 1);
            self.value(item, depth + 1)?;
        }
        self.line(depth);
        self.out.push(']');
        Ok(())
    }
    fn value(&mut self, value: &Value, depth: usize) -> Result<()> {
        if depth > MAX_RECURSION {
            self.out += "...";
            report(
                "Method/function failed.",
                "JSON structure is too deep. Bailing.",
            );
            return Ok(());
        }
        match value {
            Value::Nil => self.out += "null",
            Value::Bool(b) => self.out += if *b { "true" } else { "false" },
            Value::Int(i) => self.out += &i.to_string(),
            Value::Float(f) => self.number(*f),
            Value::Packed(
                T::PackedInt32Array
                | T::PackedInt64Array
                | T::PackedFloat32Array
                | T::PackedFloat64Array
                | T::PackedStringArray,
                a,
            ) => {
                let items = a.items.borrow().clone();
                self.list(&items, depth)?;
            }
            Value::Array(a) => {
                if self.enter(a.items.address(), "[...]") {
                    let items = a.items.borrow().clone();
                    self.list(&items, depth)?;
                    self.around.pop();
                }
            }
            Value::Dict(d) => {
                if !self.enter(d.map.address(), "{...}") {
                    return Ok(());
                }
                let mut pairs: Vec<_> = d.map.borrow().values().cloned().collect();
                if self.sorts {
                    sorting::sort(&mut pairs, |(a, _), (b, _)| ops::order(a, b))?;
                }
                self.out.push('{');
                for (i, (key, value)) in pairs.iter().enumerate() {
                    if i > 0 {
                        self.out.push(',');
                    }
                    self.line(depth + 1);
                    self.value(&text(key.show()?), depth + 1)?;
                    self.out += if self.indent.is_empty() { ":" } else { ": " };
                    self.value(value, depth + 1)?;
                }
                if !pairs.is_empty() {
                    self.line(depth);
                }
                self.out.push('}');
                self.around.pop();
            }
            value => self.quoted(&value.show()?)?,
        }
        Ok(())
    }
}

pub fn stringify(value: &Value, indent: &str, sorts: bool, precise: bool) -> Result<String> {
    let mut writer = Writer {
        out: String::new(),
        indent,
        sorts,
        precise,
        around: vec![],
    };
    writer.value(value, 0)?;
    Ok(writer.out)
}

// ---- Reading ----

#[derive(PartialEq)]
enum Token {
    Mark(u8),
    Name(String),
    Text(String),
    Number(f64),
    End,
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    line: i64,
}
/// An error and its text.
type Parsed<V> = Result<V, (i64, String)>;
fn wrong<V>(why: &str) -> Parsed<V> {
    Err((PARSE_ERROR, why.into()))
}

impl Parser<'_> {
    /// The byte this far, or zero at the end.
    fn byte(&self, far: usize) -> u8 {
        self.text.get(self.at + far).copied().unwrap_or(0)
    }
    fn token(&mut self) -> Parsed<Token> {
        if self.text.is_empty() {
            return wrong("Unknown error getting token");
        }
        loop {
            match self.byte(0) {
                0 => return Ok(Token::End),
                mark @ (b'{' | b'}' | b'[' | b']' | b':' | b',') => {
                    self.at += 1;
                    return Ok(Token::Mark(mark));
                }
                b'"' => {
                    self.at += 1;
                    return self.string().map(Token::Text);
                }
                c if c <= b' ' => {
                    self.line += i64::from(c == b'\n');
                    self.at += 1;
                }
                b'-' | b'0'..=b'9' => {
                    let rest = self.text[self.at..].iter();
                    let size = rest
                        .take_while(|c| c.is_ascii_digit() || b"+-.eE".contains(c))
                        .count();
                    let digits = &self.text[self.at..self.at + size];
                    let digits = std::str::from_utf8(digits).unwrap_or_default();
                    let (number, size) = strings::strtod(digits);
                    self.at += size;
                    return Ok(Token::Number(number));
                }
                c if c.is_ascii_alphabetic() => {
                    let mut name = String::new();
                    while self.byte(0).is_ascii_alphabetic() {
                        name.push(self.byte(0).into());
                        self.at += 1;
                    }
                    return Ok(Token::Name(name));
                }
                _ => return wrong("Unexpected character"),
            }
        }
    }
    /// Four hexadecimal digits after a `\u`.
    fn code(&mut self) -> Parsed<u32> {
        let mut code = 0;
        for _ in 0..4 {
            let c = self.byte(0);
            if c == 0 {
                return wrong("Unterminated string");
            }
            let Some(digit) = char::from(c).to_digit(16) else {
                return wrong("Malformed hex constant in string");
            };
            code = code << 4 | digit;
            self.at += 1;
        }
        Ok(code)
    }
    fn string(&mut self) -> Parsed<String> {
        const LEAD: &str = "Invalid UTF-16 sequence in string, unpaired lead surrogate";
        let mut out = vec![];
        loop {
            let c = self.byte(0);
            self.at += 1;
            match c {
                0 => return wrong("Unterminated string"),
                b'"' => return Ok(String::from_utf8_lossy(&out).into()),
                b'\\' => {
                    let next = self.byte(0);
                    self.at += 1;
                    let c = match next {
                        0 => return wrong("Unterminated string"),
                        b'b' => '\x08',
                        b't' => '\t',
                        b'n' => '\n',
                        b'f' => '\x0c',
                        b'r' => '\r',
                        b'"' | b'\\' | b'/' => next.into(),
                        b'u' => {
                            let mut code = self.code()?;
                            if code & 0xfc00 == 0xd800 {
                                if (self.byte(0), self.byte(1)) != (b'\\', b'u') {
                                    return wrong(LEAD);
                                }
                                self.at += 2;
                                let trail = self.code()?;
                                if trail & 0xfc00 != 0xdc00 {
                                    return wrong(LEAD);
                                }
                                code = ((code - 0xd800) << 10) + (trail - 0xdc00) + 0x10000;
                            } else if code & 0xfc00 == 0xdc00 {
                                return wrong(
                                    "Invalid UTF-16 sequence in string, unpaired trail surrogate",
                                );
                            }
                            out.extend(strings::chr(code.into()).bytes());
                            continue;
                        }
                        _ => return wrong("Invalid escape sequence"),
                    };
                    out.extend(c.encode_utf8(&mut [0; 4]).bytes());
                }
                c => {
                    self.line += i64::from(c == b'\n');
                    out.push(c);
                }
            }
        }
    }

    fn value(&mut self, token: Token, depth: usize) -> Parsed<Value> {
        if depth > MAX_RECURSION {
            return Err((OUT_OF_MEMORY, "JSON structure is too deep".into()));
        }
        Ok(match token {
            Token::Mark(b'{') => self.object(depth + 1)?,
            Token::Mark(b'[') => self.array(depth + 1)?,
            Token::Name(name) => match &*name {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                "null" => Value::Nil,
                name => {
                    let why = format!("Expected 'true', 'false', or 'null', got '{name}'");
                    return wrong(&why);
                }
            },
            Token::Number(n) => Value::Float(n),
            Token::Text(s) => text(s),
            Token::Mark(c) => {
                return wrong(&format!("Expected value, got ''{}''", char::from(c)));
            }
            Token::End => return wrong("Expected value, got 'EOF'"),
        })
    }
    fn array(&mut self, depth: usize) -> Parsed<Value> {
        let mut found = vec![];
        let mut needs_comma = false;
        while self.at < self.text.len() {
            match self.token()? {
                Token::Mark(b']') => return Ok(array(found)),
                Token::Mark(b',') if needs_comma => needs_comma = false,
                _ if needs_comma => return wrong("Expected ','"),
                token => {
                    found.push(self.value(token, depth)?);
                    needs_comma = true;
                }
            }
        }
        wrong("Expected ']'")
    }
    fn object(&mut self, depth: usize) -> Parsed<Value> {
        let found = Dict::default();
        let mut needs_comma = false;
        while self.at < self.text.len() {
            let key = match self.token()? {
                Token::Mark(b'}') => return Ok(Value::Dict(found.into())),
                Token::Mark(b',') if needs_comma => {
                    needs_comma = false;
                    continue;
                }
                _ if needs_comma => return wrong("Expected '}' or ','"),
                Token::Text(key) => key,
                _ => return wrong("Expected key"),
            };
            if self.token()? != Token::Mark(b':') {
                return wrong("Expected ':'");
            }
            if self.at >= self.text.len() {
                break;
            }
            let token = self.token()?;
            found.insert(text(key), self.value(token, depth)?);
            needs_comma = true;
        }
        wrong("Expected '}'")
    }
}

/// The JSON object, which is a resource.
#[derive(Default)]
pub struct Json {
    data: RefCell<Value>,
    text: RefCell<Rc<str>>,
    why: RefCell<String>,
    line: Cell<i64>,
}
impl Json {
    pub fn data(&self) -> Value {
        self.data.borrow().clone()
    }
    pub fn set_data(&self, value: Value) {
        let old = self.data.replace(value);
        drop(old);
        self.text.replace("".into());
    }
    fn parse(&self, s: &str, keeps: bool) -> i64 {
        // A Godot text ends at its first zero.
        let mut parser = Parser {
            text: s.as_bytes(),
            at: 0,
            line: 0,
        };
        let parsed = (parser.token()).and_then(|token| parser.value(token, 0));
        let error = match parsed {
            Ok(value) => {
                let ended = parser.at >= s.len() || matches!(parser.token(), Ok(Token::End));
                let old = self.data.replace(if ended { value } else { Value::Nil });
                drop(old);
                if !ended {
                    self.why.replace("Expected 'EOF'".into());
                }
                if ended { 0 } else { PARSE_ERROR }
            }
            Err((error, why)) => {
                self.why.replace(why);
                error
            }
        };
        self.line.set(if error == 0 { 0 } else { parser.line });
        if keeps {
            self.text.replace(s.into());
        }
        error
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        Ok(Some(match (name, args) {
            ("parse", [s, rest @ ..]) => {
                let keeps = rest.first().is_some_and(Value::truthy);
                Value::Int(self.parse(&s.to_text()?, keeps))
            }
            ("get_data", []) => self.data(),
            ("set_data", [value]) => {
                self.set_data(value.clone());
                Value::Nil
            }
            ("get_parsed_text", []) => Value::Str(self.text.borrow().clone()),
            ("get_error_line", []) => Value::Int(self.line.get()),
            ("get_error_message", []) => text(&*self.why.borrow()),
            _ => return Ok(None),
        }))
    }

    /// What ResourceSaver writes.
    pub fn saved(&self) -> Result<String> {
        match &**self.text.borrow() {
            "" => stringify(&self.data(), "\t", false, true),
            text => Ok(text.into()),
        }
    }
}

/// The resource of a JSON file, or nothing when it isn't one.
pub fn load(file: &str) -> Result<Option<Json>> {
    let json = Json::default();
    let found = files::whole(file)?.unwrap_or_default();
    if json.parse(&strings::from_utf8(&found), false) != 0 {
        let (line, why) = (json.line.get(), json.why.borrow());
        let why = format!("Error parsing JSON file at '{file}', on line {line}: {why}");
        return refused(None, &why, "");
    }
    Ok(Some(json))
}

pub fn static_method(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let flag = |at: usize, default: bool| args.get(at).map_or(default, Value::truthy);
    Ok(Some(match (name, args) {
        ("stringify", [value, rest @ ..]) => {
            let indent = rest.first().map_or(Ok("".into()), Value::to_text)?;
            text(stringify(value, &indent, flag(2, true), flag(3, false))?)
        }
        ("parse_string", [s]) => {
            let json = Json::default();
            if json.parse(&s.to_text()?, false) != 0 {
                let (line, why) = (json.line.get(), json.why.borrow());
                return refused(
                    Some(Value::Nil),
                    "Condition \"error != Error::OK\" is true. Returning: Variant()",
                    &format!("Parse JSON failed. Error at line {line}: {why}"),
                );
            }
            json.data()
        }
        ("from_native", [value, ..]) => {
            marshalls::or_told(from_native(value, flag(1, false), 0))?.unwrap_or_default()
        }
        ("to_native", [value, ..]) => {
            marshalls::or_told(to_native(value, flag(1, false), 0))?.unwrap_or_default()
        }
        _ => return Ok(None),
    }))
}

// ---- Values that JSON doesn't have ----

fn stop<V>(condition: &str, returning: &str, why: &str) -> Step<V> {
    report(
        &format!("Condition \"{condition}\" is true. Returning: {returning}"),
        why,
    );
    Err(Stop::Told)
}
fn fail<V>(returning: &str, why: &str) -> Step<V> {
    report(
        &format!("Method/function failed. Returning: {returning}"),
        why,
    );
    Err(Stop::Told)
}
/// A failure inside gives null, and doesn't stop what is around.
fn inside(result: Step<Value>) -> Result<Value> {
    Ok(marshalls::or_told(result)?.unwrap_or_default())
}
const TOO_DEEP: &str = "p_depth > Variant::MAX_RECURSION_DEPTH";
const BAILING: &str = "Variant is too deep. Bailing.";

fn dictionary(pairs: Vec<(&str, Value)>) -> Value {
    let dict = Dict::default();
    for (key, value) in pairs {
        dict.insert(text(key), value);
    }
    Value::Dict(dict.into())
}

/// How the type of the elements of a container is written, if it has one.
fn container(ty: &DataType, whole: bool) -> Step<Option<Value>> {
    if !typed(ty) {
        return Ok(None);
    }
    let name = match ty.kind {
        TypeKind::Enum => T::Int.name().into(),
        TypeKind::Builtin => ty.builtin_type.name().into(),
        _ if !whole => return stop("!p_full_objects", "false", ""),
        TypeKind::Native => ty.native_type.to_string(),
        _ => {
            let class = vm::class_of(ty)?;
            let path = class.resource_path();
            if !path.starts_with("res://") {
                return stop(
                    "path.is_empty() || !path.begins_with(\"res://\")",
                    "false",
                    "Failed to encode a path to a custom script for a container type.",
                );
            }
            path.into()
        }
    };
    Ok(Some(text(name)))
}

fn from_native(value: &Value, whole: bool, depth: usize) -> Step<Value> {
    let named = |args: Vec<Value>| {
        let name = text(value.kind().name());
        Ok(dictionary(vec![("type", name), ("args", array(args))]))
    };
    let parts = |t: T, c: &[f64]| -> Vec<Value> {
        let integers = components(t).is_some_and(|c| c.1);
        (c.iter())
            .map(|n| match integers {
                true => Value::Int(*n as i64),
                false => Value::Float(*n),
            })
            .collect()
    };
    Ok(match value {
        Value::Nil | Value::Bool(_) => value.clone(),
        Value::Int(_) => text(format!("i:{}", value.show()?)),
        Value::Float(_) => text(format!("f:{}", value.show()?)),
        Value::Str(s) => text(format!("s:{s}")),
        Value::Name(s) => text(format!("sn:{s}")),
        Value::Path(s) => text(format!("np:{s}")),
        Value::Math(t, c) => return named(parts(*t, c)),
        Value::Packed(_, a) => {
            let mut args = vec![];
            for item in a.items.borrow().iter() {
                match item {
                    Value::Math(t, c) => args.extend(parts(*t, c)),
                    item => args.push(item.clone()),
                }
            }
            return named(args);
        }
        Value::Rid(_) | Value::Callable(_) | Value::Signal(..) => {
            dictionary(vec![("type", text(value.kind().name()))])
        }
        Value::Empty(t) if *t != T::Object => dictionary(vec![("type", text(t.name()))]),
        Value::Object(_) | Value::Empty(_) | Value::Class(_) | Value::Native(_) => {
            if !whole {
                return stop("!p_full_objects", "Variant()", "");
            }
            if depth > MAX_RECURSION {
                return stop(TOO_DEEP, "Variant()", BAILING);
            }
            match value {
                Value::Object(o) if !o.freed.get() => object(o, depth)?,
                Value::Class(_) | Value::Native(_) => {
                    return Err(anyhow::anyhow!("a script in JSON is unsupported").into());
                }
                _ => Value::Nil,
            }
        }
        Value::Dict(d) => {
            let mut pairs = vec![("type", text(value.kind().name()))];
            if let Some(ty) = &d.ty {
                for (name, ty) in ["key_type", "value_type"].into_iter().zip(&**ty) {
                    pairs.extend(container(ty, whole)?.map(|ty| (name, ty)));
                }
            }
            let mut args = vec![];
            if depth > MAX_RECURSION {
                report(
                    &format!("Condition \"{TOO_DEEP}\" is true. Returning: ret"),
                    BAILING,
                );
            } else {
                let found: Vec<_> = d.map.borrow().values().cloned().collect();
                for (key, value) in &found {
                    args.push(inside(from_native(key, whole, depth + 1))?);
                    args.push(inside(from_native(value, whole, depth + 1))?);
                }
            }
            pairs.push(("args", array(args)));
            dictionary(pairs)
        }
        Value::Array(a) => {
            let ty = match &a.ty {
                Some(ty) => container(ty, whole)?,
                None => None,
            };
            let mut args = vec![];
            if depth > MAX_RECURSION {
                report(
                    &format!("Condition \"{TOO_DEEP}\" is true. Returning: ret"),
                    BAILING,
                );
            } else {
                let items = a.items.borrow().clone();
                for item in &items {
                    args.push(inside(from_native(item, whole, depth + 1))?);
                }
            }
            match ty {
                Some(ty) => dictionary(vec![
                    ("type", text(value.kind().name())),
                    ("elem_type", ty),
                    ("args", array(args)),
                ]),
                None => array(args),
            }
        }
    })
}
fn object(o: &Obj, depth: usize) -> Step<Value> {
    if !classdb::can_instantiate(&o.native)? {
        return stop(
            "!ClassDB::can_instantiate(obj->get_class())",
            "Variant()",
            "",
        );
    }
    let mut props = vec![];
    for property in saver::stored(o)? {
        let value = match (&*property.name, property.value) {
            ("script", Value::Class(class)) => {
                let path = class.resource_path();
                if !path.starts_with("res://") {
                    return stop(
                        "path.is_empty() || !path.begins_with(\"res://\")",
                        "Variant()",
                        "Failed to encode a path to a custom script.",
                    );
                }
                text(path)
            }
            (_, value) => value,
        };
        props.push(text(&*property.name));
        props.push(inside(from_native(&value, true, depth + 1))?);
    }
    Ok(dictionary(vec![
        ("type", text(&*o.native)),
        ("props", array(props)),
    ]))
}

/// The type that a container says its elements have.
fn element(dict: &Dict, key: &str, whole: bool) -> Step<Option<DataType>> {
    let Some(name) = dict.get(&text(key)) else {
        return Ok(None);
    };
    let name = name.lenient(T::String)?.to_text()?;
    let any = Value::Empty(T::Object);
    let of = |t: T, class: &str, script: &Value| {
        let (t, class) = (Value::Int(t as i64), Value::Name(class.into()));
        ops::element(&t, &class, script).map(Some)
    };
    if let Some(t) = T::from_name(&name) {
        return match t {
            T::Nil => Ok(None),
            t => Ok(of(t, "", &any)?),
        };
    }
    if classdb::exists(&name)? {
        return match whole {
            true => Ok(of(T::Object, &name, &any)?),
            false => stop("!p_allow_objects", "false", ""),
        };
    }
    if name.starts_with("res://") {
        if !whole {
            return stop("!p_allow_objects", "false", "");
        }
        if !is_script(&name)? {
            let condition = "!ResourceLoader::exists(type_name, \"Script\")";
            return stop(
                condition,
                "false",
                &format!("Invalid script path \"{name}\"."),
            );
        }
        return match vm::load_or_null(&name)? {
            script @ Value::Class(_) => Ok(of(T::Object, "", &script)?),
            _ => {
                let why = format!("Can't load script at path \"{name}\".");
                stop("script.is_null()", "false", &why)
            }
        };
    }
    fail("false", &format!("Invalid type \"{name}\"."))
}
/// `ResourceLoader::exists` of a script.
fn is_script(path: &str) -> Result<bool> {
    Ok(path.to_lowercase().ends_with(".gd") && system::file_exists(&system::remapped(path)?)?)
}

fn to_native(value: &Value, whole: bool, depth: usize) -> Step<Value> {
    match value {
        Value::Nil | Value::Bool(_) => Ok(value.clone()),
        Value::Str(s) => Ok(match s.split_once(':') {
            Some(("i", n)) => Value::Int(strings::to_int(n)),
            Some(("f", n)) => Value::Float(match n {
                "inf" => f64::INFINITY,
                "-inf" => f64::NEG_INFINITY,
                "nan" => f64::NAN,
                n => strings::to_float(n),
            }),
            Some(("s", s)) => text(s),
            Some(("sn", s)) => Value::Name(s.into()),
            Some(("np", s)) => strings::path(s),
            _ => {
                let why = "Invalid string, the type prefix is not recognized.";
                return fail("Variant()", why);
            }
        }),
        Value::Dict(dict) => from_dictionary(dict, whole, depth),
        Value::Array(a) => {
            if depth > MAX_RECURSION {
                report(
                    &format!("Condition \"{TOO_DEEP}\" is true. Returning: Array()"),
                    BAILING,
                );
                return Ok(array(vec![]));
            }
            let items = a.items.borrow().clone();
            let found = (items.iter()).map(|v| inside(to_native(v, whole, depth + 1)));
            Ok(array(found.collect::<Result<_>>()?))
        }
        value => {
            let kind = value.kind().name();
            let why = format!("Variant type \"{kind}\" is not JSON-compliant.");
            fail("Variant()", &why)
        }
    }
}

fn from_dictionary(dict: &Rc<Dict>, whole: bool, depth: usize) -> Step<Value> {
    const NULL: &str = "Variant()";
    let Some(name) = dict.get(&text("type")) else {
        return stop("!dict.has(\"type\")", NULL, "");
    };
    let name = name.lenient(T::String)?.to_text()?;
    let args = || -> Step<Vec<Value>> {
        match dict.get(&text("args")) {
            Some(args) => Ok(args.lenient(T::Array)?.items().unwrap_or_default()),
            None => stop("!dict.has(\"args\")", NULL, ""),
        }
    };
    let by = |factor: usize| -> Step<Vec<Value>> {
        let args = args()?;
        match args.len().is_multiple_of(factor) {
            true => Ok(args),
            false => stop(&format!("args.size() % ({factor}) != 0"), NULL, ""),
        }
    };
    let of = |t: T, args: &[Value]| -> Result<Value> {
        let integers = components(t).is_some_and(|c| c.1);
        let part = |v: &Value| -> Result<f64> {
            Ok(match integers {
                true => reader::small(&match v {
                    Value::Float(_) => v.clone(),
                    v => v.lenient(T::Int)?,
                })? as f64,
                false => f64::from(v.lenient(T::Float)?.to_float()? as f32),
            })
        };
        Ok(math(t, args.iter().map(part).collect::<Result<Vec<_>>>()?))
    };
    let known = ALL_VARIANT_TYPES.iter().find(|(_, known)| *known == &*name);
    Ok(match known.map(|(t, _)| *t) {
        Some(T::Nil | T::Bool) => {
            let why = format!("Unexpected \"type\": Variant type \"{name}\" is JSON-compliant.");
            return fail(NULL, &why);
        }
        Some(T::Int | T::Float | T::String | T::StringName | T::NodePath) => {
            let why = format!(
                "Unexpected \"type\": Variant type \"{name}\" must be represented as a string."
            );
            return fail(NULL, &why);
        }
        Some(t @ (T::Rid | T::Callable | T::Signal)) => Value::Empty(t),
        Some(T::Dictionary) => {
            let args = by(2)?;
            let types = [
                element(dict, "key_type", whole)?,
                element(dict, "value_type", whole)?,
            ];
            let made = Dict {
                ty: (types.iter().any(Option::is_some))
                    .then(|| types.map(|ty| ty.unwrap_or_else(DataType::variant)).into()),
                ..Default::default()
            };
            if depth > MAX_RECURSION {
                let code = format!("Condition \"{TOO_DEEP}\" is true. Returning: ret");
                report(&code, BAILING);
                return Ok(Value::Dict(made.into()));
            }
            for pair in args.as_chunks::<2>().0 {
                // Godot reads the value first, and looks at the type of the key only.
                let value = inside(to_native(&pair[1], whole, depth + 1))?;
                let key = inside(to_native(&pair[0], whole, depth + 1))?;
                let key = match &made.ty {
                    Some(ty) => {
                        typing::element(&ty[0], key, "use `operator[]`", "TypedDictionary.Key")?
                    }
                    None => Some(key),
                };
                if let Some(key) = key {
                    made.insert(key, value);
                }
            }
            Value::Dict(made.into())
        }
        Some(T::Array) => {
            let args = args()?;
            let made = Arr {
                ty: element(dict, "elem_type", whole)?.map(Rc::new),
                ..Default::default()
            };
            if depth > MAX_RECURSION {
                let code = format!("Condition \"{TOO_DEEP}\" is true. Returning: ret");
                report(&code, BAILING);
                return Ok(Value::Array(made.into()));
            }
            let items = (args.iter()).map(|v| inside(to_native(v, whole, depth + 1)));
            drop(made.items.replace(items.collect::<Result<_>>()?));
            Value::Array(made.into())
        }
        Some(t) if let Some((size, _)) = components(t) => {
            let args = args()?;
            if args.len() != size {
                return stop(&format!("args.size() != ({size})"), NULL, "");
            }
            of(t, &args)?
        }
        Some(t) if packed_element(t).0 != T::Nil => {
            let element = packed_element(t).0;
            let items = match components(element) {
                Some((size, _)) => by(size)?
                    .chunks_exact(size)
                    .map(|n| of(element, n))
                    .collect::<Result<_>>()?,
                None => args()?,
            };
            array(items).lenient(t)?
        }
        _ if classdb::exists(&name)? => return to_object(dict, &name, whole, depth),
        _ => return fail(NULL, &format!("Invalid type \"{name}\".")),
    })
}

fn to_object(dict: &Dict, name: &str, whole: bool, depth: usize) -> Step<Value> {
    const NULL: &str = "Variant()";
    if !whole {
        return stop("!p_allow_objects", NULL, "");
    }
    if depth > MAX_RECURSION {
        return stop(TOO_DEEP, NULL, BAILING);
    }
    let Some(props) = dict.get(&text("props")) else {
        return stop("!dict.has(\"props\")", NULL, "");
    };
    let props = props.lenient(T::Array)?.items().unwrap_or_default();
    if !props.len().is_multiple_of(2) {
        return stop("props.size() % 2 != 0", NULL, "");
    }
    if !classdb::can_instantiate(name)? {
        return stop("!ClassDB::can_instantiate(dict[\"type\"])", NULL, "");
    }
    let made = classdb::call("instantiate", &[Value::Name(name.into())])?;
    let Value::Object(object) = &made else {
        return Err(anyhow::anyhow!("making a {name} from JSON is unsupported").into());
    };
    for pair in props.as_chunks::<2>().0 {
        let name = pair[0].lenient(T::String)?.to_text()?;
        let value = inside(to_native(&pair[1], true, depth + 1))?;
        if &*name != "script" || matches!(value, Value::Nil) {
            resource::assign(object, &name, value)?;
            continue;
        }
        let path = value.lenient(T::String)?.to_text()?;
        if !path.starts_with("res://") || !is_script(&path)? {
            let condition = "path.is_empty() || !path.begins_with(\"res://\") || \
                             !ResourceLoader::exists(path, \"Script\")";
            return stop(condition, NULL, &format!("Invalid script path \"{path}\"."));
        }
        match vm::load_or_null(&path)? {
            script @ Value::Class(_) => marshalls::set_script(object, &script)?,
            _ => {
                let why = format!("Can't load script at path \"{path}\".");
                return stop("script.is_null()", NULL, &why);
            }
        }
    }
    Ok(made)
}

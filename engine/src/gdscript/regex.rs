//! `RegEx` and `RegExMatch`: `modules/regex`.
use super::{
    faults::{refused, report},
    lists,
    object::{Native, Obj},
    typing,
    value::{Dict, Value, array, text},
};
use crate::regex::{Error, Groups, Regex, UNSET};
use anyhow::{Result, anyhow};
use gdanalyzer::types::{DataType, TypeSource, VariantType as T};
use std::{cell::RefCell, rc::Rc};

fn unsupported(what: &str) -> anyhow::Error {
    anyhow!("a regular expression with {what} is unsupported")
}
fn codes(text: &str) -> Vec<u32> {
    text.chars().map(u32::from).collect()
}
fn string(codes: &[u32]) -> Value {
    let chars = codes.iter().filter_map(|c| char::from_u32(*c));
    text(chars.collect::<String>())
}
fn strings(items: Vec<Value>) -> Result<Value> {
    array(items).cast(T::PackedStringArray)
}

#[derive(Default)]
pub struct Expression {
    pattern: RefCell<Rc<str>>,
    regex: RefCell<Option<Rc<Regex>>>,
}
impl Expression {
    fn compile(&self, pattern: Rc<str>, tells: bool) -> Result<i64> {
        let compiled = Regex::new(&codes(&pattern));
        self.pattern.replace(pattern);
        self.regex.replace(None);
        match compiled {
            Ok(regex) => {
                self.regex.replace(Some(regex.into()));
                Ok(0)
            }
            Err(Error::Pcre(why, offset)) => {
                if tells {
                    report(&format!("{}: {why}", offset as i64), "");
                }
                Ok(1)
            }
            Err(Error::Unsupported(what)) => Err(unsupported(what)),
        }
    }

    /// The compiled pattern, unless there is none, which Godot reports.
    fn valid(&self, returning: &str) -> Option<Rc<Regex>> {
        let regex = self.regex.borrow().clone();
        if regex.is_none() {
            let code = format!("Condition \"!is_valid()\" is true.{returning}");
            report(&code, "");
        }
        regex
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let flag = |at: usize, default| args.get(at).map_or(default, Value::truthy);
        Ok(Some(match (name, args) {
            ("clear", []) => {
                self.regex.replace(None);
                Value::Nil
            }
            ("compile", [pattern, ..]) => {
                Value::Int(self.compile(pattern.to_text()?, flag(1, true))?)
            }
            ("is_valid", []) => Value::Bool(self.regex.borrow().is_some()),
            ("get_pattern", []) => Value::Str(self.pattern.borrow().clone()),
            ("get_group_count", []) => match self.valid(" Returning: 0") {
                Some(regex) => Value::Int(regex.group_count() as i64),
                None => Value::Int(0),
            },
            ("get_names", []) => {
                let regex = self.valid(" Returning: result");
                let mut names: Vec<Value> = Vec::new();
                let mut last = None;
                for (name, _) in regex.iter().flat_map(|regex| &regex.names) {
                    // Those of one name follow each other.
                    if last.replace(name) != Some(name) {
                        names.push(text(name));
                    }
                }
                strings(names)?
            }
            ("search", [subject, ..]) => {
                let (from, end) = (lists::narrow(args, 1, 0)?, lists::narrow(args, 2, -1)?);
                let Some(regex) = self.valid(" Returning: nullptr") else {
                    return Ok(Some(Value::Empty(T::Object)));
                };
                if from < 0 {
                    return refused(
                        Some(Value::Empty(T::Object)),
                        "Condition \"p_offset < 0\" is true. Returning: nullptr",
                        "RegEx search offset must be >= 0",
                    );
                }
                let subject = Subject::new(subject.to_text()?, end);
                let found = subject.search(&regex, from as usize)?;
                found.map_or(Value::Empty(T::Object), |found| found.into_value())
            }
            ("search_all", [subject, ..]) => {
                let (from, end) = (lists::narrow(args, 1, 0)?, lists::narrow(args, 2, -1)?);
                let mut found = Vec::new();
                if from < 0 {
                    report(
                        "Condition \"p_offset < 0\" is true. Returning: TypedArray<RegExMatch>()",
                        "RegEx search offset must be >= 0",
                    );
                } else if let Some(regex) = self.valid(" Returning: nullptr") {
                    let subject = Subject::new(subject.to_text()?, end);
                    let mut from = from as usize;
                    while let Some(next) = subject.search(&regex, from)? {
                        let (start, end) = next.groups[0];
                        from = end + usize::from(start == end);
                        found.push(next.into_value());
                    }
                }
                let element = DataType::native("RegExMatch", TypeSource::AnnotatedExplicit);
                let mut ty = DataType::builtin(T::Array, TypeSource::AnnotatedExplicit);
                ty.container_element_types = vec![element];
                typing::typed_array(&ty, found)?
            }
            ("sub", [subject, by, ..]) => {
                let (from, end) = (lists::narrow(args, 3, 0)?, lists::narrow(args, 4, -1)?);
                let Some(regex) = self.valid(" Returning: String()") else {
                    return Ok(Some(text("")));
                };
                if from < 0 {
                    return refused(
                        Some(text("")),
                        "Condition \"p_offset < 0\" is true. Returning: String()",
                        "RegEx sub offset must be >= 0",
                    );
                }
                let subject = Subject::new(subject.to_text()?, end);
                let by = codes(&by.to_text()?);
                let replace = |lenient| {
                    let (text, end) = (&subject.codes, subject.end);
                    regex.replace(text, &by, flag(2, false), from as usize, end, lenient)
                };
                let mut replaced = replace(false);
                if let Err(Error::Pcre(why, _)) = replaced {
                    report(&format!("PCRE2 Error: {why}"), "");
                    // A group that doesn't exist is empty the second time.
                    if why == "unknown substring" {
                        replaced = replace(true);
                    }
                }
                match replaced {
                    Ok(mut out) => {
                        out.extend(&subject.codes[subject.end..]);
                        string(&out)
                    }
                    Err(Error::Pcre(..)) => text(""),
                    Err(Error::Unsupported(what)) => return Err(unsupported(what)),
                }
            }
            _ => return Ok(None),
        }))
    }
}

pub fn static_method(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let ("create_from_string", [pattern, ..]) = (name, args) else {
        return Ok(None);
    };
    let expression = Expression::default();
    expression.compile(pattern.to_text()?, args.get(1).is_none_or(Value::truthy))?;
    let made = Obj::with("RegEx", None, Native::Expression(expression));
    Ok(Some(Value::Object(made)))
}

/// A text where a pattern is searched, until `end`.
struct Subject {
    text: Rc<str>,
    codes: Rc<[u32]>,
    end: usize,
}
impl Subject {
    fn new(text: Rc<str>, end: i64) -> Self {
        let codes: Rc<[u32]> = codes(&text).into();
        let end = usize::try_from(end).map_or(codes.len(), |end| end.min(codes.len()));
        Self { text, codes, end }
    }
    /// The first match from a position. An error of PCRE2 is the same as no match.
    fn search(&self, regex: &Regex, from: usize) -> Result<Option<Match>> {
        let groups = match regex.search(&self.codes, from, self.end) {
            Ok(Some(groups)) => groups,
            Ok(None) | Err(Error::Pcre(..)) => return Ok(None),
            Err(Error::Unsupported(what)) => return Err(unsupported(what)),
        };
        let mut names: Vec<(String, usize)> = Vec::new();
        for (name, group) in &regex.names {
            let is_new = names.last().is_none_or(|(last, _)| last != name);
            if groups[*group].0 != UNSET && is_new {
                names.push((name.clone(), *group));
            }
        }
        Ok(Some(Match {
            subject: self.text.clone(),
            codes: self.codes.clone(),
            groups,
            names,
        }))
    }
}

pub struct Match {
    subject: Rc<str>,
    codes: Rc<[u32]>,
    groups: Groups,
    names: Vec<(String, usize)>,
}
impl Default for Match {
    fn default() -> Self {
        Self {
            subject: "".into(),
            codes: [].into(),
            groups: Vec::new(),
            names: Vec::new(),
        }
    }
}
impl Match {
    fn into_value(self) -> Value {
        Value::Object(Obj::with("RegExMatch", None, Native::Match(self)))
    }

    /// The group that a number or a name is.
    fn find(&self, args: &[Value]) -> Result<Option<(usize, usize)>> {
        let group = match args.first() {
            None => Some(0),
            Some(Value::Int(_) | Value::Float(_)) => {
                usize::try_from(lists::narrow(args, 0, 0)?).ok()
            }
            Some(name) if matches!(name.kind(), T::String | T::StringName) => {
                let name = name.to_text()?;
                let named = self.names.iter().find(|(other, _)| **other == *name);
                named.map(|(_, group)| *group)
            }
            _ => None,
        };
        Ok(group.and_then(|group| self.groups.get(group)).copied())
    }
    fn text(&self, group: (usize, usize)) -> Value {
        match group {
            (UNSET, _) => text(""),
            (start, end) => string(&self.codes[start..end.max(start)]),
        }
    }

    pub fn property(&self, name: &str) -> Result<Option<Value>> {
        Ok(Some(match name {
            "subject" => Value::Str(self.subject.clone()),
            "names" => {
                let names = Dict::default();
                for (name, group) in &self.names {
                    names.set(text(name), Value::Int(*group as i64))?;
                }
                Value::Dict(names.into())
            }
            "strings" => strings(self.groups.iter().map(|group| self.text(*group)).collect())?,
            _ => return Ok(None),
        }))
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let place = |at: usize| match at {
            UNSET => Value::Int(-1),
            at => Value::Int(at as i64),
        };
        let none = (UNSET, UNSET);
        Ok(Some(match (name, args) {
            ("get_subject" | "get_names" | "get_strings", []) => return self.property(&name[4..]),
            ("get_group_count", []) => Value::Int(self.groups.len().saturating_sub(1) as i64),
            ("get_string", _) => self.text(self.find(args)?.unwrap_or(none)),
            ("get_start", _) => place(self.find(args)?.unwrap_or(none).0),
            ("get_end", _) => place(self.find(args)?.unwrap_or(none).1),
            _ => return Ok(None),
        }))
    }
}

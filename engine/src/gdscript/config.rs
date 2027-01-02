//! ConfigFile: `core/io/config_file.cpp`.
use super::{
    builtins,
    faults::refused,
    files,
    reader::{Entry, Reader},
    value::{Value, array, escape_multiline, text},
    writer::Writer,
};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;
use indexmap::IndexMap;
use std::{cell::RefCell, rc::Rc};

type Keys = IndexMap<Rc<str>, Value>;

/// The sections in their order, where that without a name is the first.
#[derive(Default)]
pub struct Config(RefCell<IndexMap<Rc<str>, Keys>>);

fn names<'a>(found: impl Iterator<Item = &'a Rc<str>>) -> Result<Value> {
    array(found.map(text).collect()).cast(T::PackedStringArray)
}

/// `String::property_name_encode`.
pub fn property_name(name: &str) -> String {
    let plain = |c: char| ('!'..='~').contains(&c) && !matches!(c, '=' | '"' | ';' | '[' | ']');
    match name.chars().all(plain) {
        true => name.into(),
        false => format!("\"{}\"", escape_multiline(name)),
    }
}

impl Config {
    fn set(&self, section: &Rc<str>, key: Rc<str>, value: Value) {
        if matches!(value, Value::Nil) {
            self.erase(section, &key);
            return;
        }
        let mut sections = self.0.borrow_mut();
        if !sections.contains_key(section) {
            let at = if section.is_empty() {
                0
            } else {
                sections.len()
            };
            sections.shift_insert(at, section.clone(), Keys::new());
        }
        let old = sections[section].insert(key, value);
        // What a value leads to can use this object when it goes.
        drop(sections);
        drop(old);
    }
    /// Removes a key, and a section that has none left.
    fn erase(&self, section: &str, key: &str) {
        let mut sections = self.0.borrow_mut();
        let Some(keys) = sections.get_mut(section) else {
            return;
        };
        let old = keys.shift_remove(key);
        if keys.is_empty() {
            sections.shift_remove(section);
        }
        drop(sections);
        drop(old);
    }

    /// `encode_to_text`, which forgets that a file needs the `]` of a name escaped.
    fn text(&self, is_file: bool) -> Result<String> {
        let sections: Vec<_> = (self.0.borrow().iter())
            .map(|(name, keys)| (name.clone(), keys.clone()))
            .collect();
        let writer = Writer {
            compat: true,
            pretty: true,
            encode: None,
        };
        let mut out = String::new();
        for (i, (section, keys)) in sections.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            if !section.is_empty() {
                let name = match is_file {
                    true => section.replace(']', "\\]"),
                    false => section.to_string(),
                };
                out += &format!("[{name}]\n\n");
            }
            for (key, value) in keys {
                out += &format!("{}={}\n", property_name(key), writer.text(value)?);
            }
        }
        Ok(out)
    }

    fn parse(&self, path: &str, mut reader: Reader) -> Result<i64> {
        let mut section: Rc<str> = "".into();
        loop {
            match reader.entry()? {
                Some(Entry::End) => return Ok(0),
                Some(Entry::Section(name)) if name.is_empty() => {}
                Some(Entry::Section(name)) => section = name.replace("\\]", "]").into(),
                Some(Entry::Assign(key, _)) if key.is_empty() => {}
                Some(Entry::Assign(key, value)) => self.set(&section, key.into(), value),
                None => {
                    let (line, why) = (reader.line, &reader.why);
                    let why = format!("ConfigFile parse error at {path}:{line}: {why}.");
                    return refused(reader.error, &why, "");
                }
            }
        }
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let word = |at: usize| args.get(at).map_or(Ok("".into()), Value::to_text);
        let has = |section: &str, key: &str| {
            let sections = self.0.borrow();
            sections
                .get(section)
                .is_some_and(|keys| keys.contains_key(key))
        };
        let first = word(0)?;
        let known = self.0.borrow().contains_key(&first);
        let lock = || -> Result<Option<Vec<u8>>> {
            Ok(match name.rsplit_once('_') {
                Some((_, "pass")) => Some(files::key_of(&word(1)?)),
                Some((_, "encrypted")) => Some(builtins::bytes(&args[1])?),
                _ => None,
            })
        };
        Ok(Some(match name {
            "set_value" => {
                self.set(&first, word(1)?, args[2].clone());
                Value::Nil
            }
            "get_value" => {
                let key = word(1)?;
                let found = self
                    .0
                    .borrow()
                    .get(&first)
                    .and_then(|k| k.get(&key))
                    .cloned();
                match (found, args.get(2)) {
                    (Some(found), _) => found,
                    (None, Some(default)) if !matches!(default, Value::Nil) => default.clone(),
                    _ => refused(
                        Value::Nil,
                        "Condition \"p_default.get_type() == Variant::NIL\" is true. Returning: \
                         Variant()",
                        &format!(
                            "Couldn't find the given section \"{first}\" and key \"{key}\", and \
                             no default was given."
                        ),
                    )?,
                }
            }
            "has_section" => Value::Bool(known),
            "has_section_key" => Value::Bool(has(&first, &word(1)?)),
            "get_sections" => names(self.0.borrow().keys())?,
            "get_section_keys" if known => names(self.0.borrow()[&first].keys())?,
            "get_section_keys" => refused(
                names([].iter())?,
                "Condition \"!values.has(p_section)\" is true. Returning: keys",
                &format!("Cannot get keys from nonexistent section \"{first}\"."),
            )?,
            "erase_section" if known => {
                let old = self.0.borrow_mut().shift_remove(&first);
                drop(old);
                Value::Nil
            }
            "erase_section" => refused(
                Value::Nil,
                "Condition \"!values.has(p_section)\" is true.",
                &format!("Cannot erase nonexistent section \"{first}\"."),
            )?,
            "erase_section_key" => {
                let key = word(1)?;
                if !known {
                    let why =
                        format!("Cannot erase key \"{key}\" from nonexistent section \"{first}\".");
                    let code = "Condition \"!values.has(p_section)\" is true.";
                    return refused(Some(Value::Nil), code, &why);
                }
                if !has(&first, &key) {
                    let why =
                        format!("Cannot erase nonexistent key \"{key}\" from section \"{first}\".");
                    let code = "Condition \"!values[p_section].has(p_key)\" is true.";
                    return refused(Some(Value::Nil), code, &why);
                }
                self.erase(&first, &key);
                Value::Nil
            }
            "encode_to_text" => text(self.text(false)?),
            "save" | "save_encrypted" | "save_encrypted_pass" => {
                let saved = files::save(&first, lock()?, || Ok(self.text(true)?.into_bytes()))?;
                Value::Int(saved)
            }
            "load" | "load_encrypted" | "load_encrypted_pass" => {
                Value::Int(match files::load(&first, lock()?)? {
                    Ok(bytes) => self.parse(&first, Reader::of_file(&bytes))?,
                    Err(error) => error,
                })
            }
            "parse" => Value::Int(self.parse("<string>", Reader::of_text(&first))?),
            "clear" => {
                drop(self.0.take());
                Value::Nil
            }
            _ => return Ok(None),
        }))
    }
}

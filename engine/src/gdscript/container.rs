//! What a PackedDataContainer holds: a copy of an array or a dictionary that
//! nothing can change.
use super::{
    object::{Native, Obj},
    saver::duplicate_value,
    value::Value,
};
use anyhow::{Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use std::{cell::RefCell, rc::Rc};

/// Godot has no limit, and overflows its stack.
const MAX_DEPTH: usize = 100;

pub enum Packed {
    Array(Vec<Item>),
    /// By the hash of the keys.
    Dict(Vec<(u32, Item, Item)>),
}

pub enum Item {
    Plain(Value),
    Nested(Rc<Packed>),
}

impl Item {
    fn new(v: &Value, depth: usize) -> Result<Self> {
        Ok(match v {
            Value::Array(_) | Value::Dict(_) => Self::Nested(Packed::new(v, depth + 1)?.into()),
            // Objects are not packed.
            Value::Object(_)
            | Value::Class(_)
            | Value::Rid(_)
            | Value::Empty(T::Object | T::Rid) => Self::Plain(Value::Nil),
            // Godot gives the container itself in place of these.
            Value::Math(
                T::Vector2i
                | T::Rect2i
                | T::Vector3i
                | T::Vector4
                | T::Vector4i
                | T::Projection
                | T::Color,
                _,
            )
            | Value::Empty(_)
            | Value::Callable(_)
            | Value::Signal(..)
            | Value::Native(_) => bail!(
                "a {} in a PackedDataContainer is unsupported",
                v.kind().name()
            ),
            v => Self::Plain(v.clone()).copied()?,
        })
    }
    fn copied(&self) -> Result<Self> {
        Ok(match self {
            Self::Plain(v @ Value::Packed(..)) => Self::Plain(duplicate_value(v, None)?),
            Self::Plain(v) => Self::Plain(v.clone()),
            Self::Nested(inner) => Self::Nested(inner.clone()),
        })
    }
    fn value(&self) -> Result<Value> {
        Ok(match self.copied()? {
            Self::Plain(v) => v,
            Self::Nested(inner) => Value::Object(Obj::with(
                "PackedDataContainerRef",
                None,
                Native::Packed(RefCell::new(Some(inner))),
            )),
        })
    }
}

impl Packed {
    /// Copies an array or a dictionary.
    pub fn new(v: &Value, depth: usize) -> Result<Self> {
        ensure!(
            depth < MAX_DEPTH,
            "more than {MAX_DEPTH} nested arrays and dictionaries are unsupported"
        );
        if let Value::Dict(d) = v {
            let entries: Vec<_> = d.map.borrow().values().cloned().collect();
            let mut entries = entries
                .iter()
                .map(|(k, v)| Ok((k.hash()?, Item::new(k, depth)?, Item::new(v, depth)?)))
                .collect::<Result<Vec<_>>>()?;
            entries.sort_by_key(|entry| entry.0);
            return Ok(Self::Dict(entries));
        }
        let items = v.items().unwrap_or_default();
        let items = items.iter().map(|item| Item::new(item, depth));
        Ok(Self::Array(items.collect::<Result<_>>()?))
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Array(items) => items.len(),
            Self::Dict(entries) => entries.len(),
        }
    }

    /// What a loop gets at a position: an element, or a key.
    pub fn at(&self, position: usize) -> Result<Option<Value>> {
        let found = match self {
            Self::Array(items) => items.get(position),
            Self::Dict(entries) => entries.get(position).map(|(_, key, _)| key),
        };
        found.map(Item::value).transpose()
    }

    pub fn get(&self, index: &Value) -> Result<Option<Value>> {
        let found = match self {
            Self::Array(items) => match index {
                Value::Int(_) | Value::Float(_) => usize::try_from(index.to_int()? as i32)
                    .ok()
                    .and_then(|at| items.get(at)),
                _ => None,
            },
            Self::Dict(entries) => {
                let hash = index.hash()?;
                // Here a String is not the StringName with the same text.
                let same = |key: &Item| {
                    matches!(key, Item::Plain(key)
                        if key.kind() == index.kind() && key.same(index))
                };
                let mut entries = entries.iter();
                entries
                    .find(|(h, key, _)| *h == hash && same(key))
                    .map(|(.., value)| value)
            }
        };
        found.map(Item::value).transpose()
    }
}

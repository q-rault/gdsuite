//! The values that Godot's debugger sends and takes, in Godot's binary format
//! (`core/io/marshalls.cpp`): a `u32` with the type and its flags, then the data.

use std::fmt::{self, Write};

/// The items kept of a long array inside a message. The others are only counted.
const KEPT: usize = 1_000;
/// Deeper values are refused, as in Godot (`Variant::MAX_RECURSION_DEPTH`).
const DEEPEST: usize = 100;
const WIDE: u32 = 1 << 16;

/// `Variant::Type`, in Godot's order.
pub const OBJECT: u8 = 24;
const NAMES: [&str; 39] = [
    "null", "bool", "int", "float", "String", "Vector2", "Vector2i", "Rect2", "Rect2i", "Vector3", "Vector3i", "Transform2D", "Vector4",
    "Vector4i", "Plane", "Quaternion", "AABB", "Basis", "Transform3D", "Projection", "Color", "StringName", "NodePath", "RID", "Object",
    "Callable", "Signal", "Dictionary", "Array", "PackedByteArray", "PackedInt32Array", "PackedInt64Array", "PackedFloat32Array",
    "PackedFloat64Array", "PackedStringArray", "PackedVector2Array", "PackedVector3Array", "PackedColorArray", "PackedVector4Array",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    /// A `String`, a `StringName` or a `NodePath`, by its type.
    Text(u8, String),
    /// The numbers of a vector, a color, a transform…, by its type.
    Numbers(u8, Vec<f64>),
    /// The instance id. Godot sends no object, only this.
    Object(u64),
    /// A `RID`, a `Callable` or a `Signal`, which have nothing to show inside.
    Opaque(u8),
    Dictionary { count: usize, entries: Vec<(Value, Value)> },
    /// An `Array` or a packed array, by its type.
    Array { kind: u8, count: usize, items: Vec<Value> },
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(_, text) => Some(text),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    /// An integer or a decimal number.
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(*value as f64),
            Self::Float(value) => Some(*value),
            _ => None,
        }
    }

    pub fn items(&self) -> Option<&[Value]> {
        match self {
            Self::Array { items, .. } => Some(items),
            _ => None,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(4, text.into())
    }
}

impl From<Vec<Value>> for Value {
    fn from(items: Vec<Value>) -> Self {
        Self::Array { kind: 28, count: items.len(), items }
    }
}

/// As GDScript writes them: 1.0 is a float and 1 is an int.
fn float(value: f64) -> String {
    if value.is_finite() && value == value.trunc() && value.abs() < 1e15 { format!("{value:.1}") } else { value.to_string() }
}

fn tuple(values: impl IntoIterator<Item = f64>, whole: bool) -> String {
    let texts: Vec<_> = values.into_iter().map(|value| if whole { value.to_string() } else { float(value) }).collect();
    format!("({})", texts.join(", "))
}

impl fmt::Display for Value {
    /// A short text on one line.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nil => f.write_str("null"),
            Self::Bool(value) => value.fmt(f),
            Self::Int(value) => value.fmt(f),
            Self::Float(value) => f.write_str(&float(*value)),
            Self::Text(kind, text) => {
                f.write_str(match kind {
                    21 => "&",
                    22 => "^",
                    _ => "",
                })?;
                f.write_char('"')?;
                for ch in text.chars().take(300) {
                    match ch {
                        '\n' => f.write_str("\\n")?,
                        '\t' => f.write_str("\\t")?,
                        ch if ch.is_control() => f.write_char('·')?,
                        ch => f.write_char(ch)?,
                    }
                }
                f.write_str(if text.chars().nth(300).is_some() { "…\"" } else { "\"" })
            }
            Self::Numbers(kind, v) => match (kind, v.as_slice()) {
                (6 | 8 | 10 | 13, v) => f.write_str(&tuple(v.iter().copied(), true)),
                (11, &[a, b, c, d, e, g]) => write!(f, "[X: {}, Y: {}, O: {}]", tuple([a, b], false), tuple([c, d], false), tuple([e, g], false)),
                // Godot sends the rows of a basis and shows its axes, its columns.
                (17 | 18, v) if v.len() >= 9 => {
                    let axis = |at: usize| tuple([v[at], v[at + 3], v[at + 6]], false);
                    write!(f, "[X: {}, Y: {}, Z: {}", axis(0), axis(1), axis(2))?;
                    if v.len() == 12 {
                        write!(f, ", O: {}", tuple(v[9..].iter().copied(), false))?;
                    }
                    f.write_char(']')
                }
                (_, v) => f.write_str(&tuple(v.iter().copied(), false)),
            },
            Self::Object(id) => write!(f, "Objet #{id}"),
            Self::Opaque(kind) => f.write_str(NAMES[usize::from(*kind)]),
            Self::Dictionary { count, .. } => write!(f, "Dictionary ({count})"),
            Self::Array { kind, count, .. } => write!(f, "{} ({count})", NAMES[usize::from(*kind)]),
        }
    }
}

/// Reads one value. Nothing when the bytes are not a value of Godot 4.8.
pub fn decode(bytes: &[u8]) -> Option<Value> {
    Reader(bytes).value(0)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn real(&mut self, wide: bool) -> Option<f64> {
        if wide {
            return Some(f64::from_bits(self.u64()?));
        }
        // The shortest decimal of the 32-bit number: 0.1, not 0.10000000149.
        f32::from_bits(self.u32()?).to_string().parse().ok()
    }

    fn string(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        let text = self.take(len)?;
        self.take(len.wrapping_neg() % 4)?;
        Some(String::from_utf8_lossy(text).into_owned())
    }

    /// The type of the items of a typed array or dictionary. It is not shown.
    fn container(&mut self, kind: u32) -> Option<()> {
        match kind & 0b11 {
            0 => {}
            1 => drop(self.u32()?),
            _ => drop(self.string()?),
        }
        Some(())
    }

    fn array(&mut self, kind: u8, kept: usize, mut read: impl FnMut(&mut Self) -> Option<Value>) -> Option<Value> {
        let count = (self.u32()? & 0x7fff_ffff) as usize;
        let mut items = Vec::new();
        for index in 0..count {
            let item = read(self)?;
            if index < kept {
                items.push(item);
            }
        }
        Some(Value::Array { kind, count, items })
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        let header = self.u32()?;
        let kind = u8::try_from(header & 0xff).ok()?;
        let wide = header & WIDE != 0;
        let numbers = |reader: &mut Self, count: usize| (0..count).map(|_| reader.real(wide)).collect::<Option<Vec<_>>>().map(|v| Value::Numbers(kind, v));
        let whole = |reader: &mut Self, count: usize| {
            (0..count).map(|_| reader.u32().map(|v| f64::from(v as i32))).collect::<Option<Vec<_>>>().map(|v| Value::Numbers(kind, v))
        };
        Some(match kind {
            0 => Value::Nil,
            1 => Value::Bool(self.u32()? != 0),
            2 => Value::Int(if wide { self.u64()? as i64 } else { i64::from(self.u32()? as i32) }),
            3 => Value::Float(self.real(wide)?),
            4 | 21 => Value::Text(kind, self.string()?),
            5 => numbers(self, 2)?,
            6 => whole(self, 2)?,
            7 | 12 | 14 | 15 => numbers(self, 4)?,
            8 | 13 => whole(self, 4)?,
            9 => numbers(self, 3)?,
            10 => whole(self, 3)?,
            11 | 16 => numbers(self, 6)?,
            17 => numbers(self, 9)?,
            18 => numbers(self, 12)?,
            19 => numbers(self, 16)?,
            // Always in single precision.
            20 => Value::Numbers(kind, (0..4).map(|_| self.real(false)).collect::<Option<_>>()?),
            22 => self.path()?,
            23 => {
                self.u64()?;
                Value::Opaque(kind)
            }
            OBJECT if wide => match self.u64()? {
                0 => Value::Nil,
                id => Value::Object(id),
            },
            25 => Value::Opaque(kind),
            26 => {
                self.string()?;
                self.u64()?;
                Value::Opaque(kind)
            }
            27 => {
                self.container(header >> 16)?;
                self.container(header >> 18)?;
                let count = (self.u32()? & 0x7fff_ffff) as usize;
                let mut entries = Vec::new();
                for index in 0..count {
                    let entry = (self.value(depth + 1)?, self.value(depth + 1)?);
                    if index < KEPT {
                        entries.push(entry);
                    }
                }
                Value::Dictionary { count, entries }
            }
            28 => {
                self.container(header >> 16)?;
                // The message itself is whole: the nodes of a game are one flat list.
                self.array(kind, if depth < 2 { usize::MAX } else { KEPT }, |reader| reader.value(depth + 1))?
            }
            29 => {
                let count = self.u32()? as usize;
                let bytes = self.take(count)?;
                self.take(count.wrapping_neg() % 4)?;
                Value::Array { kind, count, items: bytes.iter().take(KEPT).map(|&byte| Value::Int(byte.into())).collect() }
            }
            30 => self.array(kind, KEPT, |reader| Some(Value::Int((reader.u32()? as i32).into())))?,
            31 => self.array(kind, KEPT, |reader| Some(Value::Int(reader.u64()? as i64)))?,
            32 => self.array(kind, KEPT, |reader| reader.real(false).map(Value::Float))?,
            33 => self.array(kind, KEPT, |reader| reader.real(true).map(Value::Float))?,
            34 => self.array(kind, KEPT, |reader| Some(Value::Text(4, reader.string()?)))?,
            35 | 36 | 38 => {
                let (item, size) = [(5, 2), (9, 3), (0, 0), (12, 4)][usize::from(kind - 35)];
                self.array(kind, KEPT, |reader| Some(Value::Numbers(item, (0..size).map(|_| reader.real(wide)).collect::<Option<_>>()?)))?
            }
            37 => self.array(kind, KEPT, |reader| Some(Value::Numbers(20, (0..4).map(|_| reader.real(false)).collect::<Option<_>>()?)))?,
            _ => return None,
        })
    }

    fn path(&mut self) -> Option<Value> {
        let names = self.u32()?;
        let (properties, flags) = (self.u32()?, self.u32()?);
        if names & 0x8000_0000 == 0 {
            return None;
        }
        let mut read = |count: u32| (0..count).map(|_| self.string()).collect::<Option<Vec<_>>>();
        let names = read(names & 0x7fff_ffff)?;
        let properties = read(properties + u32::from(flags & 2 != 0))?;
        let mut text = if flags & 1 != 0 { "/".to_owned() } else { String::new() };
        text += &names.join("/");
        for property in properties {
            text += ":";
            text += &property;
        }
        Some(Value::Text(22, text))
    }
}

/// Writes a value of a command. Not an object, a dictionary or a packed array:
/// no command takes one.
pub fn encode(value: &Value, out: &mut Vec<u8>) {
    let word = |out: &mut Vec<u8>, word: u32| out.extend(word.to_le_bytes());
    match value {
        Value::Bool(value) => {
            word(out, 1);
            word(out, u32::from(*value));
        }
        Value::Int(value) => {
            word(out, 2 | WIDE);
            out.extend(value.to_le_bytes());
        }
        Value::Float(value) => {
            word(out, 3 | WIDE);
            out.extend(value.to_le_bytes());
        }
        Value::Numbers(kind, values) => {
            word(out, u32::from(*kind));
            for value in values {
                // The vectors of integers, then those of 32-bit decimals.
                out.extend(if matches!(kind, 6 | 8 | 10 | 13) { (*value as i32).to_le_bytes() } else { (*value as f32).to_le_bytes() });
            }
        }
        // Godot turns a `String` into a `StringName` or a `NodePath` where it needs one.
        Value::Text(_, text) => {
            word(out, 4);
            word(out, text.len() as u32);
            out.extend(text.as_bytes());
            out.resize(out.len().next_multiple_of(4), 0);
        }
        Value::Array { items, .. } => {
            word(out, 28);
            word(out, items.len() as u32);
            for item in items {
                encode(item, out);
            }
        }
        _ => word(out, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(base64: &str) -> Vec<u8> {
        let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let (mut bits, mut held) = (0_u32, 0);
        for byte in base64.bytes().filter(|&byte| byte != b'=') {
            bits = bits << 6 | table.iter().position(|&known| known == byte).unwrap() as u32;
            held += 6;
            if held >= 8 {
                held -= 8;
                out.push((bits >> held) as u8);
            }
        }
        out
    }

    /// `variants.txt` holds what Godot 4.8 writes for each type, one per line:
    /// the base64 of `var_to_bytes`, then the text expected here.
    /// `tests/variants.gd` makes it.
    #[test]
    fn reads_what_godot_writes() {
        let mut kinds = std::collections::BTreeSet::new();
        for line in include_str!("variants.txt").lines() {
            let (encoded, shown) = line.split_once(' ').unwrap();
            let bytes = bytes(encoded);
            let mut reader = Reader(&bytes);
            let value = reader.value(0).unwrap_or_else(|| panic!("{shown} is not read"));
            assert!(reader.0.is_empty(), "{shown} leaves {} bytes", reader.0.len());
            assert_eq!(value.to_string(), shown);
            for end in 0..bytes.len() {
                assert_eq!(decode(&bytes[..end]), None, "{shown} cut at {end}");
            }
            kinds.insert(bytes[0]);
        }
        assert_eq!(kinds.len(), NAMES.len(), "every type is there: {kinds:?}");
    }

    #[test]
    fn writes_what_it_reads() {
        let numbers = [Value::Float(0.1), Value::Numbers(9, vec![1., -0.1, 2.5]), Value::Numbers(10, vec![1., -2., 3.]), Value::Numbers(20, vec![1., 0.5, 0., 1.])];
        let value = Value::from(vec!["breakpoint".into(), Value::Int(1), vec!["res://é.gd".into(), Value::Int(12), Value::Bool(true)].into(), numbers.to_vec().into()]);
        let mut bytes = Vec::new();
        encode(&value, &mut bytes);
        assert_eq!(decode(&bytes), Some(value));
    }

    #[test]
    fn keeps_the_start_of_a_long_array() {
        let mut bytes = Vec::new();
        let long = Value::from(vec![Value::Int(7); KEPT + 5]);
        encode(&vec![vec![long.clone()].into()].into(), &mut bytes);
        let Some(message) = decode(&bytes) else { panic!() };
        let Value::Array { count, items, .. } = &message.items().unwrap()[0].items().unwrap()[0] else { panic!() };
        assert_eq!((*count, items.len()), (KEPT + 5, KEPT));
        bytes.clear();
        encode(&vec!["scene:scene_tree".into(), Value::Int(1), long.clone()].into(), &mut bytes);
        assert_eq!(decode(&bytes).unwrap().items().unwrap()[2], long, "a message is whole");
    }
}

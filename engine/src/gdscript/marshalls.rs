//! Values as bytes, for `var_to_bytes` and its relatives: `core/io/marshalls.cpp`.
use super::{
    extension,
    faults::report,
    object::Obj,
    ops, resource, saver, strings, system, typing,
    value::{Arr, Dict, Value, components, math, packed_element, rows, text, typed},
    vm,
};
use anyhow::{Result, bail};
use gdanalyzer::types::{ALL_VARIANT_TYPES, DataType, TypeKind, VariantType as T};
use std::rc::Rc;

/// The type is in the first byte, and what follows it from the third.
const IS_64: u32 = 1 << 16;
const IS_ID: u32 = 1 << 16;
/// How the type of the elements of a container is written.
const BUILTIN: u32 = 1;
const CLASS_NAME: u32 = 2;
const SCRIPT: u32 = 3;

const MAX_RECURSION: usize = 1024;
/// What stands for an object in bytes that don't have it.
const AS_ID: &str = "EncodedObjectAsID";

/// Why there is no value or no bytes: Godot told it, or the engine can't tell.
pub enum Stop {
    Told,
    Failed(anyhow::Error),
}
impl From<anyhow::Error> for Stop {
    fn from(e: anyhow::Error) -> Self {
        Self::Failed(e)
    }
}
type Step<V> = Result<V, Stop>;

/// What a function gives in place of a failure that was told.
pub fn or_told<V>(result: Step<V>) -> Result<Option<V>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(Stop::Told) => Ok(None),
        Err(Stop::Failed(e)) => Err(e),
    }
}

fn stop<V>(condition: &str, error: &str, why: &str) -> Step<V> {
    let code = format!("Condition \"{condition}\" is true. Returning: {error}");
    report(&code, why);
    Err(Stop::Told)
}
fn refuse_if(wrong: bool, condition: &str, error: &str) -> Step<()> {
    match wrong {
        true => stop(condition, error, ""),
        false => Ok(()),
    }
}

// ---- Encoding ----

/// `encode_variant`. `whole` keeps objects themselves rather than their identifiers.
pub fn encode(value: &Value, whole: bool) -> Result<Option<Vec<u8>>> {
    let mut out = vec![];
    Ok(or_told(write(value, whole, 0, &mut out))?.map(|()| out))
}

fn int(n: usize, out: &mut Vec<u8>) {
    out.extend((n as u32).to_le_bytes());
}
fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}
fn string(s: &str, out: &mut Vec<u8>) {
    int(s.len(), out);
    out.extend(s.as_bytes());
    pad(out);
}
fn reals(c: &[f64], out: &mut Vec<u8>) {
    out.extend(c.iter().flat_map(|f| (*f as f32).to_le_bytes()));
}

/// The kind of a type of elements, which goes in the header, then what follows that.
fn element(ty: &DataType, whole: bool) -> Step<(u32, Vec<u8>)> {
    let mut out = vec![];
    if !typed(ty) {
        return Ok((0, out));
    }
    let kind = match ty.kind {
        TypeKind::Builtin | TypeKind::Enum => {
            let t = match ty.kind {
                TypeKind::Enum => T::Int,
                _ => ty.builtin_type,
            };
            int(t as usize, &mut out);
            BUILTIN
        }
        TypeKind::Native => {
            string(if whole { &ty.native_type } else { AS_ID }, &mut out);
            CLASS_NAME
        }
        _ if whole => {
            let class = vm::class_of(ty)?;
            let path = class.resource_path();
            if !path.starts_with("res://") {
                return stop(
                    "path.is_empty() || !path.begins_with(\"res://\")",
                    "ERR_UNAVAILABLE",
                    "Failed to encode a path to a custom script for a container type.",
                );
            }
            string(path, &mut out);
            SCRIPT
        }
        _ => {
            string(AS_ID, &mut out);
            CLASS_NAME
        }
    };
    Ok((kind, out))
}

fn write(value: &Value, whole: bool, depth: usize, out: &mut Vec<u8>) -> Step<()> {
    if depth > MAX_RECURSION {
        return stop(
            "p_depth > Variant::MAX_RECURSION_DEPTH",
            "ERR_OUT_OF_MEMORY",
            "Potential infinite recursion detected. Bailing.",
        );
    }
    let inside = |value: &Value, out: &mut Vec<u8>| {
        let written = write(value, whole, depth + 1, out);
        if matches!(written, Err(Stop::Told)) {
            return stop("err", "err", "");
        }
        written
    };
    let header = value.kind() as u32;
    let head = |flags: u32, out: &mut Vec<u8>| out.extend((header | flags).to_le_bytes());
    match value {
        Value::Nil | Value::Empty(T::Object) => int(0, out),
        Value::Object(o) if o.freed.get() => int(0, out),
        Value::Bool(b) => {
            head(0, out);
            int(usize::from(*b), out);
        }
        Value::Int(i) => match i32::try_from(*i) {
            Ok(small) => {
                head(0, out);
                out.extend(small.to_le_bytes());
            }
            Err(_) => {
                head(IS_64, out);
                out.extend(i.to_le_bytes());
            }
        },
        Value::Float(f) if f64::from(*f as f32) == *f => {
            head(0, out);
            reals(&[*f], out);
        }
        Value::Float(f) => {
            head(IS_64, out);
            out.extend(f.to_le_bytes());
        }
        Value::Str(s) | Value::Name(s) => {
            head(0, out);
            string(s, out);
        }
        Value::Path(s) => {
            head(0, out);
            let (names, subnames) = super::builtins::path_parts(s);
            out.extend((names.len() as u32 | 1 << 31).to_le_bytes());
            int(subnames.len(), out);
            int(usize::from(s.starts_with('/')), out);
            for name in names.iter().chain(&subnames) {
                string(name, out);
            }
        }
        Value::Math(t, c) => {
            head(0, out);
            match t {
                T::Basis | T::Transform3D => reals(&rows(c), out),
                _ if components(*t).is_some_and(|c| c.1) => {
                    out.extend(c.iter().flat_map(|n| (*n as i32).to_le_bytes()));
                }
                _ => reals(c, out),
            }
        }
        Value::Empty(T::Rid) => {
            head(0, out);
            out.extend([0; 8]);
        }
        Value::Rid(id) => {
            head(0, out);
            out.extend(id.to_le_bytes());
        }
        Value::Callable(_) | Value::Empty(T::Callable) => head(0, out),
        Value::Empty(_) => {
            head(0, out);
            string("", out);
            out.extend([0; 8]);
        }
        Value::Signal(o, name) => {
            head(0, out);
            string(name, out);
            out.extend(o.identify().to_le_bytes());
        }
        Value::Object(o) if whole => {
            head(0, out);
            return object(o, &inside, out);
        }
        Value::Object(o) => {
            head(IS_ID, out);
            // One that stands for another gives that one.
            let id = match o.is_native(AS_ID) {
                true => match o.kept_property("object_id") {
                    Some(id) => id.to_int()?,
                    None => 0,
                },
                false => o.identify(),
            };
            out.extend(id.to_le_bytes());
        }
        Value::Class(c) if !whole => {
            head(IS_ID, out);
            out.extend((c.id as i64).to_le_bytes());
        }
        Value::Class(_) | Value::Native(_) => {
            return Err(anyhow::anyhow!("the bytes of a script or a class are unsupported").into());
        }
        Value::Dict(d) => {
            let none = DataType::variant();
            let (key, value) = match &d.ty {
                Some(ty) => (element(&ty[0], whole)?, element(&ty[1], whole)?),
                None => (element(&none, whole)?, element(&none, whole)?),
            };
            head(key.0 << 16 | value.0 << 18, out);
            out.extend(key.1);
            out.extend(value.1);
            let pairs: Vec<_> = d.map.borrow().values().cloned().collect();
            int(pairs.len(), out);
            for (key, value) in &pairs {
                inside(key, out)?;
                inside(value, out)?;
            }
        }
        Value::Array(a) => {
            let (kind, ty) = match &a.ty {
                Some(ty) => element(ty, whole)?,
                None => (0, vec![]),
            };
            head(kind << 16, out);
            out.extend(ty);
            let items = a.items.borrow().clone();
            int(items.len(), out);
            for item in &items {
                inside(item, out)?;
            }
        }
        Value::Packed(t, a) => {
            head(0, out);
            let items = a.items.borrow();
            int(items.len(), out);
            match t {
                T::PackedStringArray => {
                    for item in items.iter() {
                        let s = item.to_text()?;
                        int(s.len() + 1, out);
                        out.extend(s.as_bytes());
                        out.push(0);
                        pad(out);
                    }
                }
                _ => {
                    raw(*t, &items, out)?;
                    pad(out);
                }
            }
        }
    }
    Ok(())
}

/// The elements of a packed array as the memory has them.
pub fn raw(t: T, items: &[Value], out: &mut Vec<u8>) -> Result<()> {
    for item in items {
        match (t, item) {
            (T::PackedByteArray, v) => out.push(v.to_int()? as u8),
            (T::PackedInt32Array, v) => out.extend((v.to_int()? as i32).to_le_bytes()),
            (T::PackedInt64Array, v) => out.extend(v.to_int()?.to_le_bytes()),
            (T::PackedFloat32Array, v) => out.extend((v.to_float()? as f32).to_le_bytes()),
            (T::PackedFloat64Array, v) => out.extend(v.to_float()?.to_le_bytes()),
            (_, Value::Math(_, c)) => reals(c, out),
            _ => bail!("the bytes of a {} are unsupported", t.name()),
        }
    }
    Ok(())
}
/// A packed array of the bytes that the memory has.
pub fn from_raw(t: T, bytes: &[u8]) -> Value {
    let (element, size) = packed_element(t);
    let item = |b: &[u8]| match t {
        T::PackedByteArray => Value::Int(b[0].into()),
        T::PackedInt32Array => Value::Int(i32::from_le_bytes([b[0], b[1], b[2], b[3]]).into()),
        T::PackedInt64Array => Value::Int(i64::from_le_bytes(eight(b))),
        T::PackedFloat32Array => Value::Float(single(&[b[0], b[1], b[2], b[3]])),
        T::PackedFloat64Array => Value::Float(f64::from_le_bytes(eight(b))),
        _ => Value::Math(element, b.as_chunks::<4>().0.iter().map(single).collect()),
    };
    packed(t, bytes.chunks_exact(size.max(1)).map(item).collect())
}
fn packed(t: T, items: Vec<Value>) -> Value {
    let items = Arr {
        items: items.into(),
        ..Default::default()
    };
    Value::Packed(t, items.into())
}
fn eight(b: &[u8]) -> [u8; 8] {
    std::array::from_fn(|i| b[i])
}
fn single(b: &[u8; 4]) -> f64 {
    f32::from_le_bytes(*b).into()
}

/// An object with what a file would keep of it.
fn object(
    o: &Obj,
    inside: &dyn Fn(&Value, &mut Vec<u8>) -> Step<()>,
    out: &mut Vec<u8>,
) -> Step<()> {
    if !super::classdb::can_instantiate(&o.native)? {
        return stop(
            "!ClassDB::can_instantiate(obj->get_class())",
            "ERR_INVALID_PARAMETER",
            "",
        );
    }
    string(&o.native, out);
    let stored = saver::stored(o)?;
    int(stored.len(), out);
    for property in stored {
        string(&property.name, out);
        let value = match (&*property.name, &property.value) {
            ("script", Value::Class(class)) => {
                let path = class.resource_path();
                if !path.starts_with("res://") {
                    return stop(
                        "path.is_empty() || !path.begins_with(\"res://\")",
                        "ERR_UNAVAILABLE",
                        "Failed to encode a path to a custom script.",
                    );
                }
                text(path)
            }
            _ => property.value,
        };
        inside(&value, out)?;
    }
    Ok(())
}

// ---- Decoding ----

/// `decode_variant`: the value at the start of these bytes, and how many it takes.
pub fn decode(bytes: &[u8], whole: bool) -> Result<Option<(Value, usize)>> {
    let mut reader = Reader {
        bytes,
        at: 0,
        whole,
    };
    Ok(or_told(reader.value(0))?.map(|value| (value, reader.at)))
}

const INVALID: &str = "ERR_INVALID_DATA";

struct Reader<'a> {
    bytes: &'a [u8],
    /// Past the end when the padding of an array isn't there.
    at: usize,
    whole: bool,
}

impl Reader<'_> {
    fn left(&self) -> i64 {
        self.bytes.len() as i64 - self.at as i64
    }
    fn need(&self, size: i64, condition: &str) -> Step<()> {
        refuse_if(self.left() < size, condition, INVALID)
    }
    /// Bytes that `need` has found there.
    fn take(&mut self, size: usize) -> &[u8] {
        let at = self.at;
        self.at += size;
        &self.bytes[at..self.at]
    }
    fn int(&mut self) -> i32 {
        let b = self.take(4);
        i32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }
    fn long(&mut self) -> i64 {
        i64::from_le_bytes(eight(self.take(8)))
    }
    fn reals(&mut self, count: usize, double: bool) -> Vec<f64> {
        match double {
            true => (0..count)
                .map(|_| f64::from_bits(self.long() as u64))
                .collect(),
            false => self
                .take(count * 4)
                .as_chunks::<4>()
                .0
                .iter()
                .map(single)
                .collect(),
        }
    }

    fn string(&mut self) -> Step<String> {
        refuse_if(self.left() < 4, "r_left < 4", INVALID)?;
        let len = self.int();
        let pad = if len % 4 != 0 { 4 - len % 4 } else { 0 };
        refuse_if(
            len < 0 || len > i32::MAX - pad,
            "((int32_t)(pad)) < 0 || ((int32_t)(strlen)) < 0 || ((int32_t)(strlen)) > 0x7fffffff - \
             ((int32_t)(pad))",
            "ERR_FILE_EOF",
        )?;
        let whole = i64::from(len) + i64::from(pad);
        refuse_if(
            whole > self.left(),
            "strlen < 0 || strlen + pad > r_left",
            "ERR_FILE_EOF",
        )?;
        let bytes = &self.take(whole as usize)[..len as usize];
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        let wrong = std::str::from_utf8(&bytes[..end]).is_err();
        let s = strings::from_utf8(bytes);
        refuse_if(
            wrong,
            "str.append_utf8((const char *)p_buffer, strlen) != OK",
            INVALID,
        )?;
        Ok(s)
    }

    /// The type of the elements of a container.
    fn element(&mut self, kind: u32) -> Step<Option<DataType>> {
        let none = Value::Empty(T::Object);
        let of = |class: &str| {
            let (kind, class) = (Value::Int(T::Object as i64), Value::Name(class.into()));
            ops::element(&kind, &class, &none).map(Some)
        };
        Ok(match kind {
            BUILTIN => {
                refuse_if(self.left() < 4, "r_left < 4", INVALID)?;
                let t = self.int();
                let known = usize::try_from(t).is_ok_and(|t| t < ALL_VARIANT_TYPES.len());
                if !known {
                    let count = ALL_VARIANT_TYPES.len();
                    report(
                        &format!(
                            "Index bt = {t} is out of bounds (Variant::VARIANT_MAX = {count})."
                        ),
                        "",
                    );
                    return Err(Stop::Told);
                }
                match t {
                    0 => None,
                    t if t == T::Object as i32 && !self.whole => of(AS_ID)?,
                    t => Some(ops::element(
                        &Value::Int(t.into()),
                        &Value::Name("".into()),
                        &none,
                    )?),
                }
            }
            CLASS_NAME => {
                let class = self.string()?;
                of(if self.whole { &class } else { AS_ID })?
            }
            SCRIPT => {
                let path = self.string()?;
                match self.whole {
                    true => {
                        let script = script(&path)?;
                        let (kind, class) = (Value::Int(T::Object as i64), Value::Name("".into()));
                        Some(ops::element(&kind, &class, &script)?)
                    }
                    false => of(AS_ID)?,
                }
            }
            _ => None,
        })
    }

    /// The elements of a container, one value after the other.
    fn inside(&mut self, depth: usize) -> Step<Value> {
        let value = self.value(depth + 1);
        if matches!(value, Err(Stop::Told)) {
            return stop("err != OK", "err", "Error when trying to decode Variant.");
        }
        value
    }

    fn value(&mut self, depth: usize) -> Step<Value> {
        if depth > MAX_RECURSION {
            return stop(
                "p_depth > Variant::MAX_RECURSION_DEPTH",
                "ERR_OUT_OF_MEMORY",
                "Variant is too deep. Bailing.",
            );
        }
        self.need(4, "len < 4")?;
        let header = self.int() as u32;
        let known = ALL_VARIANT_TYPES.get((header & 0xff) as usize);
        let Some((t, _)) = known else {
            return stop("(header & 0xFF) >= Variant::VARIANT_MAX", INVALID, "");
        };
        let double = header & IS_64 != 0;
        Ok(match *t {
            T::Nil => Value::Nil,
            T::Bool => {
                self.need(4, "len < 4")?;
                Value::Bool(self.int() != 0)
            }
            T::Int if double => {
                self.need(8, "len < 8")?;
                Value::Int(self.long())
            }
            T::Int => {
                self.need(4, "len < 4")?;
                Value::Int(self.int().into())
            }
            T::Float => {
                let (size, name) = if double { (8, "double") } else { (4, "float") };
                self.need(size, &format!("(size_t)len < sizeof({name})"))?;
                Value::Float(self.reals(1, double)[0])
            }
            T::String => text(self.string()?),
            T::StringName => Value::Name(self.string()?.into()),
            T::NodePath => self.path()?,
            T::Rid => {
                self.need(8, "len < 8")?;
                Value::rid(self.long() as u64)
            }
            T::Object => self.object(header & IS_ID != 0, depth)?,
            T::Callable => Value::Empty(T::Callable),
            T::Signal => {
                let name = self.string()?;
                self.need(8, "len < 8")?;
                match (self.long(), name.is_empty()) {
                    (0, true) => Value::Empty(T::Signal),
                    (id, _) => match extension::by_id(id) {
                        Some(object) => Value::Signal(object, name.into()),
                        None => {
                            return Err(anyhow::anyhow!(
                                "a signal of a null object is unsupported"
                            )
                            .into());
                        }
                    },
                }
            }
            T::Dictionary => {
                let types = [
                    self.element(header >> 16 & 3)?,
                    self.element(header >> 18 & 3)?,
                ];
                self.need(4, "len < 4")?;
                let count = self.int() & i32::MAX;
                let ty = (types.iter().any(Option::is_some))
                    .then(|| types.map(|ty| ty.unwrap_or_else(DataType::variant)).into());
                let dict = Dict {
                    ty,
                    ..Default::default()
                };
                for _ in 0..count {
                    let (key, value) = (self.inside(depth)?, self.inside(depth)?);
                    // Godot looks at the type of the key only.
                    let key = match &dict.ty {
                        Some(ty) => {
                            typing::element(&ty[0], key, "use `operator[]`", "TypedDictionary.Key")?
                        }
                        None => Some(key),
                    };
                    if let Some(key) = key {
                        dict.insert(key, value);
                    }
                }
                Value::Dict(dict.into())
            }
            T::Array => {
                let ty = self.element(header >> 16 & 3)?;
                self.need(4, "len < 4")?;
                let count = self.int() & i32::MAX;
                let made = Arr {
                    ty: ty.map(Rc::new),
                    ..Default::default()
                };
                for _ in 0..count {
                    let item = self.inside(depth)?;
                    if let Some(item) = made.validated(item, "push_back")? {
                        made.items.borrow_mut().push(item);
                    }
                }
                Value::Array(made.into())
            }
            T::PackedStringArray => {
                self.need(4, "len < 4")?;
                let count = self.int();
                let mut items = vec![];
                for _ in 0..count {
                    items.push(text(self.string()?));
                }
                packed(*t, items)
            }
            t if packed_element(t).0 != T::Nil => self.packed(t, double)?,
            t => {
                let (count, integers) = components(t).unwrap_or_default();
                let size = match (t, double) {
                    (T::Color, _) => format!("len < 4 * {count}"),
                    _ if integers => format!("len < 4 * {count}"),
                    (_, true) => format!("(size_t)len < sizeof(double) * {count}"),
                    _ => format!("(size_t)len < sizeof(float) * {count}"),
                };
                let double = double && !integers && t != T::Color;
                self.need((count * if double { 8 } else { 4 }) as i64, &size)?;
                let parts = match integers {
                    true => (0..count).map(|_| self.int().into()).collect(),
                    false => self.reals(count, double),
                };
                // Bytes have rows where values have columns.
                let parts = match t {
                    T::Basis | T::Transform3D => rows(&parts),
                    _ => parts,
                };
                math(t, parts)
            }
        })
    }

    /// The packed arrays but that of strings.
    fn packed(&mut self, t: T, double: bool) -> Step<Value> {
        self.need(4, "len < 4")?;
        let count = self.int();
        let (element, size) = packed_element(t);
        let parts = components(element).map_or(0, |c| c.0);
        let double = double && parts > 0 && t != T::PackedColorArray;
        let size = if double { size * 2 } else { size };
        let multiplied = match t {
            T::PackedColorArray => "4 * 4".into(),
            _ if double => format!("sizeof(double) * {parts}"),
            _ if parts > 0 => format!("sizeof(float) * {parts}"),
            _ => size.to_string(),
        };
        if t != T::PackedByteArray {
            refuse_if(
                count < 0 || count > i32::MAX / size as i32,
                &format!(
                    "((int32_t)(count)) < 0 || ((int32_t)({multiplied})) <= 0 || \
                     ((int32_t)(count)) > 0x7fffffff / ((int32_t)({multiplied}))"
                ),
                INVALID,
            )?;
        }
        let condition = match t {
            T::PackedByteArray => "count < 0 || count > len".into(),
            _ if multiplied.starts_with('s') => {
                format!("count < 0 || count * {multiplied} > (size_t)len")
            }
            _ => format!("count < 0 || count * {multiplied} > len"),
        };
        let wrong = count < 0 || i64::from(count) * size as i64 > self.left();
        refuse_if(wrong, &condition, INVALID)?;
        let count = count as usize;
        if double {
            let items = (0..count).map(|_| math(element, self.reals(parts, true)));
            return Ok(packed(t, items.collect()));
        }
        let made = from_raw(t, self.take(count * size));
        self.at = self.at.next_multiple_of(4).max(self.at);
        Ok(made)
    }

    fn path(&mut self) -> Step<Value> {
        self.need(4, "len < 4")?;
        let count = self.int() as u32;
        if count >> 31 == 0 {
            // The old format.
            report("Method/function failed. Returning: ERR_INVALID_DATA", "");
            return Err(Stop::Told);
        }
        self.at -= 4;
        self.need(12, "len < 12")?;
        self.at += 4;
        let names = count & i32::MAX as u32;
        let (subnames, flags) = (self.int() as u32, self.int());
        // The property was once apart from the rest.
        let subnames = subnames.wrapping_add(u32::from(flags & 2 != 0));
        let (mut first, mut last) = (vec![], vec![]);
        for i in 0..names.wrapping_add(subnames) {
            let name = self.string()?;
            if i < names { &mut first } else { &mut last }.push(name);
        }
        Ok(super::builtins::join_path(&first, &last, flags & 1 != 0))
    }

    fn object(&mut self, is_id: bool, depth: usize) -> Step<Value> {
        if is_id {
            self.need(8, "len < 8")?;
            let id = self.long();
            if id == 0 {
                return Ok(Value::Empty(T::Object));
            }
            let object = vm::create(AS_ID)?;
            object.keep_property("object_id", Value::Int(id));
            return Ok(Value::Object(object));
        }
        refuse_if(!self.whole, "!p_allow_objects", "ERR_UNAUTHORIZED")?;
        let class = self.string()?;
        if class.is_empty() {
            return Ok(Value::Empty(T::Object));
        }
        if !super::classdb::can_instantiate(&class)? {
            return stop("!ClassDB::can_instantiate(str)", INVALID, "");
        }
        let object = vm::create(&class)?;
        self.need(4, "len < 4")?;
        let count = self.int();
        for _ in 0..count {
            let name = self.string()?;
            let value = self.value(depth + 1)?;
            if name != "script" || matches!(value, Value::Nil) {
                resource::assign(&object, &name, value)?;
                continue;
            }
            let Value::Str(path) = &value else {
                return stop(
                    "value.get_type() != Variant::STRING",
                    INVALID,
                    "Invalid value for \"script\" property, expected script path as String.",
                );
            };
            set_script(&object, &script(path)?)?;
        }
        Ok(Value::Object(object))
    }
}

/// `Object::set_script` of one that an engine class just made.
pub fn set_script(object: &Obj, script: &Value) -> Result<()> {
    let Value::Class(class) = script else {
        bail!("expected a script")
    };
    vm::give_script(object, class)
}

/// The script that bytes name by its path.
fn script(path: &str) -> Step<Value> {
    let known = path.starts_with("res://") && system::file_exists(&system::remapped(path)?)?;
    if !known || !path.to_lowercase().ends_with(".gd") {
        let why = format!("Invalid script path \"{path}\".");
        return stop(
            "path.is_empty() || !path.begins_with(\"res://\") || !ResourceLoader::exists(path, \
             \"Script\")",
            INVALID,
            &why,
        );
    }
    match vm::load_or_null(path)? {
        script @ Value::Class(_) => Ok(script),
        _ => {
            let why = format!("Can't load script at path \"{path}\".");
            stop("script.is_null()", INVALID, &why)
        }
    }
}

/// `to_byte_array`.
pub fn to_bytes(value: &Value) -> Result<Value> {
    let Value::Packed(t, a) = value else {
        bail!("expected a packed array")
    };
    let mut out = vec![];
    match t {
        T::PackedStringArray => {
            for s in a.items.borrow().iter() {
                out.extend(s.to_text()?.as_bytes());
                out.push(0);
            }
        }
        _ => raw(*t, &a.items.borrow(), &mut out)?,
    }
    Ok(from_raw(T::PackedByteArray, &out))
}

#[cfg(test)]
mod tests {
    use super::{super::value::array, *};

    #[test]
    fn values_go_both_ways() {
        let values = array(vec![
            Value::Int(-3),
            Value::Int(1 << 40),
            Value::Float(0.1),
            text("héllo"),
            math(T::Vector3i, [1., -2., 3.]),
            from_raw(T::PackedByteArray, &[1, 2, 3, 4, 5]),
        ]);
        let bytes = encode(&values, false).unwrap().unwrap();
        assert_eq!(bytes.len() % 4, 0);
        let (read, size) = decode(&bytes, false).unwrap().unwrap();
        assert_eq!(size, bytes.len());
        assert!(read.same(&values));
    }

    #[test]
    fn bytes_cut_short_have_no_value() {
        let bytes = encode(&text("hello"), false).unwrap().unwrap();
        for end in 0..bytes.len() {
            assert!(decode(&bytes[..end], false).unwrap().is_none());
        }
    }
}

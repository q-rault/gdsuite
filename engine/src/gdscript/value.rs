//! Variant values, with Godot's equality, text and conversion rules.
use super::{object::Obj, typing, vm};
use anyhow::{Result, bail, ensure};
use gdanalyzer::engine::engine;
use gdanalyzer::types::{DataType, TypeKind, VariantType as T};
use indexmap::IndexMap;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Rc<str>),
    Name(Rc<str>),
    Path(Rc<str>),
    /// Vectors, colors and transforms. Each component already has the
    /// precision of its type. Bases and transforms hold their columns.
    Math(T, Rc<[f64]>),
    Array(Rc<Arr>),
    Packed(T, Rc<Arr>),
    Dict(Rc<Dict>),
    Callable(Rc<Callable>),
    Signal(Obj, Rc<str>),
    /// The default value of RID, Callable and Signal, or the null an engine
    /// method returns for an object.
    Empty(T),
    Object(Obj),
    Class(Rc<vm::Class>),
    /// The name of an engine class, singleton or built-in type.
    Native(Rc<str>),
}

#[derive(Default)]
pub struct Arr {
    pub items: RefCell<Vec<Value>>,
    pub ty: Option<Rc<DataType>>,
    pub readonly: Cell<bool>,
}

#[derive(Default)]
pub struct Dict {
    pub map: RefCell<IndexMap<Key, (Value, Value)>>,
    pub ty: Option<Rc<[DataType; 2]>>,
    pub readonly: Cell<bool>,
}

pub enum Callable {
    Method(Value, Rc<str>),
    Lambda(vm::Lambda),
    Utility(Rc<str>),
    Bind(Value, Vec<Value>),
    Unbind(Value, usize),
    Resume(Rc<vm::Task>),
    /// Calls `_draw` of a CanvasItem again.
    Redraw(Obj),
}

/// What Godot hashes: `String` and `StringName` with the same text are one key.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Nil,
    Bool(bool),
    Int(i64),
    Float(u64),
    Text(Rc<str>),
    Path(Rc<str>),
    Math(T, Vec<u64>),
    List(T, Vec<Key>),
    Pointer(usize, Rc<str>),
}

pub fn text(s: impl AsRef<str>) -> Value {
    Value::Str(s.as_ref().into())
}

pub fn array(items: Vec<Value>) -> Value {
    Value::Array(Rc::new(Arr {
        items: items.into(),
        ..Default::default()
    }))
}

pub fn packed_ints(t: T, items: impl IntoIterator<Item = i64>) -> Value {
    let items: Vec<_> = items.into_iter().map(Value::Int).collect();
    let items = Arr {
        items: items.into(),
        ..Default::default()
    };
    Value::Packed(t, items.into())
}

impl Arr {
    /// A value converted to the type of the elements.
    pub fn element(&self, packed: Option<T>, v: Value) -> Result<Value> {
        match (packed, &self.ty) {
            (Some(t), _) => {
                let (element, _) = packed_element(t);
                let v = v.cast(element)?;
                Ok(match (t, v) {
                    (T::PackedByteArray, Value::Int(i)) => Value::Int(i as u8 as i64),
                    (T::PackedInt32Array, Value::Int(i)) => Value::Int(i as i32 as i64),
                    (T::PackedFloat32Array, Value::Float(f)) => Value::Float(f as f32 as f64),
                    (_, v) => v,
                })
            }
            (_, Some(ty)) => v.convert(ty),
            _ => Ok(v),
        }
    }
}

impl Dict {
    pub fn get(&self, key: &Value) -> Option<Value> {
        self.map.borrow().get(&key.key()).map(|(_, v)| v.clone())
    }
    pub fn set(&self, key: Value, value: Value) -> Result<()> {
        ensure!(!self.readonly.get(), "Dictionary is in read-only state.");
        let (key, value) = match &self.ty {
            Some(ty) => (key.convert(&ty[0])?, value.convert(&ty[1])?),
            None => (key, value),
        };
        let hash = key.key();
        let mut map = self.map.borrow_mut();
        // The first key stays: its type does not follow later writes.
        let old = match map.get_mut(&hash) {
            Some(slot) => Some(std::mem::replace(&mut slot.1, value)),
            None => map.insert(hash, (key, value)).map(|slot| slot.1),
        };
        drop(map);
        drop(old);
        Ok(())
    }
}

pub fn packed_element(t: T) -> (T, usize) {
    match t {
        T::PackedByteArray => (T::Int, 1),
        T::PackedInt32Array => (T::Int, 4),
        T::PackedInt64Array => (T::Int, 8),
        T::PackedFloat32Array => (T::Float, 4),
        T::PackedFloat64Array => (T::Float, 8),
        T::PackedStringArray => (T::String, 0),
        T::PackedVector2Array => (T::Vector2, 8),
        T::PackedVector3Array => (T::Vector3, 12),
        T::PackedColorArray => (T::Color, 16),
        T::PackedVector4Array => (T::Vector4, 16),
        _ => (T::Nil, 0),
    }
}

/// How many components a math type has, and whether they are integers.
pub fn components(t: T) -> Option<(usize, bool)> {
    Some(match t {
        T::Vector2 => (2, false),
        T::Vector2i => (2, true),
        T::Rect2 => (4, false),
        T::Rect2i => (4, true),
        T::Vector3 => (3, false),
        T::Vector3i => (3, true),
        T::Transform2D | T::Aabb => (6, false),
        T::Vector4 | T::Plane | T::Quaternion | T::Color => (4, false),
        T::Vector4i => (4, true),
        T::Basis => (9, false),
        T::Transform3D => (12, false),
        T::Projection => (16, false),
        _ => return None,
    })
}

pub fn math(t: T, parts: impl IntoIterator<Item = f64>) -> Value {
    let integers = components(t).is_some_and(|c| c.1);
    Value::Math(
        t,
        parts
            .into_iter()
            .map(|c| {
                if integers {
                    c as i64 as i32 as f64
                } else {
                    c as f32 as f64
                }
            })
            .collect(),
    )
}

/// C's `"%.*f"`. Godot's Windows build rounds a number halfway between two
/// others away from zero, where Linux takes the even one, as Rust does.
pub fn fixed(n: f64, places: usize) -> String {
    let halves = n * 2f64.powi(places as i32 + 1);
    let tie = halves.trunc() == halves && format!("{n:.*}", places + 1).ends_with('5');
    let n = match tie && cfg!(windows) {
        true if n > 0. => n.next_up(),
        true => n.next_down(),
        false => n,
    };
    format!("{n:.places$}")
}

/// `String::num`.
pub fn num(n: f64, decimals: i32) -> String {
    if n.is_nan() {
        return "nan".into();
    }
    if n.is_infinite() {
        return if n < 0. { "-inf" } else { "inf" }.into();
    }
    // A negative precision falls back to the six decimals of "%lf".
    let places = if decimals < 0 { 6 } else { decimals.min(32) };
    let mut s = fixed(n, places as usize);
    if s.contains('.') {
        s.truncate(s.trim_end_matches('0').len());
        if s.ends_with('.') {
            s.push('0');
        }
    }
    s
}

/// `String::num_real` of a `double`, or of a `float` when `single`.
pub fn num_real(n: f64, single: bool, trailing: bool) -> String {
    if !n.is_finite() {
        return num(n, 0);
    }
    if n == n as i64 as f64 {
        return format!("{}{}", n as i64, if trailing { ".0" } else { "" });
    }
    let mut decimals = if single { 6 } else { 14 };
    if n.abs() > 10. {
        decimals -= n.abs().log10().floor() as i32;
    }
    num(n, decimals)
}

/// `rtos_fix`: the shortest text that reads back as the same number.
fn shortest(n: f64) -> String {
    if n == 0. {
        return "0".into();
    }
    if !n.is_finite() {
        return num(n, 0);
    }
    let single = n as f32 as f64 == n;
    let scientific = if single {
        format!("{:e}", n as f32)
    } else {
        format!("{n:e}")
    };
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let (most, least) = (if single { 9 } else { 15 }, -4);
    if exponent < least || exponent >= most {
        return format!(
            "{mantissa}e{}{:02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.abs()
        );
    }
    if single {
        format!("{}", n as f32)
    } else {
        format!("{n}")
    }
}

pub fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x0b' => out.push_str("\\v"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out
}

fn escape_multiline(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// A basis as Godot writes it: rows, where values hold columns.
pub fn rows(c: &[f64]) -> Vec<f64> {
    (0..3)
        .flat_map(|r| [c[r], c[r + 3], c[r + 6]])
        .chain(c.get(9..).unwrap_or(&[]).iter().copied())
        .collect()
}

impl Value {
    pub fn kind(&self) -> T {
        match self {
            Self::Nil => T::Nil,
            Self::Bool(_) => T::Bool,
            Self::Int(_) => T::Int,
            Self::Float(_) => T::Float,
            Self::Str(_) => T::String,
            Self::Name(_) => T::StringName,
            Self::Path(_) => T::NodePath,
            Self::Math(t, _) | Self::Packed(t, _) | Self::Empty(t) => *t,
            Self::Array(_) => T::Array,
            Self::Dict(_) => T::Dictionary,
            Self::Callable(_) => T::Callable,
            Self::Signal(..) => T::Signal,
            Self::Object(_) | Self::Class(_) | Self::Native(_) => T::Object,
        }
    }

    pub fn as_text(&self) -> Option<Rc<str>> {
        match self {
            Self::Str(s) | Self::Name(s) | Self::Path(s) => Some(s.clone()),
            _ => None,
        }
    }
    pub fn to_text(&self) -> Result<Rc<str>> {
        match self.as_text() {
            Some(s) => Ok(s),
            None => bail!("expected a String, found {}", self.kind().name()),
        }
    }
    pub fn to_float(&self) -> Result<f64> {
        Ok(match self {
            Self::Int(i) => *i as f64,
            Self::Float(f) => *f,
            Self::Bool(b) => *b as i64 as f64,
            _ => bail!("expected a number, found {}", self.kind().name()),
        })
    }
    pub fn to_int(&self) -> Result<i64> {
        Ok(match self {
            Self::Int(i) => *i,
            Self::Float(f) => *f as i64,
            Self::Bool(b) => *b as i64,
            _ => bail!("expected a number, found {}", self.kind().name()),
        })
    }
    pub fn items(&self) -> Option<Vec<Value>> {
        match self {
            Self::Array(a) | Self::Packed(_, a) => Some(a.items.borrow().clone()),
            _ => None,
        }
    }

    /// Whether what a callable is bound to still exists.
    pub fn is_alive(&self) -> bool {
        let Self::Callable(c) = self else {
            return true;
        };
        match &**c {
            Callable::Method(Self::Object(o), _) | Callable::Redraw(o) => !o.freed.get(),
            Callable::Lambda(l) => l.is_alive(),
            Callable::Bind(inner, _) | Callable::Unbind(inner, _) => inner.is_alive(),
            Callable::Resume(task) => task.is_waiting(),
            _ => true,
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Self::Nil | Self::Empty(_) => false,
            Self::Bool(b) => *b,
            Self::Int(i) => *i != 0,
            Self::Float(f) => *f != 0.,
            Self::Str(s) | Self::Name(s) | Self::Path(s) => !s.is_empty(),
            Self::Math(..) => !self.same(&super::ops::default(self.kind())),
            Self::Array(a) | Self::Packed(_, a) => !a.items.borrow().is_empty(),
            Self::Dict(d) => !d.map.borrow().is_empty(),
            Self::Object(o) => !o.freed.get(),
            _ => true,
        }
    }

    pub fn key(&self) -> Key {
        let pointer = |p: usize| Key::Pointer(p, "".into());
        let bits = |f: f64| if f == 0. { 0 } else { f.to_bits() };
        match self {
            Self::Nil | Self::Empty(T::Object) => Key::Nil,
            Self::Empty(t) => Key::Pointer(0, t.name().into()),
            Self::Bool(b) => Key::Bool(*b),
            Self::Int(i) => Key::Int(*i),
            Self::Float(f) => Key::Float(bits(*f)),
            Self::Str(s) | Self::Name(s) => Key::Text(s.clone()),
            Self::Path(s) => Key::Path(s.clone()),
            Self::Math(t, c) => Key::Math(*t, c.iter().map(|f| bits(*f)).collect()),
            Self::Array(a) | Self::Packed(_, a) => Key::List(
                self.kind(),
                a.items.borrow().iter().map(Self::key).collect(),
            ),
            Self::Dict(d) => Key::List(
                T::Dictionary,
                d.map
                    .borrow()
                    .iter()
                    .flat_map(|(k, (_, v))| [k.clone(), v.key()])
                    .collect(),
            ),
            Self::Object(o) => pointer(o.id as usize),
            Self::Signal(o, name) => Key::Pointer(o.id as usize, name.clone()),
            Self::Callable(c) => match &**c {
                Callable::Method(Self::Object(o), name) => {
                    Key::Pointer(o.id as usize, name.clone())
                }
                Callable::Method(Self::Class(c), name) => {
                    Key::Pointer(Rc::as_ptr(c) as usize, name.clone())
                }
                Callable::Utility(name) => Key::Pointer(0, name.clone()),
                _ => pointer(Rc::as_ptr(c) as *const u8 as usize),
            },
            Self::Class(c) => pointer(Rc::as_ptr(c) as usize),
            Self::Native(name) => Key::Pointer(1, name.clone()),
        }
    }

    /// `==` between values of comparable types.
    pub fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Int(a), Self::Float(b)) | (Self::Float(b), Self::Int(a)) => *a as f64 == *b,
            (Self::Float(a), Self::Float(b)) => a == b,
            (Self::Math(t, a), Self::Math(u, b)) => t == u && a == b,
            (Self::Path(a), Self::Str(b)) | (Self::Str(b), Self::Path(a)) => a == b,
            (Self::Array(a), Self::Array(b)) => {
                Rc::ptr_eq(a, b) || {
                    let (a, b) = (a.items.borrow(), b.items.borrow());
                    a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| a.identical(b))
                }
            }
            (Self::Dict(a), Self::Dict(b)) => {
                Rc::ptr_eq(a, b) || {
                    let (a, b) = (a.map.borrow(), b.map.borrow());
                    a.len() == b.len()
                        && a.iter()
                            .all(|(k, (_, v))| b.get(k).is_some_and(|(_, w)| v.identical(w)))
                }
            }
            (Self::Nil | Self::Empty(T::Object), Self::Object(o))
            | (Self::Object(o), Self::Nil | Self::Empty(T::Object)) => o.freed.get(),
            _ => self.key() == other.key(),
        }
    }

    /// How containers compare their elements: also by type.
    pub fn identical(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.same(other)
    }

    /// How arrays search: both kinds of text are the same, and NaN is itself.
    pub fn found(&self, wanted: &Self) -> bool {
        match (self, wanted) {
            (Self::Str(a) | Self::Name(a), Self::Str(b) | Self::Name(b)) => a == b,
            (Self::Float(a), Self::Float(b)) if a.is_nan() && b.is_nan() => true,
            _ => self.identical(wanted),
        }
    }

    /// What `print` and `str` show.
    pub fn show(&self) -> Result<String> {
        let real = |f: f64| num_real(f, true, true);
        let vector = |c: &[f64]| {
            let parts: Vec<_> = c.iter().map(|f| real(*f)).collect();
            format!("({})", parts.join(", "))
        };
        Ok(match self {
            Self::Nil => "<null>".into(),
            Self::Bool(b) => b.to_string(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => num_real(*f, false, true),
            Self::Str(s) | Self::Name(s) | Self::Path(s) => s.to_string(),
            Self::Math(t, c) => match t {
                T::Vector2i | T::Vector3i | T::Vector4i => {
                    let parts: Vec<_> = c.iter().map(|f| format!("{f}")).collect();
                    format!("({})", parts.join(", "))
                }
                T::Rect2i => format!("[P: ({}, {}), S: ({}, {})]", c[0], c[1], c[2], c[3]),
                T::Rect2 => format!("[P: {}, S: {}]", vector(&c[..2]), vector(&c[2..])),
                T::Aabb => format!("[P: {}, S: {}]", vector(&c[..3]), vector(&c[3..])),
                T::Plane => format!(
                    "[N: {}, D: {}]",
                    vector(&c[..3]),
                    num_real(c[3], true, false)
                ),
                T::Quaternion => {
                    let parts: Vec<_> = c.iter().map(|f| num_real(*f, true, false)).collect();
                    format!("({})", parts.join(", "))
                }
                T::Color => {
                    let parts: Vec<_> = c.iter().map(|f| num(*f, 4)).collect();
                    format!("({})", parts.join(", "))
                }
                T::Transform2D | T::Basis | T::Transform3D | T::Projection => {
                    let (size, names) = match t {
                        T::Transform2D => (2, "XYO"),
                        T::Projection => (4, "XYZW"),
                        _ => (3, "XYZO"),
                    };
                    let parts: Vec<_> = c
                        .chunks(size)
                        .zip(names.chars())
                        .map(|(c, name)| format!("{name}: {}", vector(c)))
                        .collect();
                    format!("[{}]", parts.join(", "))
                }
                _ => vector(c),
            },
            Self::Array(a) | Self::Packed(_, a) => {
                let items = a.items.borrow().clone();
                let parts: Vec<_> = items.iter().map(Self::nested).collect::<Result<_>>()?;
                format!("[{}]", parts.join(", "))
            }
            Self::Dict(d) => {
                let pairs: Vec<_> = d.map.borrow().values().cloned().collect();
                let parts: Vec<_> = pairs
                    .iter()
                    .map(|(k, v)| Ok(format!("{}: {}", k.nested()?, v.nested()?)))
                    .collect::<Result<_>>()?;
                if parts.is_empty() {
                    "{  }".into()
                } else {
                    format!("{{ {} }}", parts.join(", "))
                }
            }
            Self::Empty(T::Rid) => "RID(0)".into(),
            Self::Empty(T::Object) => "<Object#null>".into(),
            Self::Empty(T::Callable) => "null::null".into(),
            Self::Empty(_) => "null::[signal]".into(),
            Self::Object(o) => o.show()?,
            Self::Class(c) => format!("<GDScript#{}>", c.id),
            Self::Native(_) => bail!("text of an engine class is unsupported"),
            Self::Signal(o, name) => format!("{}::[signal]{name}", o.class_name()),
            Self::Callable(c) => match &**c {
                Callable::Method(Self::Object(o), name) if o.freed.get() => {
                    format!("null::{name}")
                }
                Callable::Method(Self::Object(o), name) => {
                    let script = o.class.as_ref().and_then(|c| {
                        c.global_name()
                            .or_else(|| Some(c.file().into()).filter(|f: &String| !f.is_empty()))
                    });
                    let script = script.map_or_else(String::new, |s| format!("({s})"));
                    format!("{}{script}::{name}", o.class_name())
                }
                Callable::Method(Self::Class(_), name) => format!("GDScript::{name}"),
                Callable::Method(Self::Native(_), name) => {
                    format!("GDScriptNativeClass::{name}")
                }
                Callable::Method(v, name) => format!("{}::{name}", v.kind().name()),
                Callable::Lambda(l) => l.name(),
                Callable::Utility(name) => {
                    let scope = if super::builtins::is_gdscript_utility(name) {
                        "@GDScript"
                    } else {
                        "@GlobalScope"
                    };
                    format!("{scope}::{name}")
                }
                Callable::Bind(inner, _) | Callable::Unbind(inner, _) => inner.show()?,
                Callable::Resume(_) => "GDScriptFunctionState::resume".into(),
                Callable::Redraw(_) => "CanvasItem::_redraw_callback".into(),
            },
        })
    }

    fn nested(&self) -> Result<String> {
        Ok(match self {
            Self::Str(s) => format!("\"{}\"", escape(s)),
            Self::Name(s) => format!("&\"{}\"", escape(s)),
            Self::Path(s) => format!("^\"{}\"", escape(s)),
            _ => self.show()?,
        })
    }

    /// `var_to_str`.
    pub fn write(&self) -> Result<String> {
        let list = |items: &[Value]| -> Result<String> {
            Ok(items
                .iter()
                .map(Self::write)
                .collect::<Result<Vec<_>>>()?
                .join(", "))
        };
        Ok(match self {
            Self::Nil => "null".into(),
            Self::Bool(_) | Self::Int(_) => self.show()?,
            Self::Float(f) => {
                let s = shortest(*f);
                if f.is_finite() && !s.contains(['.', 'e']) {
                    s + ".0"
                } else {
                    s
                }
            }
            Self::Str(s) => format!("\"{}\"", escape_multiline(s)),
            Self::Name(s) => format!("&\"{}\"", escape(s)),
            Self::Path(s) => format!("NodePath(\"{}\")", escape(s)),
            Self::Math(t, c) => {
                let c = match t {
                    T::Basis | T::Transform3D => rows(c),
                    _ => c.to_vec(),
                };
                let parts: Vec<_> = c.iter().map(|f| shortest(*f)).collect();
                format!("{}({})", t.name(), parts.join(", "))
            }
            Self::Array(a) => {
                let body = format!("[{}]", list(&a.items.borrow())?);
                match &a.ty {
                    Some(ty) => format!("Array[{}]({body})", type_name(ty)),
                    None => body,
                }
            }
            Self::Packed(T::PackedByteArray, a) if !a.items.borrow().is_empty() => {
                bail!("text of a non-empty PackedByteArray is unsupported")
            }
            Self::Packed(t, a) => {
                let items = a.items.borrow();
                let body = match packed_element(*t).0 {
                    T::Float => items
                        .iter()
                        .map(|v| v.to_float().map(shortest))
                        .collect::<Result<Vec<_>>>()?
                        .join(", "),
                    T::Int | T::String => list(&items)?,
                    _ => items
                        .iter()
                        .flat_map(|v| match v {
                            Self::Math(_, c) => c.iter().map(|f| shortest(*f)).collect(),
                            _ => vec![],
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                };
                format!("{}({body})", t.name())
            }
            Self::Dict(d) => {
                let mut pairs: Vec<_> = d.map.borrow().values().cloned().collect();
                super::ops::sort(&mut pairs, |(a, _), (b, _)| super::ops::order(a, b))?;
                let body = if pairs.is_empty() {
                    "{}".into()
                } else {
                    let lines = pairs
                        .iter()
                        .map(|(k, v)| Ok(format!("{}: {}", k.write()?, v.write()?)))
                        .collect::<Result<Vec<_>>>()?;
                    format!("{{\n{}\n}}", lines.join(",\n"))
                };
                match &d.ty {
                    Some(ty) => format!(
                        "Dictionary[{}, {}]({body})",
                        type_name(&ty[0]),
                        type_name(&ty[1])
                    ),
                    None => body,
                }
            }
            Self::Empty(T::Object) => "null".into(),
            Self::Empty(t) => format!("{}()", t.name()),
            Self::Callable(_) => "Callable()".into(),
            Self::Signal(..) => "Signal()".into(),
            Self::Object(o) if o.freed.get() => "null".into(),
            Self::Native(name) if engine().classes.contains_key(&**name) => {
                "Object(GDScriptNativeClass,\"script\":null)\n".into()
            }
            _ => bail!("text of an object is unsupported"),
        })
    }

    /// The conversions Godot makes without being asked.
    pub fn cast(self, t: T) -> Result<Self> {
        if self.kind() == t || t == T::Nil {
            return Ok(self);
        }
        Ok(match (t, &self) {
            (T::Object, Self::Nil) => self,
            (T::Bool, Self::Int(_) | Self::Float(_)) => Self::Bool(self.truthy()),
            (T::Int, Self::Bool(_) | Self::Float(_)) => Self::Int(self.to_int()?),
            (T::Float, Self::Bool(_) | Self::Int(_)) => Self::Float(self.to_float()?),
            (T::String, Self::Name(s) | Self::Path(s)) => Self::Str(s.clone()),
            (T::StringName, Self::Str(s)) => Self::Name(s.clone()),
            (T::NodePath, Self::Str(s)) => Self::Path(s.clone()),
            (
                T::Vector2
                | T::Vector2i
                | T::Rect2
                | T::Rect2i
                | T::Vector3
                | T::Vector3i
                | T::Vector4
                | T::Vector4i,
                Self::Math(from, c),
            ) if components(t).map(|c| c.0) == components(*from).map(|c| c.0)
                && components(t) != components(*from)
                && !matches!(from, T::Plane | T::Quaternion | T::Color) =>
            {
                math(t, c.iter().copied())
            }
            (T::Basis, Self::Math(T::Quaternion, _))
            | (T::Transform3D | T::Transform2D | T::Projection, Self::Math(..))
            | (T::Color, Self::Str(_)) => super::ops::construct(t, vec![self])?,
            (T::Array, Self::Packed(_, a)) => array(a.items.borrow().clone()),
            (_, Self::Array(a)) if packed_element(t).0 != T::Nil => {
                let target = Arr::default();
                for item in a.items.borrow().iter() {
                    let item = target.element(Some(t), item.clone())?;
                    target.items.borrow_mut().push(item);
                }
                Self::Packed(t, target.into())
            }
            (from, _) if typing::convertible(self.kind(), from) => bail!(
                "converting {} to {} is unsupported",
                self.kind().name(),
                t.name()
            ),
            _ => bail!("{} isn't a {}", self.kind().name(), t.name()),
        })
    }

    /// The value a typed variable, parameter or element takes.
    pub fn convert(self, ty: &DataType) -> Result<Self> {
        if ty.unknown || ty.is_meta_type || !ty.is_set() {
            return Ok(self);
        }
        match ty.kind {
            TypeKind::Builtin => {
                let element = ty.container_element_types.first();
                match (ty.builtin_type, element, &self) {
                    (T::Array, Some(element), Self::Array(a)) if typed(element) => {
                        if a.ty.as_ref().is_some_and(|t| t.same_as(element)) {
                            return Ok(self);
                        }
                        // Only a literal or a default gets here untyped.
                        ensure!(
                            a.ty.is_none(),
                            "Trying to assign an array of type \"{}\" to a variable of type \"{}\".",
                            a.ty.as_ref().map(|t| type_name(t)).unwrap_or_default(),
                            type_name(element)
                        );
                        let items = a
                            .items
                            .borrow()
                            .iter()
                            .map(|v| v.clone().convert(element))
                            .collect::<Result<Vec<_>>>()?;
                        Ok(Self::Array(Rc::new(Arr {
                            items: items.into(),
                            ty: Some(element.clone().into()),
                            readonly: false.into(),
                        })))
                    }
                    (T::Array, Some(element), Self::Packed(..)) if typed(element) => {
                        self.cast(T::Array)?.convert(ty)
                    }
                    (T::Dictionary, Some(_), Self::Dict(d))
                        if ty.container_element_types.iter().any(typed) =>
                    {
                        let types = [
                            ty.get_container_element_type_or_variant(0),
                            ty.get_container_element_type_or_variant(1),
                        ];
                        if d.ty
                            .as_ref()
                            .is_some_and(|t| t[0].same_as(&types[0]) && t[1].same_as(&types[1]))
                        {
                            return Ok(self);
                        }
                        ensure!(d.ty.is_none(), "dictionary types differ");
                        let target = Dict {
                            ty: Some(types.into()),
                            ..Default::default()
                        };
                        let pairs: Vec<_> = d.map.borrow().values().cloned().collect();
                        for (k, v) in pairs {
                            target.set(k, v)?;
                        }
                        Ok(Self::Dict(target.into()))
                    }
                    _ => self.cast(ty.builtin_type),
                }
            }
            TypeKind::Enum => self.cast(T::Int),
            TypeKind::Native | TypeKind::Script | TypeKind::Class => {
                ensure!(
                    matches!(self, Self::Nil | Self::Empty(T::Object)) || self.is(ty)?,
                    "Trying to assign value of type '{}' to a variable of type '{}'.",
                    self.kind().name(),
                    ty.to_string_strict()
                );
                Ok(self)
            }
            _ => Ok(self),
        }
    }

    /// The `is` operator.
    pub fn is(&self, ty: &DataType) -> Result<bool> {
        Ok(match ty.kind {
            TypeKind::Variant => true,
            TypeKind::Enum => matches!(self, Self::Int(_)),
            TypeKind::Builtin => {
                self.kind() == ty.builtin_type
                    && match (ty.container_element_types.first(), self) {
                        (Some(e), Self::Array(a)) if typed(e) => {
                            a.ty.as_ref().is_some_and(|t| t.same_as(e))
                        }
                        (Some(e), Self::Dict(d)) if typed(e) => d.ty.as_ref().is_some_and(|t| {
                            t[0].same_as(e)
                                && t[1].same_as(&ty.get_container_element_type_or_variant(1))
                        }),
                        _ => true,
                    }
            }
            TypeKind::Native => match self {
                Self::Object(o) => o.is_native(&ty.native_type),
                Self::Class(_) => vm::inherits("GDScript", &ty.native_type),
                Self::Native(_) => ty.native_type == "Object",
                _ => false,
            },
            TypeKind::Script | TypeKind::Class => match self {
                Self::Object(o) => {
                    let wanted = vm::class_of(ty)?;
                    o.class
                        .as_ref()
                        .is_some_and(|c| c.chain().iter().any(|c| Rc::ptr_eq(c, &wanted)))
                }
                _ => false,
            },
            _ => bail!("type test on an unresolved type"),
        })
    }
}

pub fn typed(ty: &DataType) -> bool {
    !ty.unknown && !matches!(ty.kind, TypeKind::Variant | TypeKind::Unresolved)
}

pub fn type_name(ty: &DataType) -> String {
    match ty.kind {
        TypeKind::Builtin => ty.builtin_type.name().into(),
        TypeKind::Enum => "int".into(),
        TypeKind::Native => ty.native_type.clone(),
        TypeKind::Variant => "Variant".into(),
        _ => ty.to_string_strict(),
    }
}

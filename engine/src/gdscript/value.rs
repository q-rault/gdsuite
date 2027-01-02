//! Variant values, with Godot's equality, text and conversion rules.
use super::{extension, object::Obj, typing, vm};
use anyhow::{Result, bail, ensure};
use gdanalyzer::types::{DataType, TypeKind, VariantType as T};
use indexmap::IndexMap;
use std::{
    cell::{Cell, Ref, RefCell, RefMut},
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
    /// The identifier of a RID, which is never zero.
    Rid(u64),
    Object(Obj),
    Class(Rc<vm::Class>),
    /// The name of an engine class, singleton or built-in type.
    Native(Rc<str>),
}

/// The elements of a container. An extension can hold pointers to some of them: what
/// it wrote there is taken back before anything else looks.
#[derive(Default)]
pub struct Shared<C> {
    content: RefCell<C>,
    lent: Cell<bool>,
}

impl<C: Default> Shared<C> {
    fn settle(&self) {
        if self.lent.get() {
            extension::settle(self.address());
        }
    }
    /// What tells this container from the others.
    pub fn address(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }
    pub fn set_lent(&self, lent: bool) {
        self.lent.set(lent);
    }
    /// The elements without what an extension wrote since.
    pub fn content(&self) -> &RefCell<C> {
        &self.content
    }

    pub fn borrow(&self) -> Ref<'_, C> {
        self.settle();
        self.content.borrow()
    }
    pub fn borrow_mut(&self) -> RefMut<'_, C> {
        if self.lent.get() {
            self.settle();
            extension::take_back(self.address());
            self.lent.set(false);
        }
        self.content.borrow_mut()
    }
    pub fn replace(&self, content: C) -> C {
        std::mem::replace(&mut *self.borrow_mut(), content)
    }
    pub fn take(&self) -> C {
        self.replace(C::default())
    }
}
impl<C> From<C> for Shared<C> {
    fn from(content: C) -> Self {
        Self {
            content: content.into(),
            lent: Cell::new(false),
        }
    }
}

#[derive(Default)]
pub struct Arr {
    pub items: Shared<Vec<Value>>,
    pub ty: Option<Rc<DataType>>,
    pub readonly: Cell<bool>,
}

#[derive(Default)]
pub struct Dict {
    pub map: Shared<IndexMap<Key, (Value, Value)>>,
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
    /// Emits `settings_changed` of ProjectSettings.
    SettingsChanged,
    /// One an extension made.
    Custom(extension::Custom),
}

/// What Godot hashes: `String` and `StringName` with the same text are one key.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Nil,
    Bool(bool),
    Int(i64),
    Float(u64),
    Text(Rc<str>),
    /// A StringName inside of an array, where it is not the String.
    Name(Rc<str>),
    Path(Rc<str>),
    Math(T, Vec<u64>),
    List(T, Vec<Key>),
    Pointer(usize, Rc<str>),
    Custom(extension::CustomKey),
    /// A callable with bound arguments, or without the last ones when negative. Which
    /// ones are bound doesn't matter.
    Bound(Box<Key>, isize),
    /// A method of a built-in value, by its hash.
    Hash(u32),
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
                let v = match (t, v) {
                    (T::PackedByteArray | T::PackedInt32Array, Value::Float(f)) => {
                        Value::Int(super::scalars::to_i32(f).into())
                    }
                    (_, v) => v,
                };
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
        self.insert(key, value);
        Ok(())
    }
    /// Writes a pair without looking at the types of the dictionary.
    pub fn insert(&self, key: Value, value: Value) {
        let hash = key.key();
        let mut map = self.map.borrow_mut();
        // The first key stays: its type does not follow later writes.
        let old = match map.get_mut(&hash) {
            Some(slot) => Some(std::mem::replace(&mut slot.1, value)),
            None => map.insert(hash, (key, value)).map(|slot| slot.1),
        };
        drop(map);
        drop(old);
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

/// C's `"%.*f"`. The library of Godot's Windows build makes 17 digits first,
/// then rounds those, a half away from zero. Others round the exact number, as
/// Rust does.
pub fn fixed(n: f64, places: usize) -> String {
    if !cfg!(windows) || !n.is_finite() {
        return format!("{n:.places$}");
    }
    // A number halfway between two with 17 digits takes the one nearer zero.
    let exact = format!("{:.60e}", n.abs());
    let (exact, _) = exact.split_once('e').unwrap_or((&exact, "0"));
    let rounded = format!("{:.16e}", n.abs());
    let (rounded, power) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let known = match exact[18..].trim_end_matches('0') {
        "5" => &exact[..18],
        _ => rounded,
    };
    let mut digits: Vec<u8> = known.bytes().filter(|c| *c != b'.').collect();
    // How many digits are before the point. Those after it are kept or cut.
    let whole = power.parse().unwrap_or(0) + 1;
    let kept = whole + places as i32;
    if let Ok(kept) = usize::try_from(kept)
        && kept < digits.len()
    {
        let up = digits[kept] >= b'5';
        digits.truncate(kept);
        digits.insert(0, b'0');
        let mut carry = up;
        for digit in digits.iter_mut().rev().take_while(|_| up) {
            if !carry {
                break;
            }
            carry = *digit == b'9';
            *digit = if carry { b'0' } else { *digit + 1 };
        }
    } else {
        digits.insert(0, b'0');
        if kept < 0 {
            digits.truncate(1);
        }
    }
    // The first digit is now that before the whole ones.
    let digit = |power: i32| {
        let at = usize::try_from(whole - power).ok();
        char::from(at.and_then(|at| digits.get(at)).copied().unwrap_or(b'0'))
    };
    let mut out = String::from(if n.is_sign_negative() { "-" } else { "" });
    let mut above: String = (0..=whole.max(0)).rev().map(digit).collect();
    above.drain(..above.len() - above.trim_start_matches('0').len().max(1));
    out += &above;
    if places > 0 {
        out.push('.');
        out.extend((1..=places as i32).map(|place| digit(-place)));
    }
    out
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
    // Godot writes it in 324 characters.
    if s.len() > 324 {
        s.truncate(if cfg!(windows) { 0 } else { 324 });
    }
    if s.contains('.') {
        s.truncate(s.trim_end_matches('0').len());
        if s.ends_with('.') {
            s.push('0');
        }
    }
    s
}

/// `rtos`: `String::num` without a number of decimals.
pub fn rtos(n: f64) -> String {
    let digits = if n.abs() > 10. {
        n.abs().log10().floor() as i32
    } else {
        0
    };
    num(n, 14 - digits)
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
        decimals -= match single {
            true => (n.abs() as f32).log10().floor() as i32,
            false => n.abs().log10().floor() as i32,
        };
    }
    num(n, decimals)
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

pub fn escape_multiline(s: &str) -> String {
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
            Self::Rid(_) => T::Rid,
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

    /// A RID of this identifier.
    pub fn rid(id: u64) -> Self {
        match id {
            0 => Self::Empty(T::Rid),
            id => Self::Rid(id),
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
            Self::Float(f) => super::scalars::to_i64(*f),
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

    /// The numbers of a math type.
    pub fn components(&self) -> Option<&[f64]> {
        match self {
            Self::Math(_, c) => Some(c),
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
            Callable::Custom(custom) => custom.is_valid(),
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
        let bits = |f: f64| match f {
            0. => 0,
            f if f.is_nan() => f64::NAN.to_bits(),
            f => f.to_bits(),
        };
        let inside = |v: &Self| match v {
            Self::Name(s) => Key::Name(s.clone()),
            v => v.key(),
        };
        match self {
            Self::Nil | Self::Empty(T::Object) => Key::Nil,
            Self::Empty(t) => Key::Pointer(0, t.name().into()),
            Self::Rid(id) => Key::Pointer(*id as usize, T::Rid.name().into()),
            Self::Bool(b) => Key::Bool(*b),
            Self::Int(i) => Key::Int(*i),
            Self::Float(f) => Key::Float(bits(*f)),
            Self::Str(s) | Self::Name(s) => Key::Text(s.clone()),
            Self::Path(s) => Key::Path(s.clone()),
            Self::Math(t, c) => Key::Math(*t, c.iter().map(|f| bits(*f)).collect()),
            // A NaN inside is not even itself: only the same container has the same key.
            Self::Array(a) if a.items.borrow().iter().any(Self::is_nan) => {
                Key::Pointer(Rc::as_ptr(a) as usize, "nan".into())
            }
            Self::Dict(d) if d.map.borrow().values().any(|(_, v)| v.is_nan()) => {
                Key::Pointer(Rc::as_ptr(d) as usize, "nan".into())
            }
            Self::Array(a) | Self::Packed(_, a) => {
                Key::List(self.kind(), a.items.borrow().iter().map(inside).collect())
            }
            Self::Dict(d) => Key::List(
                T::Dictionary,
                d.map
                    .borrow()
                    .iter()
                    .flat_map(|(k, (_, v))| [k.clone(), inside(v)])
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
                Callable::Method(Self::Nil, name) => Key::Pointer(0, name.clone()),
                Callable::Method(Self::Native(class), name) => {
                    Key::Pointer(2, format!("{class}.{name}").into())
                }
                Callable::Method(..) => Key::Hash(self.hash().unwrap_or(0)),
                Callable::Utility(name) => Key::Pointer(3, name.clone()),
                Callable::Bind(inner, bound) => {
                    Key::Bound(inner.key().into(), bound.len() as isize)
                }
                Callable::Unbind(inner, count) => {
                    Key::Bound(inner.key().into(), -(*count as isize))
                }
                Callable::Custom(_) => Key::Custom(extension::CustomKey(c.clone())),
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
            (Self::Array(a), Self::Array(b)) => Self::equal_items(a, b, 0),
            (Self::Dict(a), Self::Dict(b)) => Self::equal_entries(a, b, 0),
            (Self::Packed(t, a), Self::Packed(u, b)) => {
                let (a, b) = (a.items.borrow(), b.items.borrow());
                t == u && a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| a.same(b))
            }
            (Self::Nil | Self::Empty(T::Object), Self::Object(o))
            | (Self::Object(o), Self::Nil | Self::Empty(T::Object)) => o.freed.get(),
            _ => self.key() == other.key(),
        }
    }

    /// `==` between values of the same type.
    pub fn identical(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.same(other)
    }
    /// `Variant::hash_compare`: the same type and value, where NaN is itself.
    pub fn hash_compare(&self, other: &Self) -> bool {
        self.strict(other, 0, true)
    }
    /// How containers compare their elements. There only the NaN of a float, and not that
    /// of a vector or a packed array, is different from itself.
    fn strict(&self, other: &Self, depth: i64, semantic: bool) -> bool {
        let close = |a: f64, b: f64| a == b || (a.is_nan() && b.is_nan());
        self.kind() == other.kind()
            && match (self, other) {
                (Self::Float(a), Self::Float(b)) if semantic => close(*a, *b),
                (Self::Math(_, a), Self::Math(_, b)) => {
                    a.iter().zip(b.iter()).all(|(a, b)| close(*a, *b))
                }
                (Self::Packed(_, a), Self::Packed(_, b)) => {
                    let (a, b) = (a.items.borrow(), b.items.borrow());
                    a.len() == b.len()
                        && a.iter()
                            .zip(b.iter())
                            .all(|(a, b)| a.strict(b, depth, true))
                }
                (Self::Array(a), Self::Array(b)) => Self::equal_items(a, b, depth),
                (Self::Dict(a), Self::Dict(b)) => Self::equal_entries(a, b, depth),
                _ => self.same(other),
            }
    }
    /// Two containers deeper than the limit are the same.
    fn too_deep(depth: i64) -> bool {
        const MAX_RECURSION: i64 = 100;
        if depth > MAX_RECURSION {
            super::faults::report("Max recursion reached", "");
        }
        depth > MAX_RECURSION
    }
    /// `Array::recursive_equal`. Each level counts for two.
    fn equal_items(a: &Rc<Arr>, b: &Rc<Arr>, depth: i64) -> bool {
        if Rc::ptr_eq(a, b) {
            return true;
        }
        let (a, b) = (a.items.borrow(), b.items.borrow());
        a.len() == b.len()
            && (Self::too_deep(depth)
                || a.iter()
                    .zip(b.iter())
                    .all(|(a, b)| a.strict(b, depth + 2, false)))
    }
    /// `Dictionary::recursive_equal`.
    pub fn equal_entries(a: &Rc<Dict>, b: &Rc<Dict>, depth: i64) -> bool {
        if Rc::ptr_eq(a, b) {
            return true;
        }
        let (a, b) = (a.map.borrow(), b.map.borrow());
        a.len() == b.len()
            && (Self::too_deep(depth)
                || a.iter().all(|(key, (_, v))| {
                    b.get(key)
                        .is_some_and(|(_, w)| w.strict(v, depth + 2, false))
                }))
    }

    /// How arrays search: both kinds of text are the same, and NaN is itself.
    pub fn found(&self, wanted: &Self) -> bool {
        match (self, wanted) {
            (Self::Str(a) | Self::Name(a), Self::Str(b) | Self::Name(b)) => a == b,
            _ => self.hash_compare(wanted),
        }
    }

    fn is_nan(&self) -> bool {
        matches!(self, Self::Float(f) if f.is_nan())
    }

    /// What `print` and `str` show.
    pub fn show(&self) -> Result<String> {
        self.show_inside(0)
    }
    /// `Variant::stringify`, this many containers deep.
    fn show_inside(&self, depth: usize) -> Result<String> {
        const MAX_RECURSION: usize = 100;
        if depth > MAX_RECURSION {
            let (kind, short) = match self {
                Self::Array(_) => ("array", "[...]"),
                Self::Dict(_) => ("dictionary", "{ ... }"),
                _ => ("", ""),
            };
            if !kind.is_empty() {
                let why = format!("Maximum {kind} recursion reached!");
                super::faults::report(&why, "");
                return Ok(short.into());
            }
        }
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
                let parts: Vec<_> = items
                    .iter()
                    .map(|v| v.nested(depth + 1))
                    .collect::<Result<_>>()?;
                format!("[{}]", parts.join(", "))
            }
            Self::Dict(d) => {
                let pairs: Vec<_> = d.map.borrow().values().cloned().collect();
                let parts: Vec<_> = pairs
                    .iter()
                    .map(|(k, v)| {
                        Ok(format!(
                            "{}: {}",
                            k.nested(depth + 1)?,
                            v.nested(depth + 1)?
                        ))
                    })
                    .collect::<Result<_>>()?;
                if parts.is_empty() {
                    "{  }".into()
                } else {
                    format!("{{ {} }}", parts.join(", "))
                }
            }
            Self::Empty(T::Rid) => "RID(0)".into(),
            Self::Rid(id) => format!("RID({})", *id as i64),
            Self::Empty(T::Object) => "<Object#null>".into(),
            Self::Empty(T::Callable) => "null::null".into(),
            Self::Empty(_) => "null::[signal]".into(),
            Self::Object(o) => o.show()?,
            Self::Class(c) => format!("({}):<GDScript#{}>", c.resource_path(), c.id),
            Self::Native(_) => bail!("text of an engine class is unsupported"),
            Self::Signal(o, name) if o.freed.get() => format!("null::[signal]{name}"),
            Self::Signal(o, name) => {
                let file = o.class.as_ref().map(|class| class.file());
                let file = file.filter(|file| !file.is_empty());
                let script = file.map_or_else(String::new, |file| format!("({file})"));
                format!("{}{script}::[signal]{name}", o.class_name())
            }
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
                Callable::Method(Self::Nil, name) => format!("null::{name}"),
                Callable::Method(v, name) => format!("{}::{name}", v.kind().name()),
                Callable::Lambda(l) => l.show(),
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
                Callable::SettingsChanged => "ProjectSettings::_emit_changed".into(),
                Callable::Custom(custom) => custom.show().to_string(),
            },
        })
    }

    fn nested(&self, depth: usize) -> Result<String> {
        Ok(match self {
            Self::Str(s) => format!("\"{}\"", escape(s)),
            Self::Name(s) => format!("&\"{}\"", escape(s)),
            Self::Path(s) => format!("^\"{}\"", escape(s)),
            _ => self.show_inside(depth)?,
        })
    }

    /// The conversion that `Variant` has in C++, which gives a default value when there
    /// is none.
    pub fn lenient(&self, t: T) -> Result<Self> {
        if self.kind() == t || t == T::Nil {
            return Ok(self.clone());
        }
        Ok(match (t, self) {
            (T::Bool, _) => Self::Bool(self.truthy()),
            (T::Int, Self::Str(s)) => Self::Int(super::strings::to_int(s)),
            (T::Float, Self::Str(s)) => Self::Float(super::strings::to_float(s)),
            (T::Int | T::Float, Self::Bool(_) | Self::Int(_) | Self::Float(_)) => {
                self.clone().cast(t)?
            }
            (T::String, _) => text(self.show()?),
            (T::StringName, Self::Str(s)) => Self::Name(s.clone()),
            (T::Color, Self::Int(i)) => {
                // `Color::hex`, of the red in the highest byte.
                let parts = (*i as u32).to_be_bytes();
                super::vectors::value(t, super::colors::hex(parts))
            }
            (
                T::Vector2 | T::Vector2i | T::Vector3 | T::Vector3i | T::Vector4 | T::Vector4i,
                Self::Math(
                    T::Vector2 | T::Vector2i | T::Vector3 | T::Vector3i | T::Vector4 | T::Vector4i,
                    c,
                ),
            ) => {
                let size = components(t).map_or(0, |(size, _)| size);
                let all = c.iter().copied().chain(std::iter::repeat(0.));
                math(t, all.take(size))
            }
            (T::Basis | T::Quaternion, Self::Math(T::Transform3D, c)) => {
                math(T::Basis, c[..9].iter().copied()).lenient(t)?
            }
            (T::Quaternion, Self::Math(T::Basis, _)) => {
                super::ops::construct(t, vec![self.clone()])?
            }
            (T::Projection, Self::Math(T::Basis | T::Quaternion | T::Transform2D, _)) => {
                self.lenient(T::Transform3D)?.lenient(t)?
            }
            (T::Object, _) => Self::Empty(t),
            (T::Rid, Self::Object(o)) => {
                let has = o.call_native("has_method", &[text("get_rid")])?;
                match has.is_some_and(|has| has.truthy()) {
                    true => super::vm::call_method(self, "get_rid", vec![])?.lenient(t)?,
                    false => Self::Empty(t),
                }
            }
            (_, Self::Packed(_, a)) if packed_element(t).0 != T::Nil => {
                Self::Array(a.clone()).cast(t)?
            }
            _ if typing::convertible(self.kind(), t) => self.clone().cast(t)?,
            _ => super::ops::default(t),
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
            (T::NodePath, Self::Str(s)) => super::strings::path(s),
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
            (T::Basis | T::Transform3D | T::Transform2D | T::Projection, Self::Math(from, _))
                if typing::convertible(*from, t) =>
            {
                super::ops::construct(t, vec![self])?
            }
            (T::Color, Self::Str(_)) => super::ops::construct(t, vec![self])?,
            (T::Color, Self::Int(_)) => self.lenient(t)?,
            (T::Array, Self::Packed(_, a)) => array(a.items.borrow().clone()),
            (_, Self::Array(a)) if packed_element(t).0 != T::Nil => {
                let target = Arr::default();
                for item in a.items.borrow().iter() {
                    let item = match (packed_element(t).0, item) {
                        (T::Int, Self::Float(_)) => item.clone(),
                        (wanted, _) => item.lenient(wanted)?,
                    };
                    let item = target.element(Some(t), item)?;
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

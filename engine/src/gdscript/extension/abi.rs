//! The memory of Godot's types as `gdextension_interface.h` and the bindings built on
//! it know them. What they only pass around is a pointer of ours.
use super::{Callback, Library, lend, objects, unsupported};
use crate::gdscript::{
    members::{ArgumentInfo, Property},
    ops,
    value::{Arr, Dict, Value, components, math, packed_element, rows},
};
use anyhow::{Result, bail};
use gdanalyzer::types::{ALL_VARIANT_TYPES, VariantType as T};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{c_char, c_void},
    ptr::{null, null_mut},
    rc::Rc,
};

pub type Ptr = *mut c_void;
pub type Const = *const c_void;
pub type Args = *const Const;
pub type Object = crate::gdscript::object::Object;

pub fn kind(index: u32) -> T {
    match ALL_VARIANT_TYPES.get(index as usize) {
        Some((t, _)) => *t,
        None => unsupported(&format!("the Variant type {index}")),
    }
}

/// What tells a name from the others: there is one for each text, for good.
pub fn immortal(name: &str) -> &'static str {
    match name {
        "" => "",
        name => name_entry(name).text,
    }
}
#[repr(C)]
pub struct Name {
    pub text: &'static str,
    value: Rc<str>,
}
pub fn name_entry(name: &str) -> &'static Name {
    thread_local! {
        static NAMES: RefCell<HashMap<&'static str, &'static Name>> = RefCell::default();
    }
    NAMES.with(|names| {
        if let Some(known) = names.borrow().get(name) {
            return *known;
        }
        let text: &'static str = Box::leak(name.into());
        let value = name.into();
        let entry: &'static Name = Box::leak(Box::new(Name { text, value }));
        names.borrow_mut().insert(text, entry);
        entry
    })
}

/// A `StringName`. Null is the empty one.
pub unsafe fn name(p: Const) -> Rc<str> {
    match unsafe { p.cast::<*const Name>().read().as_ref() } {
        Some(entry) => entry.value.clone(),
        None => "".into(),
    }
}
/// A `String`, whose characters an extension can change in place. They end with a zero.
pub type Text = Option<Box<Vec<u32>>>;
pub fn to_text(s: &str) -> Text {
    chars(s.chars().map(u32::from).collect())
}
pub fn chars(mut characters: Vec<u32>) -> Text {
    if characters.is_empty() {
        return None;
    }
    characters.push(0);
    Some(characters.into())
}
pub fn characters(text: &Text) -> &[u32] {
    match text {
        Some(text) => &text[..text.len().saturating_sub(1)],
        None => &[],
    }
}
pub fn from_text(text: &Text) -> Rc<str> {
    let all = characters(text).iter();
    all.map(|&c| char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect::<String>()
        .into()
}

/// The elements of a packed array, next to each other.
#[derive(Clone)]
pub struct Buffer {
    pub kind: T,
    /// Aligned for every type of element.
    words: Vec<u64>,
    len: usize,
}
impl Buffer {
    pub fn size(kind: T) -> usize {
        match kind {
            T::PackedStringArray => 8,
            _ => packed_element(kind).1,
        }
    }
    fn new(kind: T, items: &[Value]) -> Self {
        let size = Self::size(kind);
        let mut buffer = Self {
            kind,
            words: vec![0; (size * items.len()).div_ceil(8)],
            len: items.len(),
        };
        for (i, item) in items.iter().enumerate() {
            let at = buffer.at(i);
            unsafe {
                match (kind, item) {
                    (T::PackedByteArray, Value::Int(v)) => at.cast::<u8>().write(*v as u8),
                    (T::PackedInt32Array, Value::Int(v)) => at.cast::<i32>().write(*v as i32),
                    (T::PackedFloat32Array, Value::Float(v)) => at.cast::<f32>().write(*v as f32),
                    (_, item) => store(item, packed_element(kind).0, at),
                }
            }
        }
        buffer
    }
    pub fn at(&mut self, index: usize) -> Ptr {
        let start = self.words.as_mut_ptr().cast::<u8>();
        start.wrapping_add(index * Self::size(self.kind)).cast()
    }
    pub fn pointer(&mut self, index: i64) -> Ptr {
        match usize::try_from(index) {
            Ok(index) if index < self.len => self.at(index),
            _ => null_mut(),
        }
    }
    fn items(&mut self) -> Vec<Value> {
        (0..self.len)
            .map(|i| unsafe {
                let at = self.at(i);
                match self.kind {
                    T::PackedByteArray => Value::Int(at.cast::<u8>().read().into()),
                    T::PackedInt32Array => Value::Int(at.cast::<i32>().read().into()),
                    T::PackedFloat32Array => Value::Float(at.cast::<f32>().read().into()),
                    kind => load(packed_element(kind).0, at),
                }
            })
            .collect()
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        if self.kind == T::PackedStringArray {
            for i in 0..self.len {
                unsafe { destroy(T::String, self.at(i)) };
            }
        }
    }
}
/// A packed array outside of a Variant. Without a buffer it is empty.
#[repr(C)]
pub struct Packed {
    unused: usize,
    pub buffer: Option<Box<Buffer>>,
}
impl Packed {
    pub fn lend(kind: T, array: &Arr) -> Self {
        let items = array.items.content().borrow();
        let buffer = (!items.is_empty()).then(|| Buffer::new(kind, &items).into());
        Self { unused: 0, buffer }
    }
    pub fn items(&mut self) -> Vec<Value> {
        self.buffer.as_mut().map_or(vec![], |b| b.items())
    }
}

/// The bytes the value of a type takes, outside of a Variant.
pub fn size(t: T) -> usize {
    match t {
        T::Nil => 24,
        T::Bool => 1,
        T::Callable | T::Signal => 16,
        t if packed_element(t).0 != T::Nil => 16,
        t => components(t).map_or(8, |(count, _)| count * 4),
    }
}

/// Writes a value as `t`, over memory that holds nothing. `T::Nil` stands for a Variant.
pub unsafe fn store(value: &Value, t: T, out: Ptr) {
    unsafe {
        match t {
            T::Nil => out.cast::<Variant>().write(Variant::new(value)),
            T::Bool => out.cast::<u8>().write(value.truthy().into()),
            T::Int => out.cast::<i64>().write(value.to_int().unwrap_or(0)),
            T::Float => out.cast::<f64>().write(value.to_float().unwrap_or(0.)),
            T::String => {
                let text = value.as_text().and_then(|s| to_text(&s));
                out.cast::<Text>().write(text);
            }
            T::StringName => {
                let text = value.as_text().unwrap_or_default();
                let entry = (!text.is_empty()).then(|| name_entry(&text));
                out.cast::<Option<&Name>>().write(entry);
            }
            T::NodePath => {
                let text = value.as_text().filter(|s| !s.is_empty());
                out.cast::<Option<Box<Rc<str>>>>().write(text.map(Box::new));
            }
            T::Rid => match value {
                Value::Empty(_) | Value::Nil => out.cast::<u64>().write(0),
                _ => unsupported("giving a RID to an extension"),
            },
            T::Object => out.cast::<*const Object>().write(objects::pointer(value)),
            T::Callable | T::Signal => {
                let empty = matches!(value, Value::Empty(_) | Value::Nil);
                let held = (!empty).then(|| Box::new(value.clone()));
                out.cast::<Option<Box<Value>>>().write(held);
                out.cast::<usize>().add(1).write(0);
            }
            T::Array => {
                let array = match value {
                    Value::Array(a) => a.clone(),
                    _ => Rc::default(),
                };
                out.cast::<*const Arr>().write(Rc::into_raw(array));
            }
            T::Dictionary => {
                let dict = match value {
                    Value::Dict(d) => d.clone(),
                    _ => Rc::default(),
                };
                out.cast::<*const Dict>().write(Rc::into_raw(dict));
            }
            _ => {
                if let Some((_, integers)) = components(t) {
                    let parts = match value {
                        Value::Math(_, parts) => parts.clone(),
                        _ => unsupported(&format!("a {} without components", t.name())),
                    };
                    write_parts(&rowed(t, &parts), integers, out);
                } else {
                    let packed = match value {
                        Value::Packed(_, a) => {
                            drop(a.items.borrow());
                            Packed::lend(t, a)
                        }
                        _ => Packed::lend(t, &Arr::default()),
                    };
                    out.cast::<Packed>().write(packed);
                }
            }
        }
    }
}
/// Godot keeps the rows of a basis.
fn rowed(t: T, parts: &[f64]) -> Vec<f64> {
    match t {
        T::Basis | T::Transform3D => rows(parts),
        _ => parts.to_vec(),
    }
}
unsafe fn write_parts(parts: &[f64], integers: bool, out: Ptr) {
    for (i, part) in parts.iter().enumerate() {
        unsafe {
            match integers {
                true => out.cast::<i32>().add(i).write(*part as i32),
                false => out.cast::<f32>().add(i).write(*part as f32),
            }
        }
    }
}
unsafe fn read_parts(t: T, count: usize, integers: bool, from: Const) -> Value {
    let part = |i| unsafe {
        match integers {
            true => f64::from(from.cast::<i32>().add(i).read()),
            false => f64::from(from.cast::<f32>().add(i).read()),
        }
    };
    let parts: Vec<_> = (0..count).map(part).collect();
    math(t, rowed(t, &parts))
}

/// Reads what `store` or an extension wrote.
pub unsafe fn load(t: T, from: Const) -> Value {
    unsafe {
        match t {
            T::Nil => (*from.cast::<Variant>()).value(),
            T::Bool => Value::Bool(from.cast::<u8>().read() != 0),
            T::Int => Value::Int(from.cast::<i64>().read()),
            T::Float => Value::Float(from.cast::<f64>().read()),
            T::String => Value::Str(from_text(&*from.cast::<Text>())),
            T::StringName => Value::Name(name(from)),
            T::NodePath => {
                let held = &*from.cast::<Option<Box<Rc<str>>>>();
                Value::Path(held.as_ref().map_or_else(|| "".into(), |s| (**s).clone()))
            }
            T::Rid => match from.cast::<u64>().read() {
                0 => Value::Empty(T::Rid),
                _ => unsupported("the RID an extension gives"),
            },
            T::Object => objects::value(from.cast::<*const Object>().read()),
            T::Callable | T::Signal => {
                let held = &*from.cast::<Option<Box<Value>>>();
                held.as_ref().map_or(Value::Empty(t), |v| (**v).clone())
            }
            T::Array => Value::Array(array(from)),
            T::Dictionary => Value::Dict(dictionary(from)),
            _ => match components(t) {
                Some((count, integers)) => read_parts(t, count, integers, from),
                None => {
                    let packed = &mut *from.cast::<Packed>().cast_mut();
                    let items = packed.items().into();
                    Value::Packed(
                        t,
                        Rc::new(Arr {
                            items,
                            ..Arr::default()
                        }),
                    )
                }
            },
        }
    }
}
/// Another reference to the `Array` at this address.
pub unsafe fn array(from: Const) -> Rc<Arr> {
    unsafe {
        let held = from.cast::<*const Arr>().read();
        if held.is_null() {
            return Rc::default();
        }
        Rc::increment_strong_count(held);
        Rc::from_raw(held)
    }
}
pub unsafe fn dictionary(from: Const) -> Rc<Dict> {
    unsafe {
        let held = from.cast::<*const Dict>().read();
        if held.is_null() {
            return Rc::default();
        }
        Rc::increment_strong_count(held);
        Rc::from_raw(held)
    }
}

pub unsafe fn destroy(t: T, at: Ptr) {
    unsafe {
        match t {
            T::Nil => at.cast::<Variant>().read().destroy(),
            T::String => drop(at.cast::<Text>().replace(None)),
            T::NodePath => drop(at.cast::<Option<Box<Rc<str>>>>().replace(None)),
            T::Callable | T::Signal => drop(at.cast::<Option<Box<Value>>>().replace(None)),
            T::Array => {
                let held = at.cast::<*const Arr>().replace(null());
                if !held.is_null() {
                    drop(Rc::from_raw(held));
                }
            }
            T::Dictionary => {
                let held = at.cast::<*const Dict>().replace(null());
                if !held.is_null() {
                    drop(Rc::from_raw(held));
                }
            }
            t if packed_element(t).0 != T::Nil => {
                drop((*at.cast::<Packed>()).buffer.take());
            }
            _ => {}
        }
    }
}
/// Writes over a value that is there.
pub unsafe fn assign(value: &Value, t: T, at: Ptr) {
    unsafe {
        destroy(t, at);
        store(value, t, at);
    }
}

/// Godot's `Variant`: its type, then the value or a pointer to it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Variant {
    pub kind: u32,
    unused: u32,
    data: [u64; 2],
}
impl Default for Variant {
    fn default() -> Self {
        Self::of(T::Nil)
    }
}
impl Variant {
    fn of(t: T) -> Self {
        Self {
            kind: t as u32,
            unused: 0,
            data: [0; 2],
        }
    }
    fn is_boxed(t: T) -> bool {
        components(t).is_some() && size(t) > 16
    }

    pub fn new(value: &Value) -> Self {
        let t = value.kind();
        let mut made = Self::of(t);
        let data = made.data.as_mut_ptr().cast::<c_void>();
        unsafe {
            match value {
                Value::Nil => {}
                Value::Packed(_, a) => data.cast::<*const Arr>().write(Rc::into_raw(a.clone())),
                _ if t == T::Object => {
                    let (id, held) = objects::hold(value);
                    data.cast::<i64>().write(id);
                    data.cast::<*const Object>().add(1).write(held);
                }
                _ if Self::is_boxed(t) => {
                    let mut room = Box::new([0u64; 8]);
                    store(value, t, room.as_mut_ptr().cast());
                    data.cast::<Box<[u64; 8]>>().write(room);
                }
                _ => store(value, t, data),
            }
        }
        made
    }

    /// Where the value is. For a packed array, a copy that is taken back later.
    pub fn inside(&mut self, t: T) -> Ptr {
        let data = self.data.as_mut_ptr().cast::<c_void>();
        unsafe {
            match t {
                T::Object => data.cast::<u64>().add(1).cast(),
                _ if Self::is_boxed(t) => data.cast::<Ptr>().read(),
                _ if packed_element(t).0 != T::Nil => {
                    let held = data.cast::<*const Arr>().read();
                    Rc::increment_strong_count(held);
                    lend::buffer(t, Rc::from_raw(held))
                }
                _ => data,
            }
        }
    }

    pub fn value(&self) -> Value {
        let data = self.data.as_ptr().cast::<c_void>();
        let t = kind(self.kind);
        unsafe {
            match t {
                T::Nil => Value::Nil,
                T::Object => {
                    let held = data.cast::<*const Object>().add(1).read();
                    objects::held(data.cast::<i64>().read(), held)
                }
                _ if Self::is_boxed(t) => load(t, data.cast::<Const>().read()),
                _ if packed_element(t).0 != T::Nil => Value::Packed(t, array(data)),
                _ => load(t, data),
            }
        }
    }

    pub fn destroy(mut self) {
        let data = self.data.as_mut_ptr().cast::<c_void>();
        let t = kind(self.kind);
        unsafe {
            match t {
                T::Nil => {}
                T::Object => {
                    let held = data.cast::<*const Object>().add(1).read();
                    objects::release(data.cast::<i64>().read(), held);
                }
                _ if Self::is_boxed(t) => drop(data.cast::<Box<[u64; 8]>>().read()),
                _ if packed_element(t).0 != T::Nil => destroy(T::Array, data),
                _ => destroy(t, data),
            }
        }
    }
}

/// The arguments of a call, until it returns.
pub struct Variants {
    held: Vec<Variant>,
    pointers: Vec<Const>,
}
impl Variants {
    pub fn new(values: &[Value]) -> Self {
        let held: Vec<_> = values.iter().map(Variant::new).collect();
        let pointers = held.iter().map(|v| std::ptr::from_ref(v).cast()).collect();
        Self { held, pointers }
    }
    pub fn pointers(&self) -> Args {
        self.pointers.as_ptr()
    }
}
impl Drop for Variants {
    fn drop(&mut self) {
        for v in self.held.drain(..) {
            v.destroy();
        }
    }
}
pub unsafe fn arguments(args: Args, count: i64) -> Vec<Value> {
    let read = |i| unsafe { load(T::Nil, args.add(i).read()) };
    (0..count.max(0) as usize).map(read).collect()
}

#[repr(C)]
#[derive(Default)]
pub struct CallError {
    pub error: i32,
    pub argument: i32,
    pub expected: i32,
}

#[repr(C)]
pub struct PropertyInfo {
    kind: u32,
    name: Const,
    class_name: Const,
    hint: u32,
    hint_string: Const,
    usage: u32,
}
impl PropertyInfo {
    pub unsafe fn read(&self) -> Property {
        unsafe {
            Property::described(ArgumentInfo {
                kind: self.kind.into(),
                name: name(self.name),
                class_name: name(self.class_name),
                hint: self.hint.into(),
                hint_string: from_text(&*self.hint_string.cast::<Text>()),
                usage: self.usage.into(),
            })
        }
    }
}
pub unsafe fn infos(list: *const PropertyInfo, count: i64) -> Vec<Property> {
    let read = |i| unsafe { (*list.add(i)).read() };
    (0..count.max(0) as usize).map(read).collect()
}

#[repr(C)]
pub struct MethodInfo {
    pub name: Const,
    pub userdata: Ptr,
    pub call: Option<unsafe extern "C" fn(Ptr, Ptr, Args, i64, *mut Variant, *mut CallError)>,
    pub ptrcall: Option<unsafe extern "C" fn(Ptr, Ptr, Args, Ptr)>,
    pub flags: u32,
    pub returns: u8,
    pub return_info: *const PropertyInfo,
    pub return_metadata: u32,
    pub argument_count: u32,
    pub arguments: *const PropertyInfo,
    pub argument_metadata: *const u32,
    pub default_count: u32,
    pub defaults: *const *const Variant,
}
#[repr(C)]
pub struct VirtualMethodInfo {
    pub name: Const,
    pub flags: u32,
    pub return_info: PropertyInfo,
    pub return_metadata: u32,
    pub argument_count: u32,
    pub arguments: *const PropertyInfo,
    pub argument_metadata: *const u32,
}

pub type CallVirtual = unsafe extern "C" fn(Ptr, Args, Ptr);
pub type GetMember = unsafe extern "C" fn(Ptr, Const, *mut Variant) -> u8;
pub type Notification = unsafe extern "C" fn(Ptr, i32, u8);

/// What an extension says of a class, in the latest of the versions of this structure
/// that changes its members.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClassInfo {
    pub is_virtual: u8,
    pub is_abstract: u8,
    pub is_exposed: u8,
    pub is_runtime: u8,
    pub icon_path: Const,
    pub set: Option<unsafe extern "C" fn(Ptr, Const, *const Variant) -> u8>,
    pub get: Option<GetMember>,
    pub get_property_list: Callback,
    pub free_property_list: Callback,
    pub can_revert: Option<unsafe extern "C" fn(Ptr, Const) -> u8>,
    pub get_revert: Option<GetMember>,
    pub validate_property: Callback,
    pub notification: Option<Notification>,
    pub to_string: Option<unsafe extern "C" fn(Ptr, *mut u8, Ptr)>,
    pub reference: Callback,
    pub unreference: Callback,
    pub create: Option<unsafe extern "C" fn(Ptr, u8) -> *const Object>,
    pub free: Option<unsafe extern "C" fn(Ptr, Ptr)>,
    pub recreate: Callback,
    pub get_virtual: Option<unsafe extern "C" fn(Ptr, Const, u32) -> Option<CallVirtual>>,
    pub get_virtual_data: Option<unsafe extern "C" fn(Ptr, Const, u32) -> Ptr>,
    pub call_virtual: Option<unsafe extern "C" fn(Ptr, Const, Ptr, Args, Ptr)>,
    pub userdata: Ptr,
}
/// The third version: functions that take fewer arguments, no icon, and a RID.
#[repr(C)]
pub struct ClassInfo3 {
    pub flags: [u8; 4],
    /// From `set` to `free`.
    pub functions: [Callback; 13],
    pub recreate: Callback,
    pub get_virtual: Callback,
    pub get_virtual_data: Callback,
    pub call_virtual: Callback,
    pub get_rid: Callback,
    pub userdata: Ptr,
}
impl ClassInfo3 {
    /// A function that ignores its last arguments can be given them: in the calling
    /// conventions of these platforms, the caller passes and removes them.
    #[allow(
        clippy::missing_transmute_annotations,
        reason = "the types are those of the fields"
    )]
    pub fn latest(&self) -> ClassInfo {
        use std::mem::transmute as same;
        let f = &self.functions;
        unsafe {
            ClassInfo {
                is_virtual: self.flags[0],
                is_abstract: self.flags[1],
                is_exposed: self.flags[2],
                is_runtime: self.flags[3],
                icon_path: null(),
                set: same::<Callback, _>(f[0]),
                get: same::<Callback, _>(f[1]),
                get_property_list: f[2],
                free_property_list: f[3],
                can_revert: same::<Callback, _>(f[4]),
                get_revert: same::<Callback, _>(f[5]),
                validate_property: f[6],
                notification: same::<Callback, _>(f[7]),
                to_string: same::<Callback, _>(f[8]),
                reference: f[9],
                unreference: f[10],
                create: same::<Callback, _>(f[11]),
                free: same::<Callback, _>(f[12]),
                recreate: self.recreate,
                get_virtual: same::<Callback, _>(self.get_virtual),
                get_virtual_data: same::<Callback, _>(self.get_virtual_data),
                call_virtual: same::<Callback, _>(self.call_virtual),
                userdata: self.userdata,
            }
        }
    }
}

/// The first version, of Godot 4.1.
#[repr(C)]
pub struct ClassInfo1 {
    pub flags: [u8; 2],
    /// From `set` to `get_revert`.
    pub members: [Callback; 6],
    pub notification: Option<unsafe extern "C" fn(Ptr, i32)>,
    /// From `to_string` to `free`.
    pub functions: [Callback; 5],
    pub get_virtual: Callback,
    pub get_rid: Callback,
    pub userdata: Ptr,
}
impl ClassInfo1 {
    #[allow(
        clippy::missing_transmute_annotations,
        reason = "the types are those of the fields"
    )]
    pub fn latest(&self) -> ClassInfo {
        let [set, get, list, free_list, can_revert, get_revert] = self.members;
        let [to_string, reference, unreference, create, free] = self.functions;
        let notification = unsafe { std::mem::transmute::<_, Callback>(self.notification) };
        ClassInfo3 {
            flags: [self.flags[0], self.flags[1], 1, 0],
            functions: [
                set,
                get,
                list,
                free_list,
                can_revert,
                get_revert,
                None,
                notification,
                to_string,
                reference,
                unreference,
                create,
                free,
            ],
            recreate: None,
            get_virtual: self.get_virtual,
            get_virtual_data: None,
            call_virtual: None,
            get_rid: self.get_rid,
            userdata: self.userdata,
        }
        .latest()
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BindingCallbacks {
    pub create: Option<unsafe extern "C" fn(Ptr, Ptr) -> Ptr>,
    pub free: Option<unsafe extern "C" fn(Ptr, Ptr, Ptr)>,
    pub reference: Option<unsafe extern "C" fn(Ptr, Ptr, u8) -> u8>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CustomInfo {
    pub userdata: Ptr,
    pub token: Ptr,
    pub object: i64,
    pub call: Option<unsafe extern "C" fn(Ptr, Args, i64, *mut Variant, *mut CallError)>,
    pub is_valid: Option<unsafe extern "C" fn(Ptr) -> u8>,
    pub free: Option<unsafe extern "C" fn(Ptr)>,
    pub hash: Option<unsafe extern "C" fn(Ptr) -> u32>,
    pub equal: Option<unsafe extern "C" fn(Ptr, Ptr) -> u8>,
    pub less_than: Callback,
    pub to_string: Option<unsafe extern "C" fn(Ptr, *mut u8, Ptr)>,
    /// Only the second version has it.
    pub argument_count: Option<unsafe extern "C" fn(Ptr, *mut u8) -> i64>,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MainLoop {
    pub startup: Callback,
    pub shutdown: Callback,
    pub frame: Callback,
}
#[repr(C)]
pub struct Initialization {
    pub minimum_level: i32,
    pub userdata: Ptr,
    pub initialize: Option<unsafe extern "C" fn(Ptr, i32)>,
    pub deinitialize: Option<unsafe extern "C" fn(Ptr, i32)>,
}
impl Default for Initialization {
    fn default() -> Self {
        Self {
            minimum_level: 0,
            userdata: null_mut(),
            initialize: None,
            deinitialize: None,
        }
    }
}
pub type Lookup = unsafe extern "C" fn(*const c_char) -> Callback;
pub type Entry = unsafe extern "C" fn(Lookup, *const Library, *mut Initialization) -> u8;

/// The value of an operator, by the index of the interface.
pub fn evaluate(op: u32, a: &Value, b: &Value) -> Result<Value> {
    use gdanalyzer::ast::BinaryOp as Op;
    let op = match op {
        0 => Op::CompEqual,
        1 => Op::CompNotEqual,
        2 => Op::CompLess,
        3 => Op::CompLessEqual,
        4 => Op::CompGreater,
        5 => Op::CompGreaterEqual,
        6 => Op::Addition,
        7 => Op::Subtraction,
        8 => Op::Multiplication,
        9 => Op::Division,
        10 => return ops::negate(a),
        11 => return Ok(a.clone()),
        12 => Op::Modulo,
        13 => Op::Power,
        14 => Op::BitLeftShift,
        15 => Op::BitRightShift,
        16 => Op::BitAnd,
        17 => Op::BitOr,
        18 => Op::BitXor,
        19 => match a {
            Value::Int(i) => return Ok(Value::Int(!i)),
            _ => return Err(ops::invalid_unary("~", a)),
        },
        20 => Op::LogicAnd,
        21 => Op::LogicOr,
        22 => return Ok(Value::Bool(a.truthy() != b.truthy())),
        23 => return Ok(Value::Bool(!a.truthy())),
        24 => Op::ContentTest,
        _ => bail!("the operator {op} doesn't exist"),
    };
    ops::binary(op, a, b)
}
pub const OPERATORS: [&str; 25] = [
    "==", "!=", "<", "<=", ">", ">=", "+", "-", "*", "/", "unary-", "unary+", "%", "**", "<<",
    ">>", "&", "|", "^", "~", "and", "or", "xor", "not", "in",
];

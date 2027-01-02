//! Calls from extensions. The interface gives them plain function pointers, without anything to
//! say which method they are for: each method takes one of the functions made here.
use super::{
    abi::{
        self, Args, CallError, Const, Object, Ptr, Variant, arguments, assign, destroy, load, store,
    },
    objects, unsupported,
};
use crate::gdscript::{
    builtins, classdb,
    faults::{CallFaultKind, Fault, report},
    object::{Native, Obj},
    ops, typing,
    value::{Value, packed_element},
    vm,
};
use anyhow::{Context, Result};
use gdanalyzer::{
    engine::Method,
    types::{ALL_VARIANT_TYPES, VariantType as T},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// The type of what a pointer to an argument points to. `T::Nil` stands for a Variant.
pub fn raw_type(ty: &str) -> T {
    if ty.contains('*') {
        unsupported(&format!("the type {ty} of a method an extension uses"));
    }
    typing::engine_type(ty).0
}

/// Memory for a value of any type.
pub struct Room {
    t: T,
    words: [u64; 8],
}
impl Room {
    pub fn new(value: &Value, t: T) -> Self {
        let mut room = Self { t, words: [0; 8] };
        unsafe { store(value, t, room.address_mut()) };
        room
    }
    pub fn empty(t: T) -> Self {
        match t {
            T::Nil | T::Object => Self::new(&Value::Nil, t),
            t => Self::new(&ops::default(t), t),
        }
    }
    pub fn address(&self) -> Const {
        self.words.as_ptr().cast()
    }
    pub fn address_mut(&mut self) -> Ptr {
        self.words.as_mut_ptr().cast()
    }
    /// What an extension returned there. It gives the reference it took to a counted object.
    pub fn returned(&self, ty: &str) -> Value {
        let value = unsafe { load(self.t, self.address()) };
        if is_counted(ty)
            && let Some(held) = unsafe { self.address().cast::<*const Object>().read().as_ref() }
        {
            drop(unsafe { Obj::from_raw(held) });
        }
        value
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        unsafe { destroy(self.t, self.address_mut()) };
    }
}
/// Whether a pointer to an object of this type is a reference to it, as `Ref<T>` is.
fn is_counted(ty: &str) -> bool {
    matches!(typing::engine_type(ty), (T::Object, Some(class)) if vm::inherits(class, "RefCounted"))
}

/// Says how a call failed. An error that isn't one of the call stops the project once the
/// extension returns.
pub fn tell(e: anyhow::Error, out: *mut CallError) {
    let mut told = CallError::default();
    match e.downcast_ref::<Fault>() {
        Some(Fault::Call(fault)) => {
            (told.error, told.expected) = match &fault.kind {
                CallFaultKind::NoMethod => (1, 0),
                CallFaultKind::Argument { at, expected, .. } => {
                    told.argument = *at as i32;
                    (2, *expected as i32)
                }
                CallFaultKind::TooMany(n) => (3, *n as i32),
                CallFaultKind::TooFew(n) | CallFaultKind::Unbound(n) => (4, *n as i32),
                CallFaultKind::NoInstance => (5, 0),
            };
        }
        Some(Fault::Script(why)) => {
            report(why, "");
            told.error = 1;
        }
        None => vm::record_error(e),
    }
    if let Some(out) = unsafe { out.as_mut() } {
        *out = told;
    }
}
/// The result of a call, as a Variant over memory that holds nothing.
pub unsafe fn finish(result: Result<Value>, out: *mut Variant, error: *mut CallError) {
    if let Some(error) = unsafe { error.as_mut() } {
        *error = CallError::default();
    }
    let value = result.unwrap_or_else(|e| {
        tell(e, error);
        Value::Nil
    });
    if !out.is_null() {
        unsafe { out.write(Variant::new(&value)) };
    }
}

// ---- Methods of classes ----

pub struct Bind {
    class: &'static str,
    name: &'static str,
    method: Method,
    defaults: Vec<Value>,
    /// The types the extension passes and expects. None are known for some older versions.
    types: Option<Types>,
}
#[derive(Clone)]
struct Types {
    ret: String,
    args: Vec<String>,
}

/// The hashes that only the extension API gives: those of built-in types and utility
/// functions, and those methods had before. `conformance/hashes.py` says how they are written.
fn hashes_of(name: &str) -> Option<&'static str> {
    use std::sync::OnceLock;
    static HASHES: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let known = HASHES.get_or_init(|| {
        let lines = include_str!("hashes.txt").lines();
        lines.filter_map(|line| line.split_once(' ')).collect()
    });
    known.get(name).copied()
}
fn hash_of(name: &str, hash: i64) -> Option<&'static str> {
    hashes_of(name)?.split(' ').find_map(|known| {
        let end = known.find([':', '=']).unwrap_or(known.len());
        (known[..end].parse() == Ok(hash)).then(|| &known[end..])
    })
}

/// The hash of a method of a built-in type, or 0 when there is none.
pub fn builtin_hash(name: &str) -> u32 {
    let first = hashes_of(name).and_then(|known| known.split([' ', ':', '=']).next());
    first.and_then(|hash| hash.parse().ok()).unwrap_or(0)
}

pub fn method_bind(class: &str, name: &str, hash: i64) -> Option<&'static Bind> {
    type Known = HashMap<(&'static str, &'static str, i64), &'static Bind>;
    thread_local! {
        static BINDS: RefCell<Known> = RefCell::default();
    }
    let key = (abi::immortal(class), abi::immortal(name), hash);
    if let Some(known) = BINDS.with(|binds| binds.borrow().get(&key).copied()) {
        return Some(known);
    }
    let found = classdb::bound_method(class, name).unwrap_or_else(|e| {
        vm::record_error(e);
        None
    });
    let (owner, current, defaults) = found?;
    let old = hash_of(&format!("{owner}.{name}"), hash);
    if current != hash && old.is_none() {
        let why = "has changed and no compatibility fallback has been provided. Please open an \
                   issue.";
        report(&format!("Method '{class}.{name}' {why}"), "");
        return None;
    }
    let method = vm::native_member(class, |c| c.method_info(name).cloned())?;
    let today = Types {
        ret: method.ret.clone(),
        args: method.args.clone(),
    };
    let types = match old.filter(|_| current != hash) {
        None | Some("=") => Some(today),
        Some(old) => old[old.len().min(1)..]
            .trim_end_matches(')')
            .split_once('(')
            .map(|(ret, args)| {
                let args = args.split(',').filter(|a| !a.is_empty());
                Types {
                    ret: ret.into(),
                    args: args.map(Into::into).collect(),
                }
            }),
    };
    let bind: &'static Bind = Box::leak(Box::new(Bind {
        class: key.0,
        name: key.1,
        method,
        defaults,
        types,
    }));
    BINDS.with(|binds| binds.borrow_mut().insert(key, bind));
    Some(bind)
}

impl Bind {
    fn types(&self) -> &Types {
        self.types.as_ref().unwrap_or_else(|| {
            unsupported(&format!(
                "the older signature of {}.{}() that an extension was built for",
                self.class, self.name
            ))
        })
    }
    fn call(&self, object: Option<Obj>, mut args: Vec<Value>) -> Result<Value> {
        // An extension passes them all. Without one, a method behaves the same.
        while args.len() + self.defaults.len() > self.method.args.len()
            && args.len() <= self.method.args.len()
            && let Some(last) = args.last()
        {
            let from_end = self.method.args.len() - args.len();
            let default = self.defaults.iter().rev().nth(from_end);
            if !default.is_some_and(|d| d.kind() == last.kind() && d.same(last)) {
                break;
            }
            args.pop();
        }
        if self.method.is_static {
            return vm::static_call(self.class, &self.method, self.name, args);
        }
        let object =
            object.with_context(|| format!("{}.{} without an object", self.class, self.name))?;
        if let Native::Proxy(value) = &object.native_data {
            return vm::call_method(value, self.name, args);
        }
        if let Some(value) = objects::count(&object, self.name) {
            return Ok(value);
        }
        let result = object.call_native(self.name, &args)?;
        result.with_context(|| format!("{}.{}() is unsupported", self.class, self.name))
    }
}

pub unsafe extern "C" fn bind_call(
    bind: *const Bind,
    object: *const Object,
    args: Args,
    count: i64,
    out: *mut Variant,
    error: *mut CallError,
) {
    unsafe {
        (*bind).types();
        let args = arguments(args, count);
        finish((*bind).call(objects::at(object), args), out, error);
    }
}
pub unsafe extern "C" fn bind_ptrcall(
    bind: *const Bind,
    object: *const Object,
    args: Args,
    out: Ptr,
) {
    let bind = unsafe { &*bind };
    let read = |(i, ty): (usize, &String)| unsafe { load(raw_type(ty), args.add(i).read()) };
    let types = bind.types();
    let args = types.args.iter().enumerate().map(read).collect();
    let value = bind.call(objects::at(object), args).unwrap_or_else(|e| {
        match e.downcast_ref::<Fault>() {
            Some(Fault::Script(why)) => report(why, ""),
            Some(Fault::Call(_)) => {}
            None => vm::record_error(e),
        }
        Value::Nil
    });
    let ty = &types.ret;
    if ty != "void" && !out.is_null() {
        unsafe { give(&value, ty, out) };
    }
}
/// Writes what a method returns where the caller has a value already.
unsafe fn give(value: &Value, ty: &str, out: Ptr) {
    let t = raw_type(ty);
    if is_counted(ty) {
        return unsafe { set_reference(out.cast(), objects::pointer(value)) };
    }
    let default;
    let value = match value {
        Value::Nil if t != T::Nil => {
            default = ops::default(t);
            &default
        }
        value => value,
    };
    unsafe { assign(value, t, out) };
}
/// `Ref<T>::operator=`.
pub unsafe fn set_reference(at: *mut *const Object, object: *const Object) {
    let new = objects::at(object);
    unsafe {
        let old = at.replace(object);
        new.map(Obj::into_raw);
        if !old.is_null() {
            drop(Obj::from_raw(old));
        }
    }
}

// ---- Functions ----

/// Ten times ten functions for each number.
macro_rules! table {
    ($f:ident; $($hundred:literal)*) => { [$(table!(@hundred $f, $hundred)),*] };
    (@hundred $f:ident, $h:expr) => {
        [
            table!(@ten $f, $h * 10), table!(@ten $f, $h * 10 + 1), table!(@ten $f, $h * 10 + 2),
            table!(@ten $f, $h * 10 + 3), table!(@ten $f, $h * 10 + 4), table!(@ten $f, $h * 10 + 5),
            table!(@ten $f, $h * 10 + 6), table!(@ten $f, $h * 10 + 7), table!(@ten $f, $h * 10 + 8),
            table!(@ten $f, $h * 10 + 9),
        ]
    };
    (@ten $f:ident, $t:expr) => {
        [
            $f::<{ ($t) * 10 }>, $f::<{ ($t) * 10 + 1 }>, $f::<{ ($t) * 10 + 2 }>,
            $f::<{ ($t) * 10 + 3 }>, $f::<{ ($t) * 10 + 4 }>, $f::<{ ($t) * 10 + 5 }>,
            $f::<{ ($t) * 10 + 6 }>, $f::<{ ($t) * 10 + 7 }>, $f::<{ ($t) * 10 + 8 }>,
            $f::<{ ($t) * 10 + 9 }>,
        ]
    };
}
type Table<F, const N: usize> = [[[F; 10]; 10]; N];
fn entry<F: Copy, const N: usize>(table: &Table<F, N>, index: usize) -> Option<F> {
    Some(table.get(index / 100)?[index / 10 % 10][index % 10])
}

/// What the functions of a table are for, in the order extensions asked.
struct Slots<S: 'static>(RefCell<Vec<Rc<S>>>, RefCell<HashMap<String, usize>>);
impl<S> Default for Slots<S> {
    fn default() -> Self {
        Self(RefCell::default(), RefCell::default())
    }
}
impl<S> Slots<S> {
    fn get(&self, index: usize) -> Rc<S> {
        self.0.borrow()[index].clone()
    }
    fn take(&self, key: String, slot: impl FnOnce() -> S) -> usize {
        let known = self.1.borrow().get(&key).copied();
        known.unwrap_or_else(|| {
            let mut all = self.0.borrow_mut();
            all.push(slot().into());
            self.1.borrow_mut().insert(key, all.len() - 1);
            all.len() - 1
        })
    }
}

enum Called {
    Builtin(T, &'static Method),
    Utility(&'static Method),
}
struct Function {
    called: Called,
    name: Rc<str>,
}
struct Operator {
    op: u32,
    types: [T; 2],
    returns: T,
}
struct Constructor {
    t: T,
    args: Vec<T>,
}
struct Member {
    t: T,
    of: T,
    name: Rc<str>,
}
thread_local! {
    static FUNCTIONS: Slots<Function> = Slots::default();
    static OPERATORS: Slots<Operator> = Slots::default();
    static CONSTRUCTORS: Slots<Constructor> = Slots::default();
    static MEMBERS: Slots<Member> = Slots::default();
}

fn or_default(result: Result<Value>, t: T) -> Value {
    result.unwrap_or_else(|e| {
        match e.downcast_ref::<Fault>() {
            Some(Fault::Script(why)) => report(why, ""),
            Some(Fault::Call(_)) => {}
            None => vm::record_error(e),
        }
        match t {
            T::Nil => Value::Nil,
            t => ops::default(t),
        }
    })
}
unsafe fn call_function(i: usize, base: Ptr, args: Args, out: Ptr, count: i32) {
    let function = FUNCTIONS.with(|all| all.get(i));
    let (Called::Builtin(_, method) | Called::Utility(method)) = &function.called;
    let read = |i: usize| unsafe {
        let t = method.args.get(i).map_or(T::Nil, |ty| raw_type(ty));
        load(t, args.add(i).read())
    };
    let count = match method.is_vararg {
        true => count.max(0) as usize,
        false => method.args.len(),
    };
    let args: Vec<_> = (0..count).map(read).collect();
    let returns = raw_type(&method.ret);
    let result = match &function.called {
        Called::Utility(_) => builtins::utility(&function.name, args),
        Called::Builtin(t, _) if method.is_static => {
            builtins::static_method(t.name(), &function.name, args)
        }
        Called::Builtin(t, _) => {
            let value = unsafe { load(*t, base) };
            let result = vm::call_method(&value, &function.name, args);
            // A packed array is a copy: what the method changed goes back.
            if packed_element(*t).0 != T::Nil && !method.is_const {
                unsafe { assign(&value, *t, base) };
            }
            result
        }
    };
    let value = or_default(result, returns);
    if method.ret != "void" && !out.is_null() {
        unsafe { assign(&value, returns, out) };
    }
}

pub type PtrMethod = unsafe extern "C" fn(Ptr, Args, Ptr, i32);
unsafe extern "C" fn method<const I: usize>(base: Ptr, args: Args, out: Ptr, count: i32) {
    unsafe { call_function(I, base, args, out, count) };
}
pub type PtrUtility = unsafe extern "C" fn(Ptr, Args, i32);
unsafe extern "C" fn utility<const I: usize>(out: Ptr, args: Args, count: i32) {
    unsafe { call_function(I, std::ptr::null_mut(), args, out, count) };
}
static METHODS: Table<PtrMethod, 16> = table!(method; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
static UTILITIES: Table<PtrUtility, 16> = table!(utility; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);

fn room<F>(found: Option<F>) -> Option<F> {
    found.or_else(|| unsupported("an extension that uses that many functions"))
}
pub fn builtin_method(t: T, name: &str, hash: i64) -> Option<PtrMethod> {
    let key = format!("{}.{name}", t.name());
    let known = super::engine().builtins.get(t.name())?.methods.get(name);
    let Some(known) = known.filter(|_| hash_of(&key, hash).is_some()) else {
        report(
            &format!("Error getting method {name}, missing or hash mismatch."),
            "",
        );
        return None;
    };
    let slot = || Function {
        called: Called::Builtin(t, known),
        name: name.into(),
    };
    room(entry(&METHODS, FUNCTIONS.with(|all| all.take(key, slot))))
}
pub fn utility_function(name: &str, hash: i64) -> Option<PtrUtility> {
    let known = super::engine().utility_functions.get(name);
    let Some(known) = known.filter(|_| hash_of(name, hash).is_some()) else {
        report(
            &format!("Error getting utility function {name}, hash mismatch."),
            "",
        );
        return None;
    };
    let slot = || Function {
        called: Called::Utility(known),
        name: name.into(),
    };
    room(entry(
        &UTILITIES,
        FUNCTIONS.with(|all| all.take(name.into(), slot)),
    ))
}

pub type PtrOperator = unsafe extern "C" fn(Const, Const, Ptr);
unsafe extern "C" fn operate<const I: usize>(a: Const, b: Const, out: Ptr) {
    let operator = OPERATORS.with(|all| all.get(I));
    let [left, right] = operator.types;
    let a = unsafe { load(left, a) };
    let b = match right {
        T::Nil => Value::Nil,
        right => unsafe { load(right, b) },
    };
    let value = or_default(abi::evaluate(operator.op, &a, &b), operator.returns);
    unsafe { assign(&value, operator.returns, out) };
}
static OPERATE: Table<PtrOperator, 12> = table!(operate; 0 1 2 3 4 5 6 7 8 9 10 11);
pub fn operator(op: u32, a: T, b: T) -> Option<PtrOperator> {
    let name = abi::OPERATORS.get(op as usize)?;
    let right = match b {
        T::Nil => "",
        b => b.name(),
    };
    let returns = super::engine().operator_return(name, a.name(), right)?;
    let returns = raw_type(returns);
    let slot = || Operator {
        op,
        types: [a, b],
        returns,
    };
    let key = format!("{op} {} {right}", a.name());
    room(entry(&OPERATE, OPERATORS.with(|all| all.take(key, slot))))
}

pub type PtrConstructor = unsafe extern "C" fn(Ptr, Args);
unsafe extern "C" fn construct<const I: usize>(out: Ptr, args: Args) {
    let constructor = CONSTRUCTORS.with(|all| all.get(I));
    let read = |(i, t): (usize, &T)| unsafe { load(*t, args.add(i).read()) };
    let args: Vec<_> = constructor.args.iter().enumerate().map(read).collect();
    let value = match &args[..] {
        // A copy of an array or a dictionary is another reference to it.
        [same] if same.kind() == constructor.t => same.clone(),
        _ => or_default(ops::construct(constructor.t, args), constructor.t),
    };
    unsafe { store(&value, constructor.t, out) };
}
static CONSTRUCT: Table<PtrConstructor, 3> = table!(construct; 0 1 2);
pub fn constructor(t: T, index: i32) -> Option<PtrConstructor> {
    let all = &super::engine().builtins.get(t.name())?.constructors;
    let args = all.get(usize::try_from(index).ok()?)?;
    let slot = || Constructor {
        t,
        args: args.iter().map(|ty| raw_type(ty)).collect(),
    };
    let key = format!("{} {index}", t.name());
    room(entry(
        &CONSTRUCT,
        CONSTRUCTORS.with(|all| all.take(key, slot)),
    ))
}

pub type PtrSetter = unsafe extern "C" fn(Ptr, Const);
pub type PtrGetter = unsafe extern "C" fn(Const, Ptr);
unsafe extern "C" fn set_part<const I: usize>(base: Ptr, value: Const) {
    let member = MEMBERS.with(|all| all.get(I));
    unsafe {
        let old = load(member.t, base);
        let result = vm::set_member(&old, &member.name, load(member.of, value));
        match result {
            Ok(Some(new)) => assign(&new, member.t, base),
            Ok(None) => {}
            Err(e) => vm::record_error(e),
        }
    }
}
unsafe extern "C" fn get_part<const I: usize>(base: Const, out: Ptr) {
    let member = MEMBERS.with(|all| all.get(I));
    unsafe {
        let value = vm::get_member(&load(member.t, base), &member.name);
        assign(&or_default(value, member.of), member.of, out);
    }
}
static SET_PART: Table<PtrSetter, 1> = table!(set_part; 0);
static GET_PART: Table<PtrGetter, 1> = table!(get_part; 0);
fn member(t: T, name: &str) -> Option<usize> {
    let of = super::engine().builtins.get(t.name())?.members.get(name)?;
    let slot = || Member {
        t,
        of: raw_type(of),
        name: name.into(),
    };
    Some(MEMBERS.with(|all| all.take(format!("{}.{name}", t.name()), slot)))
}
pub fn setter(t: T, name: &str) -> Option<PtrSetter> {
    room(entry(&SET_PART, member(t, name)?))
}
pub fn getter(t: T, name: &str) -> Option<PtrGetter> {
    room(entry(&GET_PART, member(t, name)?))
}

// ---- By type ----

const fn type_at(index: usize) -> T {
    match index < ALL_VARIANT_TYPES.len() {
        true => ALL_VARIANT_TYPES[index].0,
        false => T::Nil,
    }
}
macro_rules! by_type {
    ($($name:ident: $ty:ident = $table:ident($($arg:ident: $arg_ty:ty),*) $(-> $ret:ty)? |$t:ident| $body:expr;)*) => {
        $(
            pub type $ty = unsafe extern "C" fn($($arg_ty),*) $(-> $ret)?;
            unsafe extern "C" fn $name<const I: usize>($($arg: $arg_ty),*) $(-> $ret)? {
                let $t = type_at(I);
                unsafe { $body }
            }
            pub static $table: Table<$ty, 1> = table!($name; 0);
        )*
    };
}
pub fn of_type<F: Copy>(table: &Table<F, 1>, t: T) -> Option<F> {
    entry(table, t as usize)
}
by_type! {
    wrap: Wrap = WRAP(out: *mut Variant, from: Ptr) |t| out.write(Variant::new(&load(t, from)));
    unwrap: Unwrap = UNWRAP(out: Ptr, from: *const Variant) |t| {
        let value = (*from).value();
        let value = match value.kind() == t {
            true => value,
            false => typing::forced_to_engine(t.name(), &value)
                .and_then(|value| value.cast(t))
                .unwrap_or_else(|_| ops::default(t)),
        };
        store(&value, t, out);
    };
    inside: Inside = INSIDE(from: *mut Variant) -> Ptr |t| (*from).inside(t);
    end: Destructor = END(at: Ptr) |t| destroy(t, at);
    set_index: SetIndex = SET_INDEX(base: Ptr, index: i64, value: Const) |t| {
        set_at(t, base, &Value::Int(index), load(index_type(t), value));
    };
    get_index: GetIndex = GET_INDEX(base: Const, index: i64, out: Ptr) |t| {
        let value = ops::index(&load(t, base), &Value::Int(index), false);
        let element = index_type(t);
        assign(&or_default(value, element), element, out);
    };
    set_key: SetKey = SET_KEY(base: Ptr, key: Const, value: Const) |t| {
        set_at(t, base, &load(T::Nil, key), load(T::Nil, value));
    };
    get_key: GetKey = GET_KEY(base: Const, key: Const, out: Ptr) |t| {
        let value = ops::index(&load(t, base), &load(T::Nil, key), false);
        assign(&or_default(value, T::Nil), T::Nil, out);
    };
    has_key: HasKey = HAS_KEY(base: *const Variant, key: *const Variant) -> u32 |_t| {
        match (*base).value() {
            Value::Dict(d) => d.get(&(*key).value()).is_some().into(),
            base => vm::get_member(&base, &(*key).value().as_text().unwrap_or_default())
                .is_ok()
                .into(),
        }
    };
}
unsafe fn set_at(t: T, base: Ptr, index: &Value, value: Value) {
    unsafe {
        let old = load(t, base);
        match ops::set_index(&old, index, value, false) {
            Ok(Some(new)) => assign(&new, t, base),
            Ok(None) if packed_element(t).0 != T::Nil => assign(&old, t, base),
            Ok(None) => {}
            Err(e) => report(&e.to_string(), ""),
        }
    }
}
/// The type of the elements of a type that has indexes.
pub fn index_type(t: T) -> T {
    match t {
        T::Array | T::Dictionary => T::Nil,
        T::String => T::String,
        T::Vector2i | T::Vector3i | T::Vector4i => T::Int,
        T::Transform2D => T::Vector2,
        T::Basis => T::Vector3,
        T::Projection => T::Vector4,
        t => match packed_element(t).0 {
            T::Nil => T::Float,
            element => element,
        },
    }
}

/// Calls a method of a value with Variants, as scripts do.
pub unsafe fn variant_call(
    base: &Value,
    name: &str,
    args: Args,
    count: i64,
    out: *mut Variant,
    error: *mut CallError,
) {
    let args = unsafe { arguments(args, count) };
    unsafe { finish(vm::call_locked(base, name, args), out, error) };
}

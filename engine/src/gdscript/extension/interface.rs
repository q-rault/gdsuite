//! The functions an extension asks for by name, as `gdextension_interface.h` declares them.
use super::{
    Bound, Callback, Class, Constant, Custom, EXTENSIONS, Exposed, Library,
    abi::{
        self, Args, BindingCallbacks, CallError, ClassInfo, ClassInfo3, Const, CustomInfo,
        MethodInfo, Object, PropertyInfo, Ptr, Text, Variant, VirtualMethodInfo, characters, chars,
        from_text, infos, kind, load, name, store, to_text,
    },
    binds::{self, Bind},
    changed, check_thread, class, lend, objects, unsupported,
};
use crate::gdscript::{
    builtins, faults,
    faults::report,
    members::{Method, Property},
    ops, saver,
    typing::convertible,
    value::{Arr, Callable, Dict, Value, text},
    vm,
};
use gdanalyzer::types::{DataType, TypeSource, VariantType as T};
use std::{
    collections::HashMap,
    ffi::{CStr, c_char},
    ptr::{null, null_mut},
    rc::Rc,
    sync::OnceLock,
};

type WideChar = libc::wchar_t;

/// Declares functions with the names of the interface, and the table to find them.
macro_rules! interface {
    ($(fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? $body:block)*
     missing: $($missing:ident)*) => {
        $(unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
            check_thread();
            #[allow(unused_unsafe, reason = "some bodies have nothing unsafe")]
            unsafe { $body }
        })*
        /// Those the engine doesn't have stop the project with their name.
        mod missing {
            $(pub unsafe extern "C" fn $missing() {
                super::unsupported(concat!("the GDExtension function ", stringify!($missing)));
            })*
        }
        fn functions() -> HashMap<&'static str, unsafe extern "C" fn()> {
            use std::mem::transmute;
            HashMap::from([
                // The caller gives each its type back.
                $((stringify!($name), unsafe {
                    transmute::<unsafe extern "C" fn($($ty),*) $(-> $ret)?, unsafe extern "C" fn()>(
                        $name,
                    )
                }),)*
                $((stringify!($missing), missing::$missing as unsafe extern "C" fn()),)*
            ])
        }
    };
}

pub unsafe extern "C" fn lookup(wanted: *const c_char) -> Callback {
    static FUNCTIONS: OnceLock<HashMap<&str, unsafe extern "C" fn()>> = OnceLock::new();
    let wanted = unsafe { CStr::from_ptr(wanted) }.to_string_lossy();
    let found = FUNCTIONS.get_or_init(functions).get(&*wanted).copied();
    if found.is_none() {
        let why = format!("Attempt to get non-existent interface function: '{wanted}'.");
        report("Parameter \"function\" is null. Returning: nullptr", &why);
    }
    found
}

#[repr(C)]
struct Version {
    numbers: [u32; 3],
    text: *const c_char,
}
#[repr(C)]
struct Version2 {
    numbers: [u32; 4],
    status: *const c_char,
    build: *const c_char,
    hash: *const c_char,
    timestamp: u64,
    text: *const c_char,
}
/// The build whose behavior the engine follows.
const VERSION_TEXT: &CStr = c"Godot Engine v4.8.stable.official";

/// Bytes before those of an allocation that keep what `realloc` needs to know.
const PAD: usize = 16;
unsafe fn allocate(old: Ptr, bytes: usize, pad: u8) -> Ptr {
    unsafe {
        let start = match pad != 0 && !old.is_null() {
            true => old.cast::<u8>().sub(PAD).cast(),
            false => old,
        };
        let extra = if pad != 0 { PAD } else { 0 };
        let made = libc::realloc(start, bytes + extra);
        match made.is_null() {
            true => null_mut(),
            false => made.cast::<u8>().add(extra).cast(),
        }
    }
}

unsafe fn message(s: *const c_char) -> String {
    match s.is_null() {
        true => String::new(),
        false => unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned(),
    }
}
unsafe fn until_zero<C: Copy + Default + PartialEq>(s: *const C) -> Vec<C> {
    let mut found = vec![];
    if !s.is_null() {
        for i in 0.. {
            match unsafe { s.add(i).read() } {
                c if c == C::default() => break,
                c => found.push(c),
            }
        }
    }
    found
}
/// The characters of an argument with its length, or up to its zero without one.
unsafe fn counted<C: Copy + Default + PartialEq>(s: *const C, count: i64) -> Vec<C> {
    match usize::try_from(count) {
        Ok(_) if s.is_null() => vec![],
        Ok(count) => {
            let all = unsafe { std::slice::from_raw_parts(s, count) };
            let end = all.iter().position(|c| *c == C::default());
            all[..end.unwrap_or(count)].to_vec()
        }
        Err(_) => unsafe { until_zero(s) },
    }
}
fn from_latin1(s: Vec<u8>) -> Text {
    chars(s.into_iter().map(u32::from).collect())
}
fn from_utf8(s: &[u8]) -> Text {
    to_text(&String::from_utf8_lossy(s))
}
fn from_utf16(s: &[u16]) -> Text {
    to_text(&String::from_utf16_lossy(s))
}
/// UTF-16 on Windows, UTF-32 elsewhere.
fn from_wide(s: Vec<WideChar>) -> Text {
    #[cfg(windows)]
    return from_utf16(&s);
    #[cfg(not(windows))]
    return chars(s.into_iter().map(|c| c as u32).collect());
}
fn to_wide(s: &str) -> Vec<WideChar> {
    #[cfg(windows)]
    return s.encode_utf16().collect();
    #[cfg(not(windows))]
    return s.chars().map(|c| c as WideChar).collect();
}
/// Copies as much as fits, without a zero, and tells how much there is.
unsafe fn copied<C: Copy>(all: &[C], out: *mut C, most: i64) -> i64 {
    if !out.is_null() {
        let count = all.len().min(most.max(0) as usize);
        unsafe { out.copy_from_nonoverlapping(all.as_ptr(), count) };
    }
    all.len() as i64
}
unsafe fn string(s: Const) -> Rc<str> {
    unsafe { from_text(&*s.cast::<Text>()) }
}
unsafe fn extend(s: Ptr, more: &[u32]) {
    unsafe {
        let held = &mut *s.cast::<Text>();
        let mut all = characters(held).to_vec();
        all.extend(more);
        *held = chars(all);
    }
}
unsafe fn character(s: Const, index: i64) -> *mut u32 {
    unsafe {
        let held = &mut *s.cast::<Text>().cast_mut();
        let found = held
            .as_mut()
            .and_then(|s| s.get_mut(usize::try_from(index).ok()?));
        found.map_or(null_mut(), std::ptr::from_mut)
    }
}
unsafe fn set_name(out: Ptr, name: &str) {
    unsafe { store(&Value::Name(name.into()), T::StringName, out) };
}
unsafe fn value(v: *const Variant) -> Value {
    unsafe { (*v).value() }
}
unsafe fn put(out: *mut Variant, value: &Value) {
    unsafe { out.write(Variant::new(value)) };
}
unsafe fn flag(out: *mut u8, on: bool) {
    if let Some(out) = unsafe { out.as_mut() } {
        *out = on.into();
    }
}
/// What reading an element or a member gives, or nothing and `false`.
unsafe fn read(result: anyhow::Result<Value>, out: *mut Variant, valid: *mut u8) {
    let is_known = match &result {
        Err(e) => e.is::<faults::Fault>(),
        Ok(_) => true,
    };
    let found = match result {
        Ok(value) => Some(value),
        Err(e) if !is_known => {
            vm::record_error(e);
            None
        }
        Err(_) => None,
    };
    unsafe {
        flag(valid, found.is_some());
        put(out, &found.unwrap_or_default());
    }
}
/// Writes an element or a member. A value without references is written again whole.
unsafe fn write(
    base: *mut Variant,
    change: impl FnOnce(&Value) -> anyhow::Result<Option<Value>>,
) -> bool {
    match change(&unsafe { value(base) }) {
        Ok(Some(new)) => {
            unsafe {
                base.replace(Variant::new(&new)).destroy();
            }
            true
        }
        Ok(None) => true,
        Err(e) => {
            if !e.is::<faults::Fault>() {
                vm::record_error(e);
            }
            false
        }
    }
}
fn is_in_range(base: &Value, index: i64) -> bool {
    base.items()
        .is_none_or(|items| ops::position(&Value::Int(index), items.len()).is_some())
}
/// The type of the elements of a container, as `set_typed` gives it.
unsafe fn element(t: u32, class: Const, script: *const Variant) -> Option<DataType> {
    if t == 0 {
        return None;
    }
    let class = unsafe { name(class) };
    let source = TypeSource::AnnotatedExplicit;
    match unsafe { value(script) } {
        Value::Class(script) => return Some(script.instance_type()),
        Value::Nil | Value::Empty(_) => {}
        _ => unsupported("a typed container of an extension's script"),
    }
    Some(match (kind(t), &*class) {
        (T::Object, "") => DataType::native("Object", source),
        (T::Object, class) => DataType::native(class, source),
        (t, _) => DataType::builtin(t, source),
    })
}

// ---- Registration ----

unsafe fn register(library: *const Library, class_name: Const, parent: Const, info: ClassInfo) {
    let (name, parent) = unsafe { (name(class_name), name(parent)) };
    let known = super::engine();
    if known.class_exists(&name) {
        let why = "which appears to be already registered.";
        let why = format!("Attempt to register extension class '{name}', {why}");
        return report(
            "Condition \"ClassDB::class_exists(class_name)\" is true.",
            &why,
        );
    }
    if !known.class_exists(&parent) {
        let why = format!(
            "Attempt to register an extension class '{name}' using non-existing parent class \
             '{parent}'."
        );
        return report("Method/function failed.", &why);
    }
    // `reference_func` and `unreference_func` are never called: `Rc` counts references, without
    // telling. They serve bindings that hold one side weakly. Those of godot-rust do nothing.
    let level = EXTENSIONS.with(|e| e.level.get());
    let class = Class {
        name: abi::immortal(&name),
        parent,
        info,
        // The level is set once its functions have returned.
        is_editor: level == super::SCENE,
        library,
        methods: Default::default(),
        virtuals: Default::default(),
        signals: Default::default(),
        properties: Default::default(),
        constants: Default::default(),
        found: Default::default(),
    };
    EXTENSIONS.with(|e| e.classes.borrow_mut().insert(name, class.into()));
    changed();
}
/// The class this library registered, to give it a member.
unsafe fn registered(library: *const Library, of: Const, what: &str) -> Option<Rc<Class>> {
    let of = unsafe { name(of) };
    let found = class(&of).filter(|c| c.library == library);
    if found.is_none() {
        let why = format!("Attempt to register extension {what} for unexisting class '{of}'.");
        report(
            "Condition \"!self->extension_classes.has(class_name)\" is true.",
            &why,
        );
    }
    changed();
    found
}
unsafe fn add_property(
    library: *const Library,
    of: Const,
    info: *const PropertyInfo,
    setter: Const,
    getter: Const,
    index: i64,
) {
    unsafe {
        let property = (*info).read();
        let what = format!("class property '{}'", property.name);
        if let Some(class) = registered(library, of, &what) {
            class.properties.borrow_mut().push(Exposed {
                property,
                setter: name(setter),
                getter: name(getter),
                index,
            });
        }
    }
}
unsafe fn add_group(library: *const Library, of: Const, group: Const, prefix: Const, sub: bool) {
    unsafe {
        let group = string(group);
        let what = format!("class property group '{group}'");
        if let Some(class) = registered(library, of, &what) {
            class.properties.borrow_mut().push(Exposed {
                property: Property::group(&group, &string(prefix), sub),
                setter: "".into(),
                getter: "".into(),
                index: -1,
            });
        }
    }
}
unsafe fn script_call(
    object: *const Object,
    method: Const,
    args: Args,
    count: i64,
    out: *mut Variant,
    error: *mut CallError,
) {
    unsafe {
        let object = objects::require(object, "calling the method of a script");
        binds::variant_call(
            &Value::Object(object),
            &name(method),
            args,
            count,
            out,
            error,
        );
    }
}
/// The elements of a packed array outside of a Variant.
unsafe fn packed_at(array: Const, index: i64) -> Ptr {
    let held = unsafe { &mut *array.cast::<abi::Packed>().cast_mut() };
    held.buffer
        .as_mut()
        .map_or(null_mut(), |b| b.pointer(index))
}
unsafe fn custom(out: Ptr, info: CustomInfo) {
    let made = Callable::Custom(Custom(info));
    unsafe { store(&Value::Callable(made.into()), T::Callable, out) };
}

interface! {
    fn get_godot_version(out: *mut Version) {
        out.write(Version { numbers: [4, 8, 0], text: VERSION_TEXT.as_ptr() });
    }
    fn get_godot_version2(out: *mut Version2) {
        out.write(Version2 {
            numbers: [4, 8, 0, 0x04_08_00],
            status: c"stable".as_ptr(),
            build: c"official".as_ptr(),
            hash: c"6b1d9928daae3867beddb1110a99468b4b09cf34".as_ptr(),
            timestamp: 0,
            text: VERSION_TEXT.as_ptr(),
        });
    }

    fn mem_alloc(bytes: usize) -> Ptr { allocate(null_mut(), bytes, 0) }
    fn mem_realloc(old: Ptr, bytes: usize) -> Ptr { allocate(old, bytes, 0) }
    fn mem_free(old: Ptr) { libc::free(old.cast()) }
    fn mem_alloc2(bytes: usize, pad: u8) -> Ptr { allocate(null_mut(), bytes, pad) }
    fn mem_realloc2(old: Ptr, bytes: usize, pad: u8) -> Ptr { allocate(old, bytes, pad) }
    fn mem_free2(old: Ptr, pad: u8) {
        let start = match pad != 0 && !old.is_null() {
            true => old.cast::<u8>().sub(PAD).cast(),
            false => old,
        };
        libc::free(start.cast());
    }

    fn print_error(
        why: *const c_char, _f: *const c_char, _file: *const c_char, _line: i32, _notify: u8,
    ) { report(&message(why), ""); }
    fn print_error_with_message(
        code: *const c_char, why: *const c_char, _f: *const c_char, _file: *const c_char,
        _line: i32, _notify: u8,
    ) { report(&message(code), &message(why)); }
    fn print_warning(
        why: *const c_char, _f: *const c_char, _file: *const c_char, _line: i32, _notify: u8,
    ) { faults::warn(&message(why)); }
    fn print_warning_with_message(
        code: *const c_char, why: *const c_char, _f: *const c_char, _file: *const c_char,
        _line: i32, _notify: u8,
    ) {
        let why = message(why);
        faults::warn(&if why.is_empty() { message(code) } else { why });
    }
    fn print_script_error(
        why: *const c_char, function: *const c_char, file: *const c_char, line: i32, _notify: u8,
    ) { faults::report_script(&message(why), &message(file), line, &message(function)); }
    fn print_script_error_with_message(
        code: *const c_char, why: *const c_char, function: *const c_char, file: *const c_char,
        line: i32, _notify: u8,
    ) {
        let why = message(why);
        let why = if why.is_empty() { message(code) } else { why };
        faults::report_script(&why, &message(file), line, &message(function));
    }

    fn variant_new_copy(out: *mut Variant, from: *const Variant) { put(out, &value(from)); }
    fn variant_new_nil(out: *mut Variant) { out.write(Variant::default()); }
    fn variant_destroy(v: *mut Variant) { v.replace(Variant::default()).destroy(); }
    fn variant_call(
        base: *const Variant, method: Const, args: Args, count: i64, out: *mut Variant,
        error: *mut CallError,
    ) { binds::variant_call(&value(base), &name(method), args, count, out, error); }
    fn variant_call_static(
        t: u32, method: Const, args: Args, count: i64, out: *mut Variant, error: *mut CallError,
    ) {
        let args = abi::arguments(args, count);
        let result = builtins::static_method(kind(t).name(), &name(method), args);
        binds::finish(result, out, error);
    }
    fn variant_evaluate(
        op: u32, a: *const Variant, b: *const Variant, out: *mut Variant, valid: *mut u8,
    ) { read(abi::evaluate(op, &value(a), &value(b)), out, valid); }
    fn variant_set(base: *mut Variant, key: *const Variant, new: *const Variant, valid: *mut u8) {
        let done = write(base, |base| ops::set_index(base, &value(key), value(new), false));
        flag(valid, done);
    }
    fn variant_set_named(base: *mut Variant, key: Const, new: *const Variant, valid: *mut u8) {
        flag(valid, write(base, |base| vm::set_member(base, &name(key), value(new))));
    }
    fn variant_set_keyed(
        base: *mut Variant, key: *const Variant, new: *const Variant, valid: *mut u8,
    ) {
        let done = write(base, |base| ops::set_index(base, &value(key), value(new), false));
        flag(valid, done);
    }
    fn variant_set_indexed(
        base: *mut Variant, index: i64, new: *const Variant, valid: *mut u8, outside: *mut u8,
    ) {
        flag(outside, !is_in_range(&value(base), index));
        let index = Value::Int(index);
        flag(valid, write(base, |base| ops::set_index(base, &index, value(new), false)));
    }
    fn variant_get(base: *const Variant, key: *const Variant, out: *mut Variant, valid: *mut u8) {
        read(ops::index(&value(base), &value(key), false), out, valid);
    }
    fn variant_get_named(base: *const Variant, key: Const, out: *mut Variant, valid: *mut u8) {
        read(vm::get_member(&value(base), &name(key)), out, valid);
    }
    fn variant_get_keyed(
        base: *const Variant, key: *const Variant, out: *mut Variant, valid: *mut u8,
    ) { read(ops::index(&value(base), &value(key), false), out, valid); }
    fn variant_get_indexed(
        base: *const Variant, index: i64, out: *mut Variant, valid: *mut u8, outside: *mut u8,
    ) {
        let base = value(base);
        flag(outside, !is_in_range(&base, index));
        read(ops::index(&base, &Value::Int(index), false), out, valid);
    }
    fn variant_hash(v: *const Variant) -> i64 {
        value(v).hash().map_or_else(|e| { vm::record_error(e); 0 }, i64::from)
    }
    fn variant_hash_compare(a: *const Variant, b: *const Variant) -> u8 {
        value(a).hash_compare(&value(b)).into()
    }
    fn variant_booleanize(v: *const Variant) -> u8 { value(v).truthy().into() }
    fn variant_duplicate(v: *const Variant, out: *mut Variant, deep: u8) {
        let copy = match value(v) {
            v @ (Value::Array(_) | Value::Dict(_)) => saver::duplicate_value(&v, (deep != 0).then_some(0)),
            v => Ok(v),
        };
        let copy = copy.unwrap_or_else(|e| { vm::record_error(e); Value::Nil });
        out.replace(Variant::new(&copy)).destroy();
    }
    fn variant_stringify(v: *const Variant, out: Ptr) {
        abi::assign(&objects::show(&value(v)), T::String, out);
    }
    fn variant_get_type(v: *const Variant) -> u32 { (*v).kind }
    fn variant_has_method(v: *const Variant, method: Const) -> u8 {
        let method = name(method);
        match value(v) {
            Value::Object(o) => match o.call_native("has_method", &[Value::Name(method)]) {
                Ok(Some(found)) => found.truthy().into(),
                _ => 0,
            },
            v => super::engine().builtins.get(v.kind().name())
                .is_some_and(|b| b.methods.contains_key(&*method)).into(),
        }
    }
    fn variant_has_member(t: u32, member: Const) -> u8 {
        let known = super::engine().builtins.get(kind(t).name());
        known.is_some_and(|b| b.members.contains_key(&*name(member))).into()
    }
    fn variant_has_key(v: *const Variant, key: *const Variant, valid: *mut u8) -> u8 {
        let found = match value(v) {
            Value::Dict(d) => d.get(&value(key)).is_some(),
            base => ops::index(&base, &value(key), false).is_ok(),
        };
        flag(valid, true);
        found.into()
    }
    fn variant_get_object_instance_id(v: *const Variant) -> i64 {
        match value(v) {
            Value::Object(o) => o.show_id(),
            _ => 0,
        }
    }
    fn variant_get_type_name(t: u32, out: Ptr) {
        store(&text(kind(t).name()), T::String, out);
    }
    fn variant_get_type_by_name(type_name: Const) -> u32 {
        T::from_name(&string(type_name)).map_or(39, |t| t as u32)
    }
    fn variant_can_convert(from: u32, to: u32) -> u8 {
        let (from, to) = (kind(from), kind(to));
        let loosely = match to {
            T::Bool | T::Int | T::Float => from == T::String,
            T::String => !matches!(from, T::Nil | T::Object),
            _ => false,
        };
        (loosely || convertible(from, to)).into()
    }
    fn variant_can_convert_strict(from: u32, to: u32) -> u8 {
        convertible(kind(from), kind(to)).into()
    }
    fn get_variant_from_type_constructor(t: u32) -> Option<binds::Wrap> {
        binds::of_type(&binds::WRAP, kind(t))
    }
    fn get_variant_to_type_constructor(t: u32) -> Option<binds::Unwrap> {
        binds::of_type(&binds::UNWRAP, kind(t))
    }
    fn variant_get_ptr_internal_getter(t: u32) -> Option<binds::Inside> {
        binds::of_type(&binds::INSIDE, kind(t))
    }
    fn variant_get_ptr_operator_evaluator(op: u32, a: u32, b: u32) -> Option<binds::PtrOperator> {
        binds::operator(op, kind(a), kind(b))
    }
    fn variant_get_ptr_builtin_method(t: u32, method: Const, hash: i64) -> Option<binds::PtrMethod> {
        binds::builtin_method(kind(t), &name(method), hash)
    }
    fn variant_get_ptr_constructor(t: u32, index: i32) -> Option<binds::PtrConstructor> {
        binds::constructor(kind(t), index)
    }
    fn variant_get_ptr_destructor(t: u32) -> Option<binds::Destructor> {
        let t = kind(t);
        let plain = matches!(t, T::Nil | T::Bool | T::Int | T::Float | T::Rid | T::Object);
        if plain || crate::gdscript::value::components(t).is_some() {
            return None;
        }
        binds::of_type(&binds::END, t)
    }
    fn variant_construct(
        t: u32, out: *mut Variant, args: Args, count: i32, error: *mut CallError,
    ) {
        let args = abi::arguments(args, count.into());
        let made = match (kind(t), args.is_empty()) {
            (T::Nil, _) => Ok(Value::Nil),
            (t, true) => Ok(ops::default(t)),
            (t, _) => ops::construct(t, args),
        };
        binds::finish(made, out, error);
    }
    fn variant_get_ptr_setter(t: u32, member: Const) -> Option<binds::PtrSetter> {
        binds::setter(kind(t), &name(member))
    }
    fn variant_get_ptr_getter(t: u32, member: Const) -> Option<binds::PtrGetter> {
        binds::getter(kind(t), &name(member))
    }
    fn variant_get_ptr_indexed_setter(t: u32) -> Option<binds::SetIndex> {
        binds::of_type(&binds::SET_INDEX, kind(t))
    }
    fn variant_get_ptr_indexed_getter(t: u32) -> Option<binds::GetIndex> {
        binds::of_type(&binds::GET_INDEX, kind(t))
    }
    fn variant_get_ptr_keyed_setter(t: u32) -> Option<binds::SetKey> {
        binds::of_type(&binds::SET_KEY, kind(t))
    }
    fn variant_get_ptr_keyed_getter(t: u32) -> Option<binds::GetKey> {
        binds::of_type(&binds::GET_KEY, kind(t))
    }
    fn variant_get_ptr_keyed_checker(t: u32) -> Option<binds::HasKey> {
        binds::of_type(&binds::HAS_KEY, kind(t))
    }
    fn variant_get_constant_value(t: u32, constant: Const, out: *mut Variant) {
        put(out, &ops::constant(kind(t), &name(constant)).unwrap_or_default());
    }
    fn variant_get_ptr_utility_function(function: Const, hash: i64) -> Option<binds::PtrUtility> {
        binds::utility_function(&name(function), hash)
    }

    fn string_new_with_latin1_chars(out: *mut Text, s: *const u8) {
        out.write(from_latin1(until_zero(s)));
    }
    fn string_new_with_utf8_chars(out: *mut Text, s: *const u8) {
        out.write(from_utf8(&until_zero(s)));
    }
    fn string_new_with_utf16_chars(out: *mut Text, s: *const u16) {
        out.write(from_utf16(&until_zero(s)));
    }
    fn string_new_with_utf32_chars(out: *mut Text, s: *const u32) { out.write(chars(until_zero(s))); }
    fn string_new_with_wide_chars(out: *mut Text, s: *const WideChar) {
        out.write(from_wide(until_zero(s)));
    }
    fn string_new_with_latin1_chars_and_len(out: *mut Text, s: *const u8, count: i64) {
        out.write(from_latin1(counted(s, count)));
    }
    fn string_new_with_utf8_chars_and_len(out: *mut Text, s: *const u8, count: i64) {
        out.write(from_utf8(&counted(s, count)));
    }
    fn string_new_with_utf8_chars_and_len2(out: *mut Text, s: *const u8, count: i64) -> i64 {
        let all = counted(s, count);
        out.write(from_utf8(&all));
        // ERR_INVALID_DATA
        if std::str::from_utf8(&all).is_ok() { 0 } else { 30 }
    }
    fn string_new_with_utf16_chars_and_len(out: *mut Text, s: *const u16, count: i64) {
        out.write(from_utf16(&counted(s, count)));
    }
    fn string_new_with_utf16_chars_and_len2(
        out: *mut Text, s: *const u16, count: i64, little: u8,
    ) -> i64 {
        let mut all = counted(s, count);
        if little == 0 {
            all.iter_mut().for_each(|c| *c = c.swap_bytes());
        }
        out.write(from_utf16(&all));
        if String::from_utf16(&all).is_ok() { 0 } else { 30 }
    }
    fn string_new_with_utf32_chars_and_len(out: *mut Text, s: *const u32, count: i64) {
        out.write(chars(counted(s, count)));
    }
    fn string_new_with_wide_chars_and_len(out: *mut Text, s: *const WideChar, count: i64) {
        out.write(from_wide(counted(s, count)));
    }
    fn string_to_latin1_chars(s: *const Text, out: *mut u8, most: i64) -> i64 {
        let all = characters(&*s).iter().map(|&c| u8::try_from(c).unwrap_or(b' '));
        copied(&all.collect::<Vec<_>>(), out, most)
    }
    fn string_to_utf8_chars(s: *const Text, out: *mut u8, most: i64) -> i64 {
        copied(from_text(&*s).as_bytes(), out, most)
    }
    fn string_to_utf16_chars(s: *const Text, out: *mut u16, most: i64) -> i64 {
        copied(&from_text(&*s).encode_utf16().collect::<Vec<_>>(), out, most)
    }
    fn string_to_utf32_chars(s: *const Text, out: *mut u32, most: i64) -> i64 {
        copied(characters(&*s), out, most)
    }
    fn string_to_wide_chars(s: *const Text, out: *mut WideChar, most: i64) -> i64 {
        copied(&to_wide(&from_text(&*s)), out, most)
    }
    fn string_operator_index(s: Const, index: i64) -> *mut u32 { character(s, index) }
    fn string_operator_index_const(s: Const, index: i64) -> *mut u32 { character(s, index) }
    fn string_operator_plus_eq_string(s: Ptr, more: *const Text) {
        let more = characters(&*more).to_vec();
        extend(s, &more);
    }
    fn string_operator_plus_eq_char(s: Ptr, c: u32) { extend(s, &[c]); }
    fn string_operator_plus_eq_cstr(s: Ptr, more: *const u8) {
        extend(s, characters(&from_latin1(until_zero(more))));
    }
    fn string_operator_plus_eq_wcstr(s: Ptr, more: *const WideChar) {
        extend(s, characters(&from_wide(until_zero(more))));
    }
    fn string_operator_plus_eq_c32str(s: Ptr, more: *const u32) { extend(s, &until_zero(more)); }
    fn string_resize(s: *mut Text, size: i64) -> i64 {
        // The size counts the zero at the end.
        let mut all = (*s).take().map_or_else(Vec::new, |s| *s);
        all.resize(size.max(0) as usize, 0);
        *s = (!all.is_empty()).then(|| all.into());
        0
    }
    fn string_name_new_with_latin1_chars(out: Ptr, s: *const u8, _is_static: u8) {
        set_name(out, &from_text(&from_latin1(until_zero(s))));
    }
    fn string_name_new_with_utf8_chars(out: Ptr, s: *const u8) {
        set_name(out, &String::from_utf8_lossy(&until_zero(s)));
    }
    fn string_name_new_with_utf8_chars_and_len(out: Ptr, s: *const u8, count: i64) {
        set_name(out, &String::from_utf8_lossy(&counted(s, count)));
    }

    fn packed_byte_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_byte_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_float32_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_float32_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_float64_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_float64_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_int32_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_int32_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_int64_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_int64_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_string_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_string_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_vector2_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_vector2_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_vector3_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_vector3_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_vector4_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_vector4_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_color_array_operator_index(a: Const, i: i64) -> Ptr { packed_at(a, i) }
    fn packed_color_array_operator_index_const(a: Const, i: i64) -> Ptr { packed_at(a, i) }

    fn array_operator_index(a: Const, index: i64) -> *mut Variant {
        lend::array(&abi::array(a), index).unwrap_or(null_mut())
    }
    fn array_operator_index_const(a: Const, index: i64) -> *mut Variant {
        lend::array(&abi::array(a), index).unwrap_or(null_mut())
    }
    fn array_ref(a: Ptr, from: Const) {
        let from = Value::Array(abi::array(from));
        abi::assign(&from, T::Array, a);
    }
    fn array_set_typed(a: Ptr, t: u32, class: Const, script: *const Variant) {
        let items = abi::array(a).items.borrow().clone().into();
        let ty = element(t, class, script).map(Rc::new);
        let typed = Arr { items, ty, ..Arr::default() };
        abi::assign(&Value::Array(typed.into()), T::Array, a);
    }
    fn dictionary_operator_index(d: Const, key: *const Variant) -> *mut Variant {
        lend::dictionary(&abi::dictionary(d), &value(key))
    }
    fn dictionary_operator_index_const(d: Const, key: *const Variant) -> *mut Variant {
        let (d, key) = (abi::dictionary(d), value(key));
        match d.get(&key) {
            Some(_) => lend::dictionary(&d, &key),
            None => null_mut(),
        }
    }
    fn dictionary_set_typed(
        d: Ptr, key_type: u32, key_class: Const, key_script: *const Variant, value_type: u32,
        value_class: Const, value_script: *const Variant,
    ) {
        let variant = || DataType::variant();
        let key = element(key_type, key_class, key_script);
        let value = element(value_type, value_class, value_script);
        let ty = (key.is_some() || value.is_some())
            .then(|| [key.unwrap_or_else(variant), value.unwrap_or_else(variant)].into());
        let map = std::mem::take(&mut *abi::dictionary(d).map.borrow_mut()).into();
        let typed = Dict { map, ty, ..Dict::default() };
        abi::assign(&Value::Dict(typed.into()), T::Dictionary, d);
    }

    fn object_method_bind_call(
        bind: *const Bind, object: *const Object, args: Args, count: i64, out: *mut Variant,
        error: *mut CallError,
    ) { binds::bind_call(bind, object, args, count, out, error); }
    fn object_method_bind_ptrcall(
        bind: *const Bind, object: *const Object, args: Args, out: Ptr,
    ) { binds::bind_ptrcall(bind, object, args, out); }
    fn object_destroy(object: *const Object) {
        if let Err(e) = objects::destroy(object) {
            vm::record_error(e);
        }
    }
    fn global_get_singleton(singleton: Const) -> *const Object {
        objects::singleton(&name(singleton))
    }
    fn object_get_instance_binding(
        object: *const Object, token: Ptr, callbacks: *const BindingCallbacks,
    ) -> Ptr {
        let object = objects::require(object, "an instance binding");
        objects::binding(&object, token, callbacks.as_ref().copied())
    }
    fn object_set_instance_binding(
        object: *const Object, token: Ptr, held: Ptr, callbacks: *const BindingCallbacks,
    ) {
        let object = objects::require(object, "an instance binding");
        objects::set_binding(&object, token, held, callbacks.as_ref().copied());
    }
    fn object_free_instance_binding(object: *const Object, token: Ptr) {
        objects::free_binding(&objects::require(object, "an instance binding"), token);
    }
    fn object_set_instance(object: *const Object, class_name: Const, instance: Ptr) {
        let object = objects::require(object, "an instance");
        let class_name = name(class_name);
        match class(&class_name) {
            Some(class) => objects::set_instance(&object, class, instance),
            None => unsupported(&format!("an instance of the unknown class {class_name}")),
        }
    }
    fn object_get_class_name(object: *const Object, library: *const Library, out: Ptr) -> u8 {
        let Some(object) = objects::at(object) else {
            return 0;
        };
        // The class as the library knows it: another's extension class is its parent.
        let mut name = object.native.get();
        while let Some(found) = class(name).filter(|c| !library.is_null() && c.library != library) {
            name = abi::immortal(&found.parent);
        }
        set_name(out, name);
        1
    }
    fn object_cast_to(object: *const Object, tag: *const u8) -> *const Object {
        // The tag is the text of the name, which its entry has first.
        let Some(found) = objects::at(object).filter(|_| !tag.is_null()) else {
            return null();
        };
        let wanted = (*tag.cast::<abi::Name>()).text;
        if found.is_native(wanted) { object } else { null() }
    }
    fn object_get_instance_from_id(id: i64) -> *const Object {
        objects::by_id(id).map_or(null(), |o| o.address())
    }
    fn object_get_instance_id(object: *const Object) -> i64 {
        objects::at(object).map_or(0, |o| o.identify())
    }
    fn object_has_script_method(object: *const Object, method: Const) -> u8 {
        objects::at(object).is_some_and(|o| o.script_function(&name(method))).into()
    }
    fn object_call_script_method(
        object: *const Object, method: Const, args: Args, count: i64, out: *mut Variant,
        error: *mut CallError,
    ) { script_call(object, method, args, count, out, error); }
    fn ref_get_object(reference: *const *const Object) -> *const Object {
        if reference.is_null() { null() } else { reference.read() }
    }
    fn ref_set_object(reference: *mut *const Object, object: *const Object) {
        binds::set_reference(reference, object);
    }

    fn callable_custom_create(out: Ptr, info: *const CustomInfo) {
        // The first version ends before `argument_count`.
        let mut copy = std::mem::MaybeUninit::<CustomInfo>::zeroed();
        let size = std::mem::offset_of!(CustomInfo, argument_count);
        copy.as_mut_ptr().cast::<u8>().copy_from_nonoverlapping(info.cast(), size);
        custom(out, copy.assume_init());
    }
    fn callable_custom_create2(out: Ptr, info: *const CustomInfo) { custom(out, info.read()); }
    fn callable_custom_get_userdata(callable: Const, token: Ptr) -> Ptr {
        match load(T::Callable, callable) {
            Value::Callable(c) => match &*c {
                Callable::Custom(custom) if custom.0.token == token => custom.0.userdata,
                _ => null_mut(),
            },
            _ => null_mut(),
        }
    }

    fn classdb_construct_object(class: Const) -> *const Object {
        let made = objects::construct(class);
        if let Some(object) = objects::at(made)
            && let Err(e) = object.notify(0, false)
        {
            vm::record_error(e);
        }
        made
    }
    fn classdb_construct_object2(class: Const) -> *const Object { objects::construct(class) }
    fn classdb_construct_object3(class: Const) -> *const Object {
        let made = objects::construct(class);
        if let Some(object) = objects::at(made) {
            objects::count(&object, "init_ref");
        }
        made
    }
    fn classdb_get_method_bind(class: Const, method: Const, hash: i64) -> *const Bind {
        binds::method_bind(&name(class), &name(method), hash).map_or(null(), |b| b)
    }
    fn classdb_get_class_tag(class: Const) -> *const abi::Name {
        let class = name(class);
        match super::engine().class_exists(&class) {
            true => abi::name_entry(&class),
            false => null(),
        }
    }
    fn classdb_register_extension_class(
        library: *const Library, class: Const, parent: Const, info: *const abi::ClassInfo1,
    ) { register(library, class, parent, (*info).latest()); }
    fn classdb_register_extension_class2(
        library: *const Library, class: Const, parent: Const, info: *const ClassInfo3,
    ) {
        // The same as the third, but for a byte that says nothing yet.
        let info = ClassInfo { is_runtime: 0, ..(*info).latest() };
        register(library, class, parent, info);
    }
    fn classdb_register_extension_class3(
        library: *const Library, class: Const, parent: Const, info: *const ClassInfo3,
    ) { register(library, class, parent, (*info).latest()); }
    fn classdb_register_extension_class4(
        library: *const Library, class: Const, parent: Const, info: *const ClassInfo,
    ) { register(library, class, parent, *info); }
    fn classdb_register_extension_class5(
        library: *const Library, class: Const, parent: Const, info: *const ClassInfo,
    ) { register(library, class, parent, *info); }
    fn classdb_register_extension_class6(
        library: *const Library, class: Const, parent: Const, info: *const ClassInfo,
    ) { register(library, class, parent, *info); }
    fn classdb_register_extension_class_method(
        library: *const Library, of: Const, info: *const MethodInfo,
    ) {
        let info = &*info;
        let method_name = name(info.name);
        let Some(class) = registered(library, of, &format!("method '{method_name}'")) else {
            return;
        };
        let returns = match info.returns != 0 {
            true => (*info.return_info).read(),
            false => Property::nothing(),
        };
        let defaults = (0..info.default_count as usize)
            .map(|i| value(info.defaults.add(i).read()))
            .collect();
        let args = infos(info.arguments, info.argument_count.into());
        match Method::registered(&method_name, args, defaults, info.flags.into(), returns) {
            Ok(method) => {
                let bound = Bound { method, userdata: info.userdata, call: info.call };
                class.methods.borrow_mut().insert(method_name, bound.into());
            }
            Err(e) => vm::record_error(e),
        }
    }
    fn classdb_register_extension_class_virtual_method(
        library: *const Library, of: Const, info: *const VirtualMethodInfo,
    ) {
        let info = &*info;
        let method_name = name(info.name);
        let Some(class) = registered(library, of, &format!("method '{method_name}'")) else {
            return;
        };
        let args = infos(info.arguments, info.argument_count.into());
        let returns = info.return_info.read();
        // METHOD_FLAG_VIRTUAL
        let flags = i64::from(info.flags) | 8;
        match Method::registered(&method_name, args, vec![], flags, returns) {
            Ok(method) => class.virtuals.borrow_mut().push(method),
            Err(e) => vm::record_error(e),
        }
    }
    fn classdb_register_extension_class_integer_constant(
        library: *const Library, of: Const, group: Const, constant: Const, number: i64, bits: u8,
    ) {
        let constant = name(constant);
        if let Some(class) = registered(library, of, &format!("constant '{constant}'")) {
            class.constants.borrow_mut().push(Constant {
                name: constant,
                value: number,
                of: name(group),
                is_bitfield: bits != 0,
            });
        }
    }
    fn classdb_register_extension_class_property(
        library: *const Library, of: Const, info: *const PropertyInfo, setter: Const, getter: Const,
    ) { add_property(library, of, info, setter, getter, -1); }
    fn classdb_register_extension_class_property_indexed(
        library: *const Library, of: Const, info: *const PropertyInfo, setter: Const,
        getter: Const, index: i64,
    ) { add_property(library, of, info, setter, getter, index); }
    fn classdb_register_extension_class_property_group(
        library: *const Library, of: Const, group: Const, prefix: Const,
    ) { add_group(library, of, group, prefix, false); }
    fn classdb_register_extension_class_property_subgroup(
        library: *const Library, of: Const, group: Const, prefix: Const,
    ) { add_group(library, of, group, prefix, true); }
    fn classdb_register_extension_class_signal(
        library: *const Library, of: Const, signal: Const, args: *const PropertyInfo, count: i64,
    ) {
        let signal = name(signal);
        if let Some(class) = registered(library, of, &format!("class signal '{signal}'")) {
            let args = infos(args, count);
            match Method::registered(&signal, args, vec![], 1, Property::nothing()) {
                Ok(method) => class.signals.borrow_mut().push(method),
                Err(e) => vm::record_error(e),
            }
        }
    }
    fn classdb_unregister_extension_class(_library: *const Library, of: Const) {
        let of = name(of);
        let gone = EXTENSIONS.with(|e| e.classes.borrow_mut().shift_remove(&of));
        if gone.is_none() {
            let why = format!("Attempt to unregister unexisting extension class '{of}'.");
            report("Condition \"!self->extension_classes.has(class_name)\" is true.", &why);
        }
        changed();
    }
    fn get_library_path(library: *const Library, out: Ptr) {
        store(&text(&(*library).path), T::String, out);
    }
    fn register_main_loop_callbacks(library: *const Library, callbacks: *const abi::MainLoop) {
        (*library).main_loop.set(*callbacks);
    }

    // No editor shows the plugins and the documentation, when a project runs.
    fn editor_add_plugin(_class: Const) {}
    fn editor_remove_plugin(_class: Const) {}
    fn editor_help_load_xml_from_utf8_chars(_text: *const c_char) {}
    fn editor_help_load_xml_from_utf8_chars_and_len(_text: *const c_char, _size: i64) {}
    fn editor_register_get_classes_used_callback(_library: *const Library, _f: Callback) {}

    missing:
    get_native_struct_size variant_iter_init variant_iter_next variant_iter_get
    variant_recursive_hash xml_parser_open_buffer
    file_access_store_buffer file_access_get_buffer image_ptrw image_ptr
    worker_thread_pool_add_native_group_task worker_thread_pool_add_native_task
    script_instance_create script_instance_create2 script_instance_create3
    placeholder_script_instance_create placeholder_script_instance_update
    object_get_script_instance object_set_script_instance
}

//! What happens when a value meets a type: the conversions Godot makes
//! without being asked, and what it says when there is none.
use super::{
    faults::{self, CallFaultKind, Fault, demand, fault},
    value::{Arr, Dict, Value, typed},
    vm::{self, Class},
};
use anyhow::{Context, Result};
use gdanalyzer::{
    engine::Method,
    types::{DataType, TypeKind, VariantType as T},
};
use std::{borrow::Cow, rc::Rc};

/// `Variant::can_convert_strict`.
pub fn convertible(from: T, to: T) -> bool {
    from == to
        || to == T::Nil
        || match to {
            T::Object => from == T::Nil,
            T::Bool => matches!(from, T::Int | T::Float),
            T::Int => matches!(from, T::Bool | T::Float),
            T::Float => matches!(from, T::Bool | T::Int),
            T::String => matches!(from, T::NodePath | T::StringName),
            T::StringName | T::NodePath => from == T::String,
            T::Vector2 => from == T::Vector2i,
            T::Vector2i => from == T::Vector2,
            T::Rect2 => from == T::Rect2i,
            T::Rect2i => from == T::Rect2,
            T::Transform2D => from == T::Transform3D,
            T::Vector3 => from == T::Vector3i,
            T::Vector3i => from == T::Vector3,
            T::Vector4 => from == T::Vector4i,
            T::Vector4i => from == T::Vector4,
            T::Quaternion => from == T::Basis,
            T::Basis => from == T::Quaternion,
            T::Transform3D => matches!(
                from,
                T::Transform2D | T::Quaternion | T::Basis | T::Projection
            ),
            T::Projection => from == T::Transform3D,
            T::Color => matches!(from, T::String | T::Int),
            T::Rid => from == T::Object,
            T::Array => is_packed(from),
            _ if is_packed(to) => from == T::Array,
            _ => false,
        }
}
fn is_packed(t: T) -> bool {
    super::value::packed_element(t).0 != T::Nil
}

/// Whether a container was made for elements of this type only.
pub fn is_typed(ty: Option<&DataType>) -> bool {
    ty.is_some_and(|ty| !ty.unknown && builtin(ty) != T::Nil)
}

/// How a value suits the type of what receives it.
enum Fit {
    Same,
    Converts,
    Freed,
    No,
}

fn same_elements(ty: &DataType, v: &Value) -> bool {
    match v {
        Value::Array(a) => match ty.container_element_types.first() {
            Some(element) if typed(element) => a.ty.as_ref().is_some_and(|t| t.same_as(element)),
            _ => true,
        },
        Value::Dict(d) if ty.container_element_types.iter().any(typed) => {
            d.ty.as_ref().is_some_and(|t| {
                t[0].same_as(&ty.get_container_element_type_or_variant(0))
                    && t[1].same_as(&ty.get_container_element_type_or_variant(1))
            })
        }
        _ => true,
    }
}

/// The built-in type values of this type have.
pub fn builtin(ty: &DataType) -> T {
    match ty.kind {
        TypeKind::Builtin => ty.builtin_type,
        TypeKind::Enum => T::Int,
        TypeKind::Native | TypeKind::Script | TypeKind::Class => T::Object,
        _ => T::Nil,
    }
}

fn fit(v: &Value, ty: &DataType) -> Result<Fit> {
    if ty.unknown || ty.is_meta_type || !ty.is_hard_type() || ty.is_variant() {
        return Ok(Fit::Same);
    }
    let wanted = builtin(ty);
    if wanted == T::Object {
        return Ok(match v {
            Value::Nil | Value::Empty(T::Object) => Fit::Same,
            Value::Object(o) if o.freed.get() => Fit::Freed,
            _ if v.is(ty)? => Fit::Same,
            _ => Fit::No,
        });
    }
    Ok(if v.kind() == wanted {
        if same_elements(ty, v) {
            Fit::Same
        } else {
            Fit::No
        }
    } else if !ty.container_element_types.iter().any(typed) && convertible(v.kind(), wanted) {
        Fit::Converts
    } else {
        Fit::No
    })
}

/// `_get_element_type`.
pub fn element_name(ty: &DataType) -> String {
    match ty.kind {
        TypeKind::Class | TypeKind::Script => {
            vm::class_of(ty).map_or_else(|_| ty.to_string_strict(), |c| c.short_name())
        }
        TypeKind::Native => ty.native_type.clone(),
        _ if typed(ty) => builtin(ty).name().into(),
        // What a container without a type says of its elements.
        _ => T::Nil.name().into(),
    }
}
fn container_name(ty: &DataType) -> Option<String> {
    let element = |i| element_name(&ty.get_container_element_type_or_variant(i));
    match builtin(ty) {
        _ if !ty.container_element_types.iter().any(typed) => None,
        T::Array => Some(format!("Array[{}]", element(0))),
        T::Dictionary => Some(format!("Dictionary[{}, {}]", element(0), element(1))),
        _ => None,
    }
}

impl Class {
    /// The name of its file, which an inner class doesn't have.
    pub fn file(&self) -> &str {
        // Godot's test runner opens its scripts outside of a project.
        if self.is_inner() || faults::is_test() {
            ""
        } else {
            file(self.path())
        }
    }
    /// `GDScript::debug_get_script_name`.
    pub fn short_name(&self) -> String {
        let name = self.name();
        if name.is_empty() {
            file(self.path()).into()
        } else {
            name
        }
    }
}
fn file(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

impl Value {
    /// `_get_var_type`: the type of a value with its class or its elements.
    pub fn described(&self) -> Cow<'static, str> {
        match self {
            Self::Object(o) => o.described().into(),
            Self::Empty(T::Object) => "null instance".into(),
            Self::Class(_) => "GDScript".into(),
            Self::Native(name) => name.to_string().into(),
            Self::Array(a) => match &a.ty {
                Some(ty) => format!("Array[{}]", element_name(ty)).into(),
                None => "Array".into(),
            },
            Self::Dict(d) => match &d.ty {
                Some(ty) => format!(
                    "Dictionary[{}, {}]",
                    element_name(&ty[0]),
                    element_name(&ty[1])
                )
                .into(),
                None => "Dictionary".into(),
            },
            _ => self.kind().name().into(),
        }
    }

    /// The object and the method of a callable, as errors about it name them.
    pub fn target(&self) -> String {
        let of = |v: &Value, name: &str| match v {
            Value::Object(o) if o.freed.get() => name.to_string(),
            Value::Object(o) => match o.class.as_ref().map(|c| c.file()) {
                None | Some("") => format!("{}::{name}", o.native),
                Some(file) => format!("{}({file})::{name}", o.native),
            },
            Value::Class(_) => format!("GDScript::{name}"),
            Value::Native(_) => format!("GDScriptNativeClass::{name}"),
            _ => name.to_string(),
        };
        let Self::Callable(c) = self else {
            return String::new();
        };
        use super::value::Callable;
        match &**c {
            Callable::Method(v, name) => of(v, name),
            Callable::Lambda(l) => of(&l.owner(), &l.method()),
            Callable::Utility(name) => name.to_string(),
            Callable::Bind(inner, _) | Callable::Unbind(inner, _) => inner.target(),
            Callable::Resume(_) => "GDScriptFunctionState::_signal_callback".into(),
            Callable::Redraw(_) => "_redraw_callback".into(),
            Callable::SettingsChanged => "ProjectSettings::_emit_changed".into(),
            Callable::Custom(custom) => custom.show().to_string(),
        }
    }

    /// The value a typed variable takes. `checked` is off when the analyzer
    /// proved the type: Godot then doesn't look whether the object was freed.
    pub fn assigned(self, ty: &DataType, checked: bool) -> Result<Self> {
        match fit(&self, ty)? {
            Fit::Same => return Ok(self),
            Fit::Converts => return self.cast(builtin(ty)),
            Fit::Freed if checked => fault!("Trying to assign invalid previously freed instance."),
            Fit::Freed => return Ok(self),
            Fit::No => {}
        }
        if let Some(wanted) = container_name(ty) {
            let given = self.described();
            match (builtin(ty), &self) {
                (_, Self::Array(_)) if builtin(ty) == T::Array => fault!(
                    "Trying to assign an array of type \"{given}\" to a variable of type \"{wanted}\"."
                ),
                (_, Self::Dict(_)) if builtin(ty) == T::Dictionary => fault!(
                    "Trying to assign a dictionary of type \"{given}\" to a variable of type \"{wanted}\"."
                ),
                _ => fault!(
                    "Trying to assign a value of type \"{given}\" to a variable of type \"{wanted}\"."
                ),
            }
        }
        let is_script = matches!(ty.kind, TypeKind::Class | TypeKind::Script);
        let wanted = match ty.kind {
            TypeKind::Native => ty.native_type.clone(),
            _ if is_script => vm::class_of(ty)?.file().to_string(),
            _ => builtin(ty).name().into(),
        };
        demand!(
            !is_script || self.kind() == T::Object,
            "Trying to assign a non-object value to a variable of type '{wanted}'."
        );
        let given = match &self {
            Self::Object(o) => match o.class.as_ref() {
                Some(class) if is_script => class.file().to_string(),
                _ => o.native.to_string(),
            },
            Self::Class(_) => "GDScript".into(),
            _ => self.kind().name().into(),
        };
        fault!("Trying to assign value of type '{given}' to a variable of type '{wanted}'.")
    }

    /// The `as` operator.
    pub fn cast_as(self, ty: &DataType) -> Result<Self> {
        let is_object = self.kind() == T::Object;
        match ty.kind {
            TypeKind::Builtin | TypeKind::Enum => {
                let t = builtin(ty);
                if self.is(ty)? {
                    return Ok(self);
                }
                let made = match t {
                    T::Array | T::Dictionary if self.kind() == t => return self.convert(ty),
                    _ => super::ops::constructible(t, std::slice::from_ref(&self)),
                };
                faults::or_call_fault(made.map(|()| true), |_| false).and_then(|possible| {
                    demand!(
                        possible,
                        "Invalid cast: could not convert value to '{}'.",
                        t.name()
                    );
                    super::ops::construct(t, vec![self])
                })
            }
            TypeKind::Native | TypeKind::Script | TypeKind::Class => {
                demand!(
                    is_object || matches!(self, Self::Nil) || ty.kind != TypeKind::Native,
                    "Invalid cast: can't convert a non-object value to an object type."
                );
                demand!(
                    is_object || matches!(self, Self::Nil),
                    "Trying to assign a non-object value to a variable of type '{}'.",
                    vm::class_of(ty)?.file()
                );
                demand!(
                    !matches!(&self, Self::Object(o) if o.freed.get()),
                    "Trying to cast a freed object."
                );
                Ok(if self.is(ty)? { self } else { Self::Nil })
            }
            _ => Ok(self),
        }
    }

    /// What a function with a return type gives back.
    pub fn returned(self, ty: &DataType, checked: bool) -> Result<Self> {
        match fit(&self, ty)? {
            Fit::Same => return Ok(self),
            Fit::Converts => return self.cast(builtin(ty)),
            Fit::Freed if checked => fault!("Trying to return a previously freed instance."),
            Fit::Freed => return Ok(self),
            Fit::No => {}
        }
        let wanted = match container_name(ty) {
            // Godot names the elements differently when it isn't an array at all.
            Some(_) if builtin(ty) == T::Array && self.kind() != T::Array => {
                format!("Array[{}]", builtin(&ty.container_element_types[0]).name())
            }
            Some(name) => name,
            None => element_name(ty),
        };
        fault!(
            "Trying to return a value of type \"{}\" from a function whose return type is \"{wanted}\".",
            self.described()
        )
    }

    /// The value a parameter takes, or nothing when it can't.
    fn accepted(self, ty: &DataType) -> Result<Option<Self>> {
        Ok(match fit(&self, ty)? {
            Fit::Same => Some(self),
            Fit::Converts => Some(self.cast(builtin(ty))?),
            // A packed array becomes an array of the right type.
            Fit::No
                if container_name(ty).is_some()
                    && self.kind() != builtin(ty)
                    && convertible(self.kind(), builtin(ty)) =>
            {
                Some(self.convert(ty)?)
            }
            Fit::Freed | Fit::No => None,
        })
    }

    /// The value a member takes from outside, or nothing when it can't.
    pub fn member(self, ty: &DataType) -> Result<Option<Self>> {
        if matches!(fit(&self, ty)?, Fit::Same) {
            return Ok(Some(self));
        }
        let t = builtin(ty);
        if t == T::Object || super::ops::constructible(t, std::slice::from_ref(&self)).is_err() {
            return Ok(None);
        }
        let made = super::ops::construct(t, vec![self])?;
        Ok(Some(made).filter(|v| same_elements(ty, v)))
    }
}

/// The arguments a script's function gets.
pub fn parameters<'a>(types: impl Iterator<Item = &'a DataType>, args: &mut [Value]) -> Result<()> {
    for (i, ty) in types.enumerate().take(args.len()) {
        match args[i].clone().accepted(ty)? {
            Some(v) => args[i] = v,
            None => return Err(faults::argument(i, builtin(ty), args, "")),
        }
    }
    Ok(())
}

/// The built-in type of an engine method's argument, and its class.
pub fn engine_type(ty: &str) -> (T, Option<&str>) {
    if ty == "Variant" {
        return (T::Nil, None);
    }
    if let Some(t) = T::from_name(ty) {
        return (t, None);
    }
    match ty.split_once("::") {
        Some(("enum" | "bitfield", _)) => (T::Int, None),
        Some(("typedarray", _)) => (T::Array, None),
        Some(("typeddictionary", _)) => (T::Dictionary, None),
        Some(_) => (T::Nil, None),
        None => (T::Object, Some(ty)),
    }
}

/// Checks the arguments of an engine function as its binding does.
pub fn check_arguments(method: &Method, args: &[Value]) -> Result<()> {
    let most = method.args.len();
    if args.len() > most && !method.is_vararg {
        return Err(faults::call(
            faults::CallFaultKind::TooMany(most),
            args.len(),
        ));
    }
    let least = most.saturating_sub(method.defaults);
    if args.len() < least {
        return Err(faults::call(
            faults::CallFaultKind::TooFew(most),
            args.len(),
        ));
    }
    for (i, (ty, v)) in method.args.iter().zip(args).enumerate() {
        if !fits_engine(ty, v) {
            return Err(faults::argument(i, engine_type(ty).0, args, ""));
        }
    }
    Ok(())
}
/// Calls an engine method. An argument of the wrong type doesn't prevent it:
/// the method runs with what Godot makes of it, and the call fails after.
///
/// What the method gives all the same is kept for `take_forced`.
pub fn bound<V: Into<Option<Value>>>(
    method: &Method,
    args: &[Value],
    run: impl FnOnce(&[Value]) -> Result<V>,
) -> Result<V> {
    let Err(e) = check_arguments(method, args) else {
        return run(args);
    };
    if matches!(e.downcast_ref(), Some(Fault::Call(c)) if matches!(c.kind, CallFaultKind::Argument { .. }))
    {
        let forced = method.args.iter().zip(args);
        let forced = forced.map(|(ty, v)| forced_to_engine(ty, v));
        let mut forced = forced.collect::<Result<Vec<_>>>()?;
        forced.extend(args.iter().skip(method.args.len()).cloned());
        let result = run(&forced)?.into();
        drop(FORCED.replace(result));
    }
    Err(e)
}
thread_local! {
    static FORCED: std::cell::RefCell<Option<Value>> = const { std::cell::RefCell::new(None) };
}
/// What the last method gave that was called with arguments it refuses.
pub fn take_forced() -> Option<Value> {
    FORCED.take()
}
/// What Godot makes of a value for this type, even when it refuses it.
pub fn forced_to_engine(ty: &str, v: &Value) -> Result<Value> {
    if fits_engine(ty, v) {
        return Ok(v.clone());
    }
    match engine_type(ty).0 {
        // One of another class.
        T::Object => Ok(super::ops::default(T::Object)),
        t => v.lenient(t),
    }
}
/// Whether an argument or a property of this type takes the value.
pub fn fits_engine(ty: &str, v: &Value) -> bool {
    let (wanted, class) = engine_type(ty);
    convertible(v.kind(), wanted)
        && match (class, v) {
            (Some(class), Value::Object(o)) => o.freed.get() || o.is_native(class),
            (Some(class), Value::Class(_)) => vm::inherits("GDScript", class),
            _ => true,
        }
}

/// An engine method gives its typed arrays their type.
pub fn engine_result(method: &Method, value: Value) -> Result<Value> {
    use gdanalyzer::types::TypeSource::AnnotatedExplicit as Explicit;
    let Some(element) = method.ret.strip_prefix("typedarray::") else {
        return Ok(value);
    };
    let Value::Array(a) = &value else {
        return Ok(value);
    };
    let ty = match engine_type(element) {
        (T::Nil, _) => return Ok(value),
        (T::Object, Some(class)) => DataType::native(class, Explicit),
        (t, _) => DataType::builtin(t, Explicit),
    };
    Ok(Value::Array(Rc::new(Arr {
        items: a.items.take().into(),
        ty: Some(ty.into()),
        ..Default::default()
    })))
}

/// `ContainerTypeValidate::validate`: what a typed container keeps of a value.
/// Without one, the error is reported. `doing` and `place` are its words.
pub fn element(ty: &DataType, v: Value, doing: &str, place: &str) -> Result<Option<Value>> {
    let wanted = builtin(ty);
    if !typed(ty) || ty.unknown {
        return Ok(Some(v));
    }
    if wanted != T::Object || v.kind() != T::Object {
        // null is an object to a container of objects.
        if v.kind() == wanted || (wanted == T::Object && v.kind() == T::Nil) {
            return Ok(Some(v));
        }
        if convertible(v.kind(), wanted) {
            return v.cast(wanted).map(Some);
        }
        return faults::refused(
            None,
            "Method/function failed. Returning: nullptr",
            &format!(
                "Attempted to {doing} a variable of type '{}' into a {place} of incompatible type '{}'.",
                v.kind().name(),
                wanted.name()
            ),
        );
    }
    let why = match (&v, fit(&v, ty)?) {
        (_, Fit::Same | Fit::Converts) => return Ok(Some(v)),
        (_, Fit::Freed) => format!(
            "Attempted to {doing} an invalid (previously freed?) object instance into a '{place}'."
        ),
        (_, Fit::No) => {
            let native = match ty.kind {
                TypeKind::Native => ty.native_type.clone(),
                _ => vm::native_of(ty)?.to_string(),
            };
            let (given, name) = match &v {
                Value::Object(o) => (
                    o.native.to_string(),
                    o.class.as_ref().and_then(|c| c.global_name()),
                ),
                _ => ("GDScript".into(), None),
            };
            if vm::inherits(&given, &native) {
                format!(
                    "Attempted to {doing} an object into a {place} of incompatible type 'GDScript'."
                )
            } else {
                format!(
                    "Attempted to {doing} an object of type '{}' into a {place} of incompatible type '{native}'.",
                    name.unwrap_or(given)
                )
            }
        }
    };
    faults::refused(None, "Method/function failed. Returning: false", &why)
}

/// `ContainerTypeValidate::can_reference`: whether everything a container of `other`
/// has can go in one of this type.
fn can_reference(ty: &DataType, other: &DataType) -> Result<bool> {
    if builtin(ty) != builtin(other) || builtin(ty) != T::Object {
        return Ok(builtin(ty) == builtin(other));
    }
    if !vm::inherits(&other.native_type, &ty.native_type) {
        return Ok(false);
    }
    let is_script = |ty: &DataType| matches!(ty.kind, TypeKind::Class | TypeKind::Script);
    if !is_script(ty) || !is_script(other) {
        return Ok(!is_script(ty));
    }
    let wanted = vm::class_of(ty)?;
    let chain = vm::class_of(other)?.chain();
    Ok(chain
        .iter()
        .any(|class| std::rc::Rc::ptr_eq(class, &wanted)))
}

/// Why `assign` refuses the elements of another container.
enum Refused {
    /// The one at this index can't become one of this container.
    At(usize),
    /// None can, whatever they are. Tells whether one of the types is a class.
    All(bool),
}

/// What `assign` makes of the elements of another container.
fn assigned(
    ty: &DataType,
    from: &DataType,
    items: Vec<Value>,
    place: &str,
) -> Result<Result<Vec<Value>, Refused>> {
    let (wanted, given) = (builtin(ty), builtin(from));
    let same = given == wanted && ty.same_as(from);
    if wanted == T::Nil || same || given == T::Object && can_reference(ty, from)? {
        return Ok(Ok(items));
    }
    let narrows = match given {
        T::Nil => wanted == T::Object,
        T::Object => can_reference(from, ty)?,
        _ => false,
    };
    if narrows {
        for (i, item) in items.iter().enumerate() {
            let fits = match item.kind() {
                T::Nil => true,
                T::Object => element(ty, item.clone(), "assign", place)?.is_some(),
                _ => false,
            };
            if !fits {
                return Ok(Err(Refused::At(i)));
            }
        }
        return Ok(Ok(items));
    }
    if wanted == T::Object || given == T::Object {
        return Ok(Err(Refused::All(true)));
    }
    if given != T::Nil && !convertible(given, wanted) {
        return Ok(Err(Refused::All(false)));
    }
    let mut made = vec![];
    for (i, item) in items.into_iter().enumerate() {
        if item.kind() != wanted && !convertible(item.kind(), wanted) {
            return Ok(Err(Refused::At(i)));
        }
        made.push(item.cast(wanted)?);
    }
    Ok(Ok(made))
}
fn not_assigned(why: String) -> Result<()> {
    faults::refused((), "Method/function failed.", &why)
}

impl Arr {
    /// `Array::assign`.
    pub fn assign(&self, other: &Value) -> Result<()> {
        let items = other.items().context("expected an array")?;
        let (any, kinds) = (DataType::default(), items.clone());
        let ty = self.ty.as_deref().unwrap_or(&any);
        let from = match other {
            Value::Array(a) => a.ty.as_deref().unwrap_or(&any),
            _ => &any,
        };
        let (given, wanted) = (builtin(from).name(), builtin(ty).name());
        match assigned(ty, from, items, "TypedArray")? {
            Ok(items) => {
                drop(self.items.replace(items));
                Ok(())
            }
            Err(Refused::At(i)) => not_assigned(format!(
                "Unable to convert array index {i} from '{}' to '{wanted}'.",
                kinds[i].kind().name()
            )),
            Err(Refused::All(true)) => not_assigned(format!(
                "Cannot assign contents of \"Array[{given}]\" to \"Array[{wanted}]\"."
            )),
            Err(Refused::All(false)) => not_assigned(format!(
                "Cannot assign contents of 'Array[{given}]' to 'Array[{wanted}]'."
            )),
        }
    }

    /// What a typed array keeps of a value. Without one, it told why.
    pub fn validated(&self, v: Value, doing: &str) -> Result<Option<Value>> {
        let Some(ty) = &self.ty else {
            return Ok(Some(v));
        };
        let kept = element(ty, v, doing, "TypedArray")?;
        if kept.is_none() {
            faults::report("Parameter \"value\" is null.", "");
        }
        Ok(kept)
    }
}

impl Dict {
    /// `Dictionary::assign`.
    pub fn assign(&self, other: &Self) -> Result<()> {
        let any = [DataType::default(), DataType::default()];
        let side = |d: &'_ Self, i: usize| d.ty.as_ref().map_or(any[i].clone(), |ty| ty[i].clone());
        let name = |d: &Self, i| builtin(&side(d, i)).name();
        let (keys, values): (Vec<_>, Vec<_>) = other.map.borrow().values().cloned().unzip();
        // Godot forgets a quote in one of the two.
        let all = |is_object| {
            not_assigned(format!(
                "Cannot assign contents of \"Dictionary[{}, {}]\" to \"Dictionary[{}, {}]{}.",
                name(other, 0),
                name(other, 1),
                name(self, 0),
                name(self, 1),
                if is_object { "\"" } else { "" }
            ))
        };
        let given = keys.clone();
        let place = "TypedDictionary.Key";
        let keys = match assigned(&side(self, 0), &side(other, 0), keys, place)? {
            Ok(keys) => keys,
            Err(Refused::At(i)) => {
                return not_assigned(format!(
                    "Unable to convert key from \"{}\" to \"{}\".",
                    given[i].kind().name(),
                    name(self, 0)
                ));
            }
            Err(Refused::All(is_object)) => return all(is_object),
        };
        let given = values.clone();
        let place = "TypedDictionary.Value";
        let values = match assigned(&side(self, 1), &side(other, 1), values, place)? {
            Ok(values) => values,
            Err(Refused::At(i)) => {
                return not_assigned(format!(
                    "Unable to convert value at key \"{}\" from \"{}\" to \"{}\".",
                    keys[i].show()?,
                    given[i].kind().name(),
                    name(self, 1)
                ));
            }
            Err(Refused::All(is_object)) => return all(is_object),
        };
        let made = Self {
            ty: self.ty.clone(),
            ..Self::default()
        };
        for (key, value) in keys.into_iter().zip(values) {
            made.set(key, value)?;
        }
        drop(self.map.replace(made.map.take()));
        Ok(())
    }

    pub fn validated(&self, side: usize, v: Value, doing: &str) -> Result<Option<Value>> {
        let Some(ty) = &self.ty else {
            return Ok(Some(v));
        };
        let (place, name) = [
            ("TypedDictionary.Key", "key"),
            ("TypedDictionary.Value", "value"),
        ][side];
        let kept = element(&ty[side], v, doing, place)?;
        if kept.is_none() {
            faults::report(&format!("Parameter \"{name}\" is null."), "");
        }
        Ok(kept)
    }

    /// `Dictionary::set`. Tells whether the pair was written.
    pub fn put(&self, key: Value, value: Value) -> Result<bool> {
        if self.readonly.get() {
            return faults::refused(
                false,
                "Condition \"_p->read_only\" is true. Returning: false",
                "Dictionary is in read-only state.",
            );
        }
        let Some(key) = self.validated(0, key, "set")? else {
            return Ok(false);
        };
        let Some(value) = self.validated(1, value, "set")? else {
            return Ok(false);
        };
        self.set(key, value).map(|()| true)
    }
    /// The same for an assignment, which also ends the function when the
    /// dictionary can't change.
    pub fn put_from_script(&self, key: Value, value: Value) -> Result<bool> {
        let written = self.put(key, value)?;
        demand!(
            !self.readonly.get(),
            "Invalid assignment on read-only value (on base: 'Dictionary')."
        );
        Ok(written)
    }
}

/// An array literal, whose elements the analyzer gave a type.
pub fn typed_array(ty: &DataType, items: Vec<Value>) -> Result<Value> {
    let element = ty.container_element_types.first().context("no type")?;
    let target = Arr {
        ty: Some(element.clone().into()),
        ..Default::default()
    };
    for item in items {
        // One that doesn't fit leaves the default value in its place.
        let item = match target.validated(item, "set")? {
            Some(item) => item,
            None => super::ops::default(builtin(element)),
        };
        target.items.borrow_mut().push(item);
    }
    Ok(Value::Array(target.into()))
}

/// The value a function that failed gives back.
pub fn empty(ty: &DataType) -> Value {
    if !ty.is_hard_type() || builtin(ty) == T::Object {
        return Value::Nil;
    }
    let value = super::ops::default(builtin(ty));
    value.clone().convert(ty).unwrap_or(value)
}

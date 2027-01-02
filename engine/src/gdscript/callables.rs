//! What `Callable` and `Signal` know about themselves, and their methods.
use super::{
    builtins::is_gdscript_utility,
    extension::engine,
    faults::{self, CallFaultKind, refused, report},
    lists::int,
    object::Obj,
    typing,
    value::{Callable, Dict, Value, array, text},
    vm,
};
use anyhow::{Context, Result, bail};
use gdanalyzer::types::VariantType as T;
use std::rc::Rc;

/// `Callable.create`.
pub fn create(receiver: &Value, name: Rc<str>) -> Result<Value> {
    if name.is_empty() {
        return refused(
            Value::Empty(T::Callable),
            "Condition \"p_method == StringName()\" is true. Returning: Callable()",
            "Method argument to Callable::create method must be a non-empty string.",
        );
    }
    if !matches!(receiver.kind(), T::Nil | T::Object) && builtin_arity(receiver, &name).is_none() {
        // Godot asks for the hash of the method.
        report("Parameter \"method\" is null.", "");
    }
    Ok(method_of(receiver, name))
}
/// `Callable(object, method)`.
pub fn of_object(receiver: &Value, name: Rc<str>) -> Result<Value> {
    if name.is_empty() {
        let why = "Method argument to Callable constructor must be a non-empty string.";
        report(why, "");
        return Ok(Value::Empty(T::Callable));
    }
    Ok(method_of(receiver, name))
}
fn method_of(receiver: &Value, name: Rc<str>) -> Value {
    let receiver = match receiver {
        Value::Empty(T::Object) => Value::Nil,
        v => v.clone(),
    };
    Value::Callable(Callable::Method(receiver, name).into())
}

impl Callable {
    /// Whether it is a method of an object, and not something Godot wraps.
    pub fn is_standard(&self) -> bool {
        matches!(
            self,
            Self::Method(
                Value::Nil | Value::Object(_) | Value::Class(_) | Value::Native(_),
                _
            )
        )
    }

    pub fn is_valid(&self) -> bool {
        match self {
            Self::Method(Value::Object(o), name) => {
                !o.freed.get()
                    && (&**name == "free" || o.script_function(name) || o.has_native_method(name))
            }
            Self::Method(Value::Class(class), name) => {
                class
                    .static_function(name)
                    .is_some_and(|(.., is_static)| is_static)
                    || vm::native_method("GDScript", name).is_some()
            }
            // The static methods of engine classes are only reachable by name.
            Self::Method(Value::Nil | Value::Native(_), _) => false,
            Self::Method(v, name) => builtin_arity(v, name).is_some(),
            Self::Lambda(l) => l.is_alive(),
            Self::Bind(inner, _) | Self::Unbind(inner, _) => is_valid(inner),
            Self::Redraw(o) => !o.freed.get(),
            Self::Utility(_) | Self::Resume(_) | Self::SettingsChanged => true,
            Self::Custom(custom) => custom.is_valid(),
        }
    }

    /// Whether the object of its method exists.
    pub fn has_object(&self) -> bool {
        match self {
            Self::Method(Value::Object(o), _) => !o.freed.get(),
            Self::Method(v, _) => !matches!(v, Value::Nil),
            _ => true,
        }
    }

    /// The object whose method it is, even a freed one.
    fn object(&self) -> Result<Value> {
        Ok(match self {
            Self::Method(v, _) if self.is_standard() => v.clone(),
            Self::Method(..) | Self::Utility(_) => Value::Nil,
            Self::Lambda(l) => l.owner(),
            Self::Bind(Value::Callable(inner), _) | Self::Unbind(Value::Callable(inner), _) => {
                inner.object()?
            }
            Self::Bind(..) | Self::Unbind(..) => Value::Nil,
            Self::Resume(task) => Value::Object(task.state().clone()),
            Self::Redraw(o) => Value::Object(o.clone()),
            Self::SettingsChanged => Value::Object(vm::singleton("ProjectSettings")),
            Self::Custom(custom) => custom.object().map_or(Value::Nil, Value::Object),
        })
    }

    fn method(&self) -> Result<Rc<str>> {
        Ok(match self {
            Self::Method(_, name) | Self::Utility(name) => name.clone(),
            Self::Lambda(l) => l.method().into(),
            Self::Bind(Value::Callable(inner), _) | Self::Unbind(Value::Callable(inner), _) => {
                inner.method()?
            }
            Self::Bind(..) | Self::Unbind(..) => "".into(),
            Self::Resume(_) => "_signal_callback".into(),
            Self::Redraw(_) => "CanvasItem::_redraw_callback".into(),
            Self::SettingsChanged => "ProjectSettings::_emit_changed".into(),
            Self::Custom(custom) => {
                let why = format!("Can't get method on CallableCustom \"{}\".", custom.show());
                let code = "Method/function failed. Returning: StringName()";
                refused("".into(), code, &why)?
            }
        })
    }

    /// How many arguments it takes, if Godot can tell.
    fn arity(&self) -> Result<Option<i64>> {
        Ok(match self {
            _ if self.is_standard() && !self.is_valid() => None,
            Self::Method(Value::Object(o), name) => object_arity(o, name),
            Self::Method(Value::Class(class), name) => match vm::native_method("GDScript", name) {
                Some(method) => Some(method.args.len() as i64),
                None => Some(class.arity(name)),
            },
            Self::Method(v, name) => builtin_arity(v, name),
            Self::Lambda(l) => Some(l.arity() as i64),
            Self::Utility(name) => Some(match &**name {
                "char" | "len" | "load" | "ord" | "type_exists" | "inst_to_dict"
                | "dict_to_inst" => 1,
                "is_instance_of" | "convert" => 2,
                "Color8" => 4,
                name if is_gdscript_utility(name) => 0,
                name => engine()
                    .utility_functions
                    .get(name)
                    .context("unknown argument count")?
                    .args
                    .len() as i64,
            }),
            Self::Bind(inner, bound) => inner_arity(inner)?.map(|n| n - bound.len() as i64),
            Self::Unbind(inner, count) => inner_arity(inner)?.map(|n| n + *count as i64),
            // The function takes any number of arguments, and the state is bound to it.
            Self::Resume(_) => Some(-1),
            Self::Redraw(_) | Self::SettingsChanged => Some(0),
            Self::Custom(custom) => Some(custom.arity()),
        })
    }

    /// How many arguments of a call it takes away.
    pub fn unbound(&self) -> usize {
        let inner = |v: &Value| match v {
            Value::Callable(c) => c.unbound(),
            _ => 0,
        };
        match self {
            Self::Bind(v, bound) => inner(v).saturating_sub(bound.len()),
            Self::Unbind(v, count) => inner(v) + count,
            _ => 0,
        }
    }
    /// The arguments it adds to those of a call.
    fn bound(&self) -> Vec<Value> {
        match self {
            Self::Bind(Value::Callable(inner), added) => {
                let added = added.len().saturating_sub(inner.unbound());
                let Self::Bind(_, all) = self else {
                    return vec![];
                };
                [all[..added].to_vec(), inner.bound()].concat()
            }
            Self::Bind(_, added) => added.clone(),
            Self::Unbind(Value::Callable(inner), _) => inner.bound(),
            Self::Resume(task) => vec![Value::Object(task.state().clone())],
            _ => vec![],
        }
    }
    /// `get_bound_arguments_count`, which can differ from the number of arguments.
    fn bound_count(&self) -> usize {
        self.bound().len()
    }
}

fn is_valid(v: &Value) -> bool {
    matches!(v, Value::Callable(c) if c.is_valid())
}
fn inner_arity(v: &Value) -> Result<Option<i64>> {
    match v {
        Value::Callable(c) => c.arity(),
        _ => Ok(None),
    }
}
fn builtin_arity(v: &Value, name: &str) -> Option<i64> {
    let methods = &engine().builtins.get(v.kind().name())?.methods;
    methods.get(name).map(|method| method.args.len() as i64)
}
fn object_arity(o: &Obj, name: &str) -> Option<i64> {
    if name == "free" {
        return Some(0);
    }
    if let Some(class) = o.class.as_ref().filter(|class| class.has_function(name)) {
        return Some(class.arity(name));
    }
    vm::native_member(&o.native, |c| {
        c.method_info(name).map(|m| m.args.len() as i64)
    })
}

/// The number scripts know an object by.
fn object_id(v: &Value) -> Result<i64> {
    Ok(match v {
        Value::Object(o) => o.identify(),
        Value::Class(class) => class.id as i64,
        Value::Nil => 0,
        v => bail!("the id of a {} is unsupported", v.described()),
    })
}
/// The object, or null when it is freed.
fn living(v: Value) -> Value {
    match v {
        Value::Object(o) if !o.freed.get() => Value::Object(o),
        v @ (Value::Class(_) | Value::Native(_)) => v,
        _ => Value::Empty(T::Object),
    }
}

/// `Callable::rpcp`.
fn rpc(v: &Value, mut args: Vec<Value>) -> Result<()> {
    let given = args.len();
    match v {
        Value::Callable(c) => match &**c {
            Callable::Bind(inner, bound) => {
                args.extend(bound.iter().cloned());
                rpc(inner, args)
            }
            Callable::Unbind(_, count) if given < *count => {
                Err(faults::call(CallFaultKind::TooFew(*count), given))
            }
            Callable::Unbind(inner, count) => {
                args.truncate(given - count);
                rpc(inner, args)
            }
            Callable::Method(Value::Object(o), _) if o.freed.get() || !o.is_native("Node") => {
                Err(faults::call(CallFaultKind::NoInstance, given))
            }
            Callable::Method(Value::Object(_), _) => bail!("the rpc() of a node is unsupported"),
            c if c.is_standard() => Err(faults::call(CallFaultKind::NoInstance, given)),
            _ => Err(faults::call(CallFaultKind::NoMethod, given)),
        },
        _ => Err(faults::call(CallFaultKind::NoInstance, given)),
    }
}

/// The methods of a `Callable`, which can be an empty one.
pub fn method(v: &Value, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let c = match v {
        Value::Callable(c) => Some(&**c),
        _ => None,
    };
    let is_standard = c.is_some_and(Callable::is_standard);
    Ok(Some(match name {
        "call" => vm::call_value(v, args.to_vec())?,
        "callv" => {
            // It doesn't tell when the call fails.
            let args = args[0].items().context("expected an Array")?;
            drop(typing::take_forced());
            faults::or_call_fault(vm::call_value(v, args), |fault| match fault.kind {
                CallFaultKind::Unbound(_) => Value::Nil,
                CallFaultKind::Argument { .. } => {
                    typing::take_forced().unwrap_or_else(|| vm::fallback(v))
                }
                _ => vm::fallback(v),
            })?
        }
        "call_deferred" => {
            vm::defer(v.clone(), args.to_vec());
            Value::Nil
        }
        "rpc" => rpc(v, args.to_vec()).map(|()| Value::Nil)?,
        "rpc_id" => match args {
            [Value::Int(_), args @ ..] => rpc(v, args.to_vec()).map(|()| Value::Nil)?,
            _ => return Err(faults::argument(0, T::Int, args, "")),
        },
        "bind" => Value::Callable(Callable::Bind(v.clone(), args.to_vec()).into()),
        "bindv" => match args[0].items().context("expected an Array")? {
            args if args.is_empty() => v.clone(),
            args => Value::Callable(Callable::Bind(v.clone(), args).into()),
        },
        "unbind" => {
            let count = int(args, 0, 0)?;
            if count <= 0 {
                return refused(
                    Some(v.clone()),
                    "Condition \"p_argcount <= 0\" is true. Returning: Callable(*this)",
                    "Amount of unbind() arguments must be 1 or greater.",
                );
            }
            Value::Callable(Callable::Unbind(v.clone(), count as usize).into())
        }
        "is_null" => Value::Bool(c.is_none()),
        "is_standard" => Value::Bool(is_standard),
        "is_custom" => Value::Bool(c.is_some() && !is_standard),
        "is_valid" => Value::Bool(is_valid(v)),
        "get_method" => Value::Name(c.map_or(Ok("".into()), Callable::method)?),
        "get_object" => living(c.map_or(Ok(Value::Nil), Callable::object)?),
        "get_object_id" => Value::Int(object_id(&c.map_or(Ok(Value::Nil), Callable::object)?)?),
        "get_argument_count" => Value::Int(inner_arity(v)?.unwrap_or(0)),
        "get_bound_arguments" => array(c.map_or(vec![], Callable::bound)),
        "get_bound_arguments_count" => Value::Int(c.map_or(0, Callable::bound_count) as i64),
        "get_unbound_arguments_count" => Value::Int(c.map_or(0, Callable::unbound) as i64),
        "hash" => Value::Int(v.hash()?.into()),
        _ => return Ok(None),
    }))
}

/// The methods of a `Signal`. Most of them need its object.
pub fn signal_method(v: &Value, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let (owner, signal) = match v {
        Value::Signal(o, name) => (Some(o), name.clone()),
        _ => (None, "".into()),
    };
    let object = owner.filter(|o| !o.freed.get());
    let missing = |value: Value| refused(Some(value), "Parameter \"obj\" is null.", "");
    Ok(Some(match name {
        "is_null" => Value::Bool(owner.is_none()),
        "get_name" => Value::Name(signal),
        "get_object" => object.map_or(Value::Empty(T::Object), |o| Value::Object(o.clone())),
        "get_object_id" => Value::Int(owner.map_or(0, |o| o.identify())),
        "hash" => Value::Int(v.hash()?.into()),
        "emit" => {
            if let Some(o) = object {
                o.emit_signal(&signal, args.to_vec())?;
            }
            Value::Nil
        }
        "get_connections" => {
            let connections = object.map_or(vec![], |o| o.connections());
            let connections = connections.into_iter().filter(|(name, ..)| *name == signal);
            let entries = connections.map(|(_, callable, flags)| {
                let entry = Dict::default();
                entry.set(text("signal"), v.clone())?;
                entry.set(text("callable"), callable)?;
                entry.set(text("flags"), Value::Int(flags))?;
                Ok(Value::Dict(entry.into()))
            });
            array(entries.collect::<Result<_>>()?)
        }
        "connect" => match object {
            Some(o) => {
                let flags = args.get(1).map_or(Ok(0), Value::to_int)?;
                o.connect(&signal, args[0].clone(), i64::from(flags as u32))?
            }
            None => return missing(Value::Int(3)),
        },
        "disconnect" => match object {
            Some(o) => o.disconnect(&signal, &args[0]).map(|()| Value::Nil)?,
            None => return missing(Value::Nil),
        },
        "is_connected" => match object {
            Some(o) => Value::Bool(o.is_connected(&signal, &args[0])?),
            None => return missing(Value::Bool(false)),
        },
        "has_connections" => match object {
            Some(o) => Value::Bool(o.has_connections(&signal)?),
            None => return missing(Value::Bool(false)),
        },
        _ => return Ok(None),
    }))
}

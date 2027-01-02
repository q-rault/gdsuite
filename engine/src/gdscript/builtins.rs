//! Global functions, and the methods of the built-in types.
use super::{
    callables, classdb, colors, dictionaries,
    extension::{self, engine},
    faults::{self, CallFaultKind, print, print_error, refused, report, warn},
    files, folders, keys,
    libm::{self, Libm},
    lists, marshalls, ops, random, saver, scalars, settings, sorting, spatial, strings, system,
    typing,
    value::{Dict, Value, array, escape, math, text},
    vectors::{self, Args},
    vm,
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::{
    ast::BinaryOp as Op,
    engine::Method,
    types::{ALL_VARIANT_TYPES, DataType, TypeKind, VariantType as T},
};
use std::rc::Rc;

pub fn is_gdscript_utility(name: &str) -> bool {
    matches!(
        name,
        "Color8"
            | "char"
            | "convert"
            | "dict_to_inst"
            | "get_stack"
            | "inst_to_dict"
            | "is_instance_of"
            | "len"
            | "load"
            | "ord"
            | "print_debug"
            | "print_stack"
            | "range"
            | "type_exists"
    )
}

fn show_all(args: &[Value], separator: &str) -> Result<String> {
    Ok(args
        .iter()
        .map(Value::show)
        .collect::<Result<Vec<_>>>()?
        .join(separator))
}

/// The bytes of a PackedByteArray.
pub fn bytes(v: &Value) -> Result<Vec<u8>> {
    let items = match v {
        Value::Packed(T::PackedByteArray, a) => a.items.borrow(),
        _ => bail!("expected a PackedByteArray"),
    };
    items.iter().map(|b| Ok(b.to_int()? as u8)).collect()
}

pub fn utility_from(script: &str, name: &str, args: Vec<Value>) -> Result<Value> {
    if name == "load"
        && let [path] = args.as_slice()
        && path.as_text().is_some()
    {
        let path = path.to_text()?;
        return vm::load_or_null(&gdanalyzer::project::resolve_path(script, &path));
    }
    utility(name, args)
}

/// An argument a global function refuses, in its own words if it has some.
fn refuse(args: &[Value], at: usize, expected: T, why: &str) -> Result<()> {
    Err(faults::argument(at, expected, args, why))
}

fn is_character(code: i64) -> bool {
    u32::try_from(code).is_ok_and(|code| code > 0 && char::from_u32(code).is_some())
}

/// What Godot refuses before it runs a global function.
fn check_utility(name: &str, args: &[Value]) -> Result<()> {
    let number = |v: &Value| matches!(v, Value::Int(_) | Value::Float(_));
    if is_gdscript_utility(name) {
        let (least, most, types): (usize, usize, &[T]) = match name {
            "convert" => (2, 2, &[T::Nil, T::Int]),
            "type_exists" => (1, 1, &[T::StringName]),
            "char" => (1, 1, &[T::Int]),
            "ord" | "load" => (1, 1, &[T::String]),
            "range" => (1, 3, &[T::Int; 3]),
            "Color8" => (3, 4, &[T::Int; 4]),
            "inst_to_dict" => (1, 1, &[T::Object]),
            "dict_to_inst" => (1, 1, &[T::Dictionary]),
            "len" => (1, 1, &[]),
            "is_instance_of" => (2, 2, &[]),
            "print_stack" | "get_stack" => (0, 0, &[]),
            _ => (0, usize::MAX, &[]),
        };
        if args.len() < least {
            return Err(faults::call(CallFaultKind::TooFew(least), args.len()));
        }
        if args.len() > most {
            return Err(faults::call(CallFaultKind::TooMany(most), args.len()));
        }
        let wrong = types
            .iter()
            .zip(args)
            .position(|(ty, v)| !typing::convertible(v.kind(), *ty));
        if let Some(at) = wrong {
            return refuse(args, at, types[at], "");
        }
        return match (name, args) {
            ("ord", [s]) if s.to_text()?.chars().count() != 1 => refuse(
                args,
                0,
                T::String,
                "Expected a string of length 1 (a character).",
            ),
            ("char", [code]) if !is_character(code.to_int()?) => {
                let why = format!("{} is not a valid character code.", code.to_int()?);
                refuse(args, 0, T::Int, &why)
            }
            ("range", [_, _, step]) if step.to_int()? == 0 => {
                refuse(args, 2, T::Int, "Step argument is 0!")
            }
            ("len", [v])
                if !matches!(
                    v,
                    Value::Str(_)
                        | Value::Name(_)
                        | Value::Array(_)
                        | Value::Packed(..)
                        | Value::Dict(_)
                ) =>
            {
                let why = format!(
                    "Value of type '{}' can't provide a length.",
                    v.kind().name()
                );
                refuse(args, 0, T::Nil, &why)
            }
            ("is_instance_of", [Value::Object(o), Value::Class(_) | Value::Native(_)])
                if o.freed.get() =>
            {
                refuse(
                    args,
                    0,
                    T::Nil,
                    "Value argument is a previously freed instance.",
                )
            }
            _ => Ok(()),
        };
    }
    let method = engine()
        .utility_functions
        .get(name)
        .with_context(|| format!("unknown function {name}"))?;
    if !method.is_vararg {
        typing::check_arguments(method, args)?;
    }
    let simple = matches!(
        args.first().map(Value::kind),
        Some(
            T::Int
                | T::Float
                | T::Vector2
                | T::Vector2i
                | T::Vector3
                | T::Vector3i
                | T::Vector4
                | T::Vector4i
        )
    );
    match (name, args) {
        ("floor" | "ceil" | "round" | "abs" | "sign" | "snapped", _) if !simple => refuse(
            args,
            0,
            T::Nil,
            "Argument \"x\" must be \"int\", \"float\", \"Vector2\", \"Vector2i\", \"Vector3\", \
             \"Vector3i\", \"Vector4\", or \"Vector4i\".",
        ),
        ("snapped", [x, step]) if number(x) && !number(step) => refuse(
            args,
            1,
            T::Nil,
            "Argument \"step\" must be \"int\" or \"float\".",
        ),
        ("snapped", [x, step]) if !number(x) && x.kind() != step.kind() => {
            refuse(args, 1, x.kind(), "")
        }
        ("lerp", [from, to, _]) => match from.kind() {
            T::Int
            | T::Float
            | T::Vector2
            | T::Vector3
            | T::Vector4
            | T::Quaternion
            | T::Basis
            | T::Color
            | T::Transform2D
            | T::Transform3D => {
                if from.kind() == to.kind() || (number(from) && number(to)) {
                    Ok(())
                } else {
                    refuse(args, 1, from.kind(), "")
                }
            }
            _ => refuse(
                args,
                0,
                T::Nil,
                "Argument \"from\" must be \"int\", \"float\", \"Vector2\", \"Vector3\", \
                 \"Vector4\", \"Color\", \"Quaternion\", \"Basis\", \"Transform2D\", or \
                 \"Transform3D\".",
            ),
        },
        ("wrap", [x, ..]) => match args.iter().position(|v| !number(v)) {
            Some(0) => refuse(args, 0, T::Float, ""),
            Some(at) => refuse(args, at, x.kind(), ""),
            None => Ok(()),
        },
        ("min" | "max", _) if args.len() < 2 => {
            Err(faults::call(CallFaultKind::TooFew(2), args.len()))
        }
        ("min" | "max", _) => match args.iter().position(|v| !number(v)) {
            Some(at) => refuse(args, at, T::Float, ""),
            None => Ok(()),
        },
        ("str", []) => Err(faults::call(CallFaultKind::TooFew(1), 0)),
        ("clamp", [v, ..]) => {
            let orders = |bound: &Value| match ops::binary(Op::CompLess, v, bound) {
                Ok(_) => Ok(true),
                Err(e) if e.is::<faults::Fault>() => Ok(false),
                Err(e) => Err(e),
            };
            for at in [1, 2] {
                if !orders(&args[at])? {
                    return refuse(args, at, v.kind(), "");
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The smallest or the largest of some numbers.
fn extreme(name: &str, items: &[Value]) -> Result<Value> {
    let mut best = items.first().cloned().unwrap_or_default();
    for v in items.iter().skip(1) {
        let (a, b) = if name == "min" {
            (v, &best)
        } else {
            (&best, v)
        };
        if ops::binary(Op::CompLess, a, b)?.truthy() {
            best = v.clone();
        }
    }
    Ok(best)
}

pub fn utility(name: &str, args: Vec<Value>) -> Result<Value> {
    use Value::*;
    check_utility(name, &args)?;
    let float = |i: usize| -> Result<f64> { args.get(i).context("missing argument")?.to_float() };
    let int = |i: usize| -> Result<i64> { args.get(i).context("missing argument")?.to_int() };
    // Functions of one real number.
    let real: Option<fn(f64) -> f64> = 'real: {
        Some(match name {
            "sin" => f64::sine,
            "cos" => f64::cosine,
            "tan" => f64::tangent,
            "sinh" => libm::sinh,
            "cosh" => libm::cosh,
            "tanh" => libm::tanh,
            "asin" => scalars::double::asin,
            "acos" => scalars::double::acos,
            "atan" => libm::arctangent,
            "sqrt" => f64::sqrt,
            "exp" => libm::exponential,
            "log" => libm::logarithm,
            "deg_to_rad" => f64::to_radians,
            "rad_to_deg" => f64::to_degrees,
            "absf" => f64::abs,
            "floorf" => f64::floor,
            "ceilf" => f64::ceil,
            "roundf" => f64::round,
            _ => break 'real None,
        })
    };
    if let (Some(f), [x]) = (real, args.as_slice()) {
        return Ok(Float(f(x.to_float()?)));
    }
    if let Some(v) = random::utility(name, &args)? {
        return Ok(v);
    }
    let numbers = args.iter().map(|v| match v {
        Int(_) | Float(_) => v.to_float().ok(),
        _ => None,
    });
    let numbers: Option<Vec<f64>> = numbers.collect();
    if let Some(v) = numbers.and_then(|v| scalars::real_function(name, &v))
        && !(name == "wrap" && args.iter().all(|v| matches!(v, Int(_))))
    {
        return Ok(Float(v));
    }
    Ok(match (name, args.as_slice()) {
        ("var_to_bytes" | "var_to_bytes_with_objects", [v]) => {
            let bytes = marshalls::encode(v, name == "var_to_bytes_with_objects")?;
            marshalls::from_raw(T::PackedByteArray, &bytes.unwrap_or_default())
        }
        ("bytes_to_var" | "bytes_to_var_with_objects", [v]) => {
            let bytes = bytes(&v.lenient(T::PackedByteArray)?)?;
            let found = marshalls::decode(&bytes, name == "bytes_to_var_with_objects")?;
            found.map(|(v, _)| v).unwrap_or_default()
        }
        ("str_to_var", [s]) => super::reader::str_to_var(&s.lenient(T::String)?.to_text()?)?,
        ("error_string", [code]) => {
            let code = usize::try_from(code.to_int()? as i32).ok();
            text(
                code.and_then(|code| ERRORS.get(code))
                    .unwrap_or(&"(invalid error code)"),
            )
        }
        ("rid_allocate_id", []) => Int(NEXT_RID.with(|next| {
            next.set(next.get() + 1);
            next.get()
        })),
        ("rid_from_int64", [id]) => Value::rid(id.to_int()? as u64),
        ("weakref", [Object(o)]) => Object(o.weakref()),
        ("weakref", [Nil | Empty(T::Object)]) => Object(super::object::Obj::new("WeakRef", None)),
        ("weakref", [_]) => return Err(faults::argument(0, T::Object, &args, "")),
        ("print", args) => {
            print(&(show_all(args, "")? + "\n"));
            Nil
        }
        ("print_rich", args) => {
            let shown = show_all(args, "")?;
            // Godot's test runner gathers the text with its tags.
            let shown = if faults::is_test() {
                shown
            } else {
                strings::ansi(&shown)?
            };
            print(&(shown + "\n"));
            Nil
        }
        ("print_verbose", args) => {
            if settings::flag("debug/settings/stdout/verbose_stdout")? {
                print(&(show_all(args, "")? + "\n"));
            }
            Nil
        }
        ("prints", args) => {
            print(&(show_all(args, " ")? + "\n"));
            Nil
        }
        ("printt", args) => {
            print(&(show_all(args, "\t")? + "\n"));
            Nil
        }
        ("printraw", args) => {
            faults::print(&show_all(args, "")?);
            Nil
        }
        ("printerr", args) => {
            print_error(&(show_all(args, "")? + "\n"));
            Nil
        }
        ("push_error", args) => {
            report(&show_all(args, "")?, "");
            Nil
        }
        ("push_warning", args) => {
            warn(&show_all(args, "")?);
            Nil
        }
        ("str", args) => text(show_all(args, "")?),
        ("len", [v]) => Int(match v {
            Str(s) | Name(s) => s.chars().count(),
            Array(a) | Packed(_, a) => a.items.borrow().len(),
            Dict(d) => d.map.borrow().len(),
            _ => bail!(
                "Value of type '{}' can't provide a length.",
                v.kind().name()
            ),
        } as i64),
        ("range", args) => {
            let (from, to, step) = match args.len() {
                1 => (0, int(0)?, 1),
                2 => (int(0)?, int(1)?, 1),
                3 => (int(0)?, int(1)?, int(2)?),
                _ => bail!("range() takes one to three arguments"),
            };

            let mut items = vec![];
            let mut i = from;
            while if step > 0 { i < to } else { i > to } {
                ensure!(items.len() < 1 << 27, "range too large");
                items.push(Int(i));
                i = i.checked_add(step).context("range overflow")?;
            }
            array(items)
        }
        ("get_stack", []) => array(vec![]),
        ("typeof", [v]) => Int(v.kind() as i64),
        ("type_string", [v]) => {
            let at = v.to_int()? as i32;
            let known = usize::try_from(at)
                .ok()
                .and_then(|at| ALL_VARIANT_TYPES.get(at));
            match known {
                Some((_, name)) => text(name),
                None => refused(
                    text("<invalid type>"),
                    &format!(
                        "Index (int)p_type = {at} is out of bounds ((int)Variant::VARIANT_MAX = {}).",
                        ALL_VARIANT_TYPES.len()
                    ),
                    "Invalid type argument p_to type_string(), use the TYPE_* constants.",
                )?,
            }
        }
        ("type_convert", [v, t]) => {
            let t = t.to_int()? as i32;
            let last = ALL_VARIANT_TYPES.len();
            match usize::try_from(t)
                .ok()
                .and_then(|t| ALL_VARIANT_TYPES.get(t))
            {
                Some((T::Nil, _)) => Nil,
                Some((t, _)) => v.lenient(*t)?,
                None if usize::try_from(t) == Ok(last) => refused(
                    v.clone(),
                    "Invalid type argument p_to type_convert(), use the TYPE_* constants. \
                     Returning the unconverted Variant.",
                    "",
                )?,
                None => v.clone(),
            }
        }
        ("convert", [v, t]) => {
            let (t, _) = ALL_VARIANT_TYPES
                .get(usize::try_from(t.to_int()?)?)
                .context("invalid type")?;
            if v.kind() == *t {
                v.clone()
            } else {
                ops::construct(*t, vec![v.clone()])?
            }
        }
        ("type_exists", [v]) => Bool(engine().class_exists(&v.to_text()?)),
        ("char", [v]) => text(strings::chr(v.to_int()?)),
        ("ord", [v]) => {
            let s = v.to_text()?;
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Int(c as i64),
                _ => bail!("Expected a string of length 1 (a character)."),
            }
        }
        ("Color8", args @ ([_, _, _] | [_, _, _, _])) => {
            let parts = args
                .iter()
                .map(|v| Ok(f64::from(v.to_int()? as f32 / 255.)))
                .collect::<Result<Vec<_>>>()?;
            math(T::Color, parts.into_iter().chain([1.]).take(4))
        }
        ("load", [path]) => vm::load_or_null(&path.to_text()?)?,
        ("is_instance_of", [v, Class(class)]) => match v {
            Object(o) => Bool(
                o.class
                    .as_ref()
                    .is_some_and(|c| c.chain().iter().any(|c| Rc::ptr_eq(c, class))),
            ),
            _ => Bool(false),
        },
        ("is_instance_of", [v, Native(class)]) => match v {
            Object(o) => Bool(o.is_native(class)),
            _ => Bool(false),
        },
        ("is_instance_of", [v, Int(t)]) => Bool(v.kind() as i64 == *t),
        ("is_instance_valid", [v]) => Bool(match v {
            Object(o) => !o.freed.get(),
            Class(_) | Native(_) => true,
            _ => false,
        }),
        ("is_instance_id_valid", [id]) => Bool(extension::by_id(id.to_int()?).is_some()),
        ("instance_from_id", [id]) => {
            extension::by_id(id.to_int()?).map_or(Empty(T::Object), Object)
        }
        ("is_same", [a, b]) => Bool(match (a, b) {
            (Array(a), Array(b)) | (Packed(_, a), Packed(_, b)) => Rc::ptr_eq(a, b),
            (Dict(a), Dict(b)) => Rc::ptr_eq(a, b),
            _ => a.hash_compare(b),
        }),
        ("hash", [v]) => Int(v.hash()?.into()),
        ("var_to_str", [v]) => text(super::writer::var_to_str(v)?),
        ("abs", [v]) => match v {
            Int(i) => Int(i.wrapping_abs()),
            Float(f) => Float(f.abs()),
            Math(t, c) => math(*t, c.iter().map(|c| c.abs())),
            _ => bail!("abs() needs a number or a vector"),
        },
        ("sign", [v]) => match v {
            Int(i) => Int(i.signum()),
            Float(f) => Float(scalars::double::sign(*f)),
            Math(t, c) => math(*t, c.iter().map(|c| scalars::double::sign(*c))),
            _ => bail!("sign() needs a number or a vector"),
        },
        ("floor" | "ceil" | "round", [v]) => {
            let f = match name {
                "floor" => f64::floor,
                "ceil" => f64::ceil,
                _ => f64::round,
            };
            match v {
                Int(i) => Int(*i),
                Float(x) => Float(f(*x)),
                Math(t, c) => math(*t, c.iter().map(|c| f(*c))),
                _ => bail!("{name}() needs a number or a vector"),
            }
        }
        ("absi", [_]) => Int(int(0)?.wrapping_abs()),
        ("signi", [_]) => Int(int(0)?.signum()),
        ("floori", [_]) => Int(scalars::to_i64(float(0)?.floor())),
        ("ceili", [_]) => Int(scalars::to_i64(float(0)?.ceil())),
        ("roundi", [_]) => Int(scalars::to_i64(float(0)?.round())),
        ("min" | "max", items) => extreme(name, items)?,
        ("mini", [_, _]) => Int(int(0)?.min(int(1)?)),
        ("maxi", [_, _]) => Int(int(0)?.max(int(1)?)),
        ("clamp", [v, low, high]) => {
            let below = ops::binary(Op::CompLess, v, low)?.truthy();
            let v = if below { low } else { v };
            let above = ops::binary(Op::CompGreater, v, high)?.truthy();
            if above { high.clone() } else { v.clone() }
        }
        ("clampi", [_, _, _]) => Int(int(0)?.min(int(2)?).max(int(1)?)),
        ("pow", [_, _]) => Float(float(0)?.power(float(1)?)),
        ("atan2", [_, _]) => Float(float(0)?.arctangent2(float(1)?)),
        ("fmod", [_, _]) => Float(float(0)? % float(1)?),
        ("posmod", [_, _]) => {
            let (x, y) = (int(0)?, int(1)?);
            if y == 0 {
                return refused(
                    Int(0),
                    "Condition \"p_y == 0\" is true. Returning: 0",
                    "Division by zero in posmod is undefined. Returning 0 as fallback.",
                );
            }
            let m = x.wrapping_rem(y);
            Int(if (m < 0 && y > 0) || (m > 0 && y < 0) {
                m + y
            } else {
                m
            })
        }
        ("wrap", [Int(n), Int(low), Int(high)]) => {
            let [n, low, high] = [*n, *low, *high].map(|n| i64::from(n as i32));
            Int(scalars::wrapi(n, low, high))
        }
        ("wrapi", [_, _, _]) => Int(scalars::wrapi(int(0)?, int(1)?, int(2)?)),
        ("snapped", [Int(_) | Float(_), Int(_)]) | ("snappedi", [_, _]) => {
            Int(scalars::to_i64(scalars::snapped(float(0)?, int(1)? as f64)))
        }
        ("snapped", [Int(_) | Float(_), _]) => Float(scalars::snapped(float(0)?, float(1)?)),
        ("snapped", [v @ Math(..), step]) => maths(v, name, std::slice::from_ref(step))?,
        ("nearest_po2", [_]) => Int(scalars::nearest_po2(int(0)?)),
        ("step_decimals", [_]) => Int(scalars::step_decimals(float(0)?)),
        ("lerp" | "lerpf", [Int(_) | Float(_), Int(_) | Float(_), _]) => {
            let (a, b) = (float(0)?, float(1)?);
            Float(a + (b - a) * float(2)?)
        }
        ("lerp", [v @ Math(t, _), to, weight]) => {
            let name = match t {
                T::Quaternion | T::Basis => "slerp",
                T::Transform2D | T::Transform3D => "interpolate_with",
                _ => "lerp",
            };
            maths(v, name, &[to.clone(), weight.clone()])?
        }
        ("inverse_lerp", [_, _, _]) => {
            let a = float(0)?;
            Float((float(2)? - a) / (float(1)? - a))
        }
        ("remap", [_, _, _, _, _]) => {
            let (from, to) = (float(1)?, float(3)?);
            let weight = (float(0)? - from) / (float(2)? - from);
            Float(to + (float(4)? - to) * weight)
        }
        ("is_equal_approx", [_, _]) => Bool(scalars::double::is_equal_approx(float(0)?, float(1)?)),
        ("is_zero_approx", [_]) => Bool(scalars::double::is_zero_approx(float(0)?)),
        ("is_nan", [_]) => Bool(float(0)?.is_nan()),
        ("is_inf", [_]) => Bool(float(0)?.is_infinite()),
        ("is_finite", [_]) => Bool(float(0)?.is_finite()),
        _ => bail!("{name}() with {} arguments is unsupported", args.len()),
    })
}

/// What `error_string` gives for each error.
const ERRORS: [&str; 49] = [
    "OK",
    "Failed",
    "Unavailable",
    "Unconfigured",
    "Unauthorized",
    "Parameter out of range",
    "Out of memory",
    "File not found",
    "File: Bad drive",
    "File: Bad path",
    "File: Permission denied",
    "File already in use",
    "Can't open file",
    "Can't write file",
    "Can't read file",
    "File unrecognized",
    "File corrupt",
    "Missing dependencies for file",
    "End of file",
    "Can't open",
    "Can't create",
    "Query failed",
    "Already in use",
    "Locked",
    "Timeout",
    "Can't connect",
    "Can't resolve",
    "Connection error",
    "Can't acquire resource",
    "Can't fork",
    "Invalid data",
    "Invalid parameter",
    "Already exists",
    "Does not exist",
    "Can't read database",
    "Can't write database",
    "Compilation failed",
    "Method not found",
    "Link failed",
    "Script failed",
    "Cyclic link detected",
    "Invalid declaration",
    "Duplicate symbol",
    "Parse error",
    "Busy",
    "Skip",
    "Help",
    "Bug",
    "Printer on fire",
];

thread_local! {
    /// The last identifier that a RID got.
    static NEXT_RID: std::cell::Cell<i64> = const { std::cell::Cell::new(1) };
    /// The favorite and the recent folders of every FileDialog.
    static FOLDERS: [std::cell::RefCell<Vec<Value>>; 2] = Default::default();
}

pub fn static_method(class: &str, name: &str, args: Vec<Value>) -> Result<Value> {
    if let Some(known) = engine()
        .builtins
        .get(class)
        .and_then(|b| b.methods.get(name))
    {
        let args = typed(known, &args)?;
        let found = match class {
            "Color" => colors::static_method(name, Args(&args))?,
            "String" => strings::static_method(name, &args)?,
            _ => spatial::static_method(class, name, Args(&args))?,
        };
        if let Some(found) = found {
            return Ok(found);
        }
    }
    let found = match class {
        "FileAccess" => files::call(name, &args)?,
        "DirAccess" => folders::call(name, &args)?,
        _ => None,
    };
    if let Some(found) = found {
        return Ok(found);
    }
    match (class, name, args.as_slice()) {
        ("Callable", "create", [receiver, name]) => callables::create(receiver, name.to_text()?),
        ("JSON", "stringify", [v]) => json(v).map(text),
        ("JSON", "parse_string", [v]) => json_parse(&v.to_text()?),
        ("OS", "get_cmdline_user_args", []) => {
            array(system::user_args().iter().map(text).collect()).cast(T::PackedStringArray)
        }
        ("OS", "get_name", []) => Ok(text(match std::env::consts::OS {
            "windows" => "Windows",
            "linux" => "Linux",
            "macos" => "macOS",
            other => bail!("the name of {other} is unsupported"),
        })),
        ("OS", "get_user_data_dir", []) => {
            let folder = system::globalize("user://")?;
            Ok(text(folder.strip_suffix('/').unwrap_or(&folder)))
        }
        ("OS", "has_feature", [tag]) => Ok(Value::Bool(settings::has_feature(&tag.to_text()?))),
        ("OS", "get_keycode_string", [code]) => Ok(text(keys::show(code.to_int()?))),
        ("OS", "find_keycode_from_string", [name]) => Ok(Value::Int(keys::find(&name.to_text()?))),
        ("OS", "is_keycode_unicode", [code]) => Ok(Value::Bool(keys::has_unicode(code.to_int()?))),
        ("ClassDB", ..) => classdb::call(name, &args),
        ("ResourceLoader", "load", [path, rest @ ..]) if rest.len() <= 2 => {
            let hint = rest.first().map_or(Ok("".into()), Value::to_text)?;
            let mode = rest.get(1).map_or(Ok(1), Value::to_int)?;
            vm::load_resource(&path.to_text()?, &hint, saver::mode(mode)?)
        }
        ("ResourceSaver", "save", [resource, rest @ ..]) if rest.len() <= 2 => {
            let path = rest.first().map_or(Ok("".into()), Value::to_text)?;
            let flags = rest.get(1).map_or(Ok(0), Value::to_int)?;
            saver::save(resource, &path, flags).map(Value::Int)
        }
        ("ResourceSaver", "get_recognized_extensions", [resource]) => {
            let found = saver::recognized(resource)?;
            array(found.into_iter().map(text).collect()).cast(T::PackedStringArray)
        }
        ("Resource", "generate_scene_unique_id", []) => Ok(text(super::cache::new_id())),
        ("ResourceLoader", "exists", [path]) => {
            vm::resource_exists(&path.to_text()?).map(Value::Bool)
        }
        ("Time", "get_ticks_msec", []) => Ok(Value::Int(system::ticks_usec() / 1000)),
        ("Time", "get_ticks_usec", []) => Ok(Value::Int(system::ticks_usec())),
        ("FileDialog", "set_favorite_list" | "set_recent_list", [paths]) => {
            let paths = paths.items().context("expected paths")?;
            let folder = |path: &Value| -> Result<Value> {
                let path = path.to_text()?;
                Ok(text(format!(
                    "{}/",
                    path.strip_suffix('/').unwrap_or(&path)
                )))
            };
            let paths = paths.iter().map(folder).collect::<Result<Vec<_>>>()?;
            FOLDERS.with(|lists| lists[usize::from(name == "set_recent_list")].replace(paths));
            Ok(Value::Nil)
        }
        ("FileDialog", "get_favorite_list" | "get_recent_list", []) => {
            let list = usize::from(name == "get_recent_list");
            array(FOLDERS.with(|lists| lists[list].borrow().clone())).cast(T::PackedStringArray)
        }
        (_, "print_orphan_nodes", []) if vm::inherits(class, "Node") => {
            // A script can lose a node and leave it in memory: what it was is then unknown.
            ensure!(
                super::tree::orphans() == 0,
                "Node.print_orphan_nodes() is unsupported when there are some"
            );
            Ok(Value::Nil)
        }
        _ => bail!("{class}.{name}() is unsupported"),
    }
}

/// `JSON.stringify` without indentation. Keys are sorted, as by default.
fn json(v: &Value) -> Result<String> {
    Ok(match v {
        Value::Nil => "null".into(),
        Value::Bool(_) | Value::Int(_) => v.show()?,
        Value::Float(f) if f.is_finite() => v.show()?,
        Value::Array(a) | Value::Packed(_, a) => {
            let parts: Vec<_> = a.items.borrow().iter().map(json).collect::<Result<_>>()?;
            format!("[{}]", parts.join(","))
        }
        Value::Dict(d) => {
            let mut pairs: Vec<_> = d.map.borrow().values().cloned().collect();
            sorting::sort(&mut pairs, |(a, _), (b, _)| ops::order(a, b))?;
            let parts: Vec<_> = pairs
                .iter()
                .map(|(k, v)| Ok(format!("{}:{}", json(&text(k.show()?))?, json(v)?)))
                .collect::<Result<_>>()?;
            format!("{{{}}}", parts.join(","))
        }
        Value::Str(s) | Value::Name(s) => format!("\"{}\"", escape(s).replace("\\'", "'")),
        _ => bail!("JSON of {} is unsupported", v.kind().name()),
    })
}

/// `JSON.parse_string`. Every number is a float.
fn json_parse(s: &str) -> Result<Value> {
    fn blank(s: &mut &str) {
        *s = s.trim_start_matches(|c: char| c <= ' ');
    }
    fn string(s: &mut &str) -> Result<String> {
        let mut out = String::new();
        let mut chars = s.char_indices();
        while let Some((at, c)) = chars.next() {
            let c = match c {
                '"' => {
                    *s = &s[at + 1..];
                    return Ok(out);
                }
                '\\' => match chars.next().context("unterminated string")?.1 {
                    'b' => '\x08',
                    't' => '\t',
                    'n' => '\n',
                    'f' => '\x0c',
                    'r' => '\r',
                    c @ ('"' | '\\' | '/') => c,
                    c => bail!("the escape \\{c} is unsupported"),
                },
                c => c,
            };
            out.push(c);
        }
        bail!("unterminated string")
    }
    fn value(s: &mut &str, depth: usize) -> Result<Value> {
        ensure!(depth < 512, "JSON structure is too deep.");
        blank(s);
        for (word, v) in [
            ("null", Value::Nil),
            ("true", Value::Bool(true)),
            ("false", Value::Bool(false)),
        ] {
            if let Some(rest) = s.strip_prefix(word) {
                *s = rest;
                return Ok(v);
            }
        }
        if let Some(rest) = s.strip_prefix('"') {
            *s = rest;
            return string(s).map(text);
        }
        if let Some(rest) = s.strip_prefix('[') {
            *s = rest;
            let mut items = vec![];
            loop {
                blank(s);
                if let Some(rest) = s.strip_prefix(']') {
                    *s = rest;
                    return Ok(array(items));
                }
                if !items.is_empty() {
                    *s = s.strip_prefix(',').context("expected ','")?;
                }
                items.push(value(s, depth + 1)?);
            }
        }
        if let Some(rest) = s.strip_prefix('{') {
            *s = rest;
            let dict = Dict::default();
            loop {
                blank(s);
                if let Some(rest) = s.strip_prefix('}') {
                    *s = rest;
                    return Ok(Value::Dict(dict.into()));
                }
                if !dict.map.borrow().is_empty() {
                    *s = s.strip_prefix(',').context("expected ','")?;
                    blank(s);
                }
                *s = s.strip_prefix('"').context("expected a key")?;
                let key = string(s)?;
                blank(s);
                *s = s.strip_prefix(':').context("expected ':'")?;
                dict.set(text(key), value(s, depth + 1)?)?;
            }
        }
        let end = s
            .find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E'))
            .unwrap_or(s.len());
        let number = s[..end].parse().context("unexpected character")?;
        *s = &s[end..];
        Ok(Value::Float(number))
    }
    let mut rest = s;
    let parsed = value(&mut rest, 0)?;
    blank(&mut rest);
    ensure!(rest.is_empty(), "JSON ends before the text does");
    Ok(parsed)
}

pub fn method(v: &Value, name: &str, args: Vec<Value>) -> Result<Value> {
    if matches!(v, Value::Empty(T::Object)) {
        return Err(faults::call(CallFaultKind::NoInstance, args.len()));
    }
    let known = engine()
        .builtins
        .get(v.kind().name())
        .and_then(|b| b.methods.get(name));
    let Some(known) = known else {
        return Err(faults::call(CallFaultKind::NoMethod, args.len()));
    };
    typing::bound(known, &args, |args| match v {
        Value::Math(..) => maths(v, name, &typed(known, args)?),
        Value::Packed(t, _) => {
            let mut given = typed(known, args)?;
            // Where the element is. Godot makes a small integer of a float at once.
            let at = usize::from(matches!(name, "set" | "insert"));
            if let (Some(Value::Float(f)), T::PackedByteArray | T::PackedInt32Array) =
                (args.get(at), t)
                && matches!(
                    name,
                    "append"
                        | "bsearch"
                        | "count"
                        | "erase"
                        | "fill"
                        | "find"
                        | "has"
                        | "insert"
                        | "push_back"
                        | "rfind"
                        | "set"
                )
            {
                given[at] = Value::Int(scalars::to_i32(*f).into());
            }
            run_method(v, name, given)
        }
        _ => run_method(v, name, typed(known, args)?),
    })
}
/// Arguments in the types a method declares.
fn typed(method: &Method, args: &[Value]) -> Result<Vec<Value>> {
    let types = method.args.iter().map(|ty| T::from_name(ty));
    let types = types.chain(std::iter::repeat(None));
    args.iter()
        .zip(types)
        .map(|(v, t)| match t {
            Some(t) if t != T::Nil => v.clone().cast(t),
            _ => Ok(v.clone()),
        })
        .collect()
}
/// The methods of vectors, colors and transforms.
fn maths(v: &Value, name: &str, args: &[Value]) -> Result<Value> {
    let found = match v.kind() {
        T::Color => colors::method(v, name, Args(args))?,
        _ => match vectors::method(v, name, Args(args))? {
            None => spatial::method(v, name, Args(args))?,
            found => found,
        },
    };
    found.with_context(|| format!("{}.{name}() is unsupported", v.kind().name()))
}
/// The names of a path are those before the first ":", and its subnames those after.
pub fn path_parts(path: &str) -> (Vec<String>, Vec<String>) {
    let (names, subnames) = path.split_once(':').unwrap_or((path, ""));
    let parts = |text: &str, end: char| -> Vec<String> {
        let all = text.split(end).filter(|s| !s.is_empty());
        all.map(Into::into).collect()
    };
    (parts(names, '/'), parts(subnames, ':'))
}
pub fn join_path(names: &[String], subnames: &[String], is_absolute: bool) -> Value {
    let mut out = String::from(if is_absolute { "/" } else { "" });
    out += &names.join("/");
    for subname in subnames {
        out = out + ":" + subname;
    }
    Value::Path(out.into())
}
/// `NodePath`.
fn node_path(path: &Rc<str>, method: &str, args: &[Value]) -> Result<Option<Value>> {
    let (names, subnames) = path_parts(path);
    let is_absolute = path.starts_with('/');
    let name = |s: &str| Value::Name(s.into());
    let at = |all: &[String], index: &Value, field: &str| {
        let index = index.to_int()?;
        let found = usize::try_from(index).ok().and_then(|i| all.get(i));
        if found.is_none() {
            let why = match path.is_empty() {
                true => "Parameter \"data\" is null.".into(),
                false => format!(
                    "Index p_idx = {index} is out of bounds (data->{field}.size() = {}).",
                    all.len()
                ),
            };
            report(&why, "");
        }
        Ok::<_, anyhow::Error>(name(found.map_or("", |s| s)))
    };
    Ok(Some(match (method, args) {
        ("is_empty", []) => Value::Bool(path.is_empty()),
        ("hash", []) => Value::Int(Value::Path(path.clone()).hash()?.into()),
        ("is_absolute", []) => Value::Bool(is_absolute),
        ("get_name_count", []) => Value::Int(names.len() as i64),
        ("get_subname_count", []) => Value::Int(subnames.len() as i64),
        ("get_name", [index]) => at(&names, index, "path")?,
        ("get_subname", [index]) => at(&subnames, index, "subpath")?,
        ("get_concatenated_names" | "get_concatenated_subnames", []) if path.is_empty() => {
            report("Parameter \"data\" is null.", "");
            name("")
        }
        ("get_concatenated_names", []) => name(&names.join("/")),
        ("get_concatenated_subnames", []) => name(&subnames.join(":")),
        ("get_as_property_path", []) => match names.is_empty() {
            true => Value::Path(path.clone()),
            false => Value::Path(
                format!(
                    ":{}{}",
                    names.join("/"),
                    subnames.iter().fold(String::new(), |all, s| all + ":" + s)
                )
                .into(),
            ),
        },
        ("slice", [begin, rest @ ..]) => {
            let count = (names.len() + subnames.len()) as i64;
            let place = |v: &Value| -> Result<usize> {
                let at = v.to_int()?.clamp(-count, count);
                Ok(if at < 0 { at + count } else { at } as usize)
            };
            let begin = place(begin)?;
            let end = rest.first().map_or(Ok(count as usize), place)?;
            let within = |all: &[String], from: usize| {
                let cut = |i: usize| i.saturating_sub(from).min(all.len());
                if cut(begin) > cut(end) {
                    report("Condition \"begin > end\" is true. Returning: result", "");
                    return vec![];
                }
                all[cut(begin)..cut(end)].to_vec()
            };
            let (first, last) = (within(&names, 0), within(&subnames, names.len()));
            join_path(&first, &last, is_absolute && begin == 0)
        }
        _ => return Ok(None),
    }))
}
fn run_method(v: &Value, name: &str, args: Vec<Value>) -> Result<Value> {
    let found = match v.kind() {
        T::String | T::StringName => strings::method(&v.to_text()?, name, &args)?,
        T::NodePath => node_path(&v.to_text()?, name, &args)?,
        T::Array => lists::array_method(v, name, &args)?,
        T::Dictionary => dictionaries::method(v, name, &args)?,
        T::Callable => callables::method(v, name, &args)?,
        T::Signal => callables::signal_method(v, name, &args)?,
        T::Rid if name == "is_valid" => Some(Value::Bool(matches!(v, Value::Rid(_)))),
        T::Rid if name == "get_id" => Some(Value::Int(ops::id_of(v) as i64)),
        _ => match lists::packed(v, name, &args)? {
            None => super::bytes::method(v, name, &args)?,
            found => found,
        },
    };
    found.with_context(|| format!("{}.{name}() is unsupported", v.kind().name()))
}

/// What a typed container tells of its elements.
pub fn element_type(ty: Option<&DataType>, what: &str) -> Result<Value> {
    let kind = ty.map_or(TypeKind::Variant, |ty| ty.kind);
    let script = matches!(kind, TypeKind::Class | TypeKind::Script);
    Ok(match (what, ty) {
        ("builtin", Some(ty)) => Value::Int(match kind {
            TypeKind::Variant => 0,
            TypeKind::Builtin => ty.builtin_type as i64,
            TypeKind::Enum => T::Int as i64,
            _ => T::Object as i64,
        }),
        ("builtin", None) => Value::Int(0),
        ("class_name", Some(ty)) if script => Value::Name(vm::native_of(ty)?),
        ("class_name", Some(ty)) if kind == TypeKind::Native => {
            Value::Name(ty.native_type.as_str().into())
        }
        ("class_name", _) => Value::Name("".into()),
        (_, Some(ty)) if script => Value::Class(vm::class_of(ty)?),
        _ => Value::Empty(T::Object),
    })
}

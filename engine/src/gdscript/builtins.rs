//! Global functions, and the methods of the built-in types.
use super::{
    classdb,
    extension::{self, engine},
    faults::{self, CallFaultKind, print, print_error, refused, report, warn},
    input, keys, ops, random, saver, settings, system, typing,
    value::{Arr, Callable, Dict, Value, array, escape, math, num, packed_ints, text},
    vm,
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::{
    ast::BinaryOp as Op,
    types::{ALL_VARIANT_TYPES, DataType, TypeKind, VariantType as T},
};
use std::rc::Rc;

const EPSILON: f64 = 0.00001;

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

fn approx(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() < (EPSILON * a.abs()).max(EPSILON)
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
    let wrap = |n: i64, low: i64, high: i64| {
        if high == low {
            low
        } else {
            low + (n - low).rem_euclid(high - low)
        }
    };
    let wrapf = |n: f64, low: f64, high: f64| {
        let range = high - low;
        if range.abs() < EPSILON {
            low
        } else {
            n - range * ((n - low) / range).floor()
        }
    };
    let snap = |n: f64, step: f64| {
        if step == 0. {
            n
        } else {
            (n / step + 0.5).floor() * step
        }
    };
    // Functions of one real number.
    let real: Option<fn(f64) -> f64> = 'real: {
        Some(match name {
            "sin" => f64::sin,
            "cos" => f64::cos,
            "tan" => f64::tan,
            "sinh" => f64::sinh,
            "cosh" => f64::cosh,
            "tanh" => f64::tanh,
            "asin" => |x: f64| x.clamp(-1., 1.).asin(),
            "acos" => |x: f64| x.clamp(-1., 1.).acos(),
            "atan" => f64::atan,
            "sqrt" => f64::sqrt,
            "exp" => f64::exp,
            "log" => f64::ln,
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
    Ok(match (name, args.as_slice()) {
        ("var_to_bytes", [Int(n)]) => {
            let mut bytes = vec![];
            if let Ok(small) = i32::try_from(*n) {
                bytes.extend(2u32.to_le_bytes());
                bytes.extend(small.to_le_bytes());
            } else {
                bytes.extend(0x10002u32.to_le_bytes());
                bytes.extend(n.to_le_bytes());
            }
            packed_ints(T::PackedByteArray, bytes.into_iter().map(i64::from))
        }
        ("bytes_to_var", [Packed(T::PackedByteArray, _)]) => match bytes(&args[0])?.as_slice() {
            [2, 0, 0, 0, tail @ ..] => Int(i32::from_le_bytes(tail.try_into()?).into()),
            [2, 0, 1, 0, tail @ ..] => Int(i64::from_le_bytes(tail.try_into()?)),
            _ => bail!("only integers can be decoded"),
        },
        ("weakref", [Object(o)]) => Object(o.weakref()),
        ("print", args) => {
            print(&(show_all(args, "")? + "\n"));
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
            let (_, name) = ALL_VARIANT_TYPES
                .get(usize::try_from(v.to_int()?)?)
                .context("invalid type")?;
            text(name)
        }
        ("type_convert" | "convert", [v, t]) => {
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
        ("char", [v]) => text(
            char::from_u32(v.to_int()?.try_into()?)
                .context("invalid character")?
                .to_string(),
        ),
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
            _ => a.kind() == b.kind() && a.same(b),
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
            Float(f) => Float(if *f == 0. { 0. } else { f.signum() }),
            Math(t, c) => math(*t, c.iter().map(|c| if *c == 0. { 0. } else { c.signum() })),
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
        ("signf", [_]) => {
            let f = float(0)?;
            Float(if f == 0. { 0. } else { f.signum() })
        }
        ("floori", [_]) => Int(float(0)?.floor() as i64),
        ("ceili", [_]) => Int(float(0)?.ceil() as i64),
        ("roundi", [_]) => Int(float(0)?.round() as i64),
        ("min" | "max", items) => extreme(name, items)?,
        ("mini", [_, _]) => Int(int(0)?.min(int(1)?)),
        ("maxi", [_, _]) => Int(int(0)?.max(int(1)?)),
        ("minf", [_, _]) => Float(float(0)?.min(float(1)?)),
        ("maxf", [_, _]) => Float(float(0)?.max(float(1)?)),
        ("clamp", [v, low, high]) => {
            if ops::binary(Op::CompLess, v, low)?.truthy() {
                low.clone()
            } else if ops::binary(Op::CompGreater, v, high)?.truthy() {
                high.clone()
            } else {
                v.clone()
            }
        }
        ("clampi", [_, _, _]) => Int(int(0)?.min(int(2)?).max(int(1)?)),
        ("clampf", [_, _, _]) => Float(float(0)?.min(float(2)?).max(float(1)?)),
        ("pow", [_, _]) => Float(float(0)?.powf(float(1)?)),
        ("atan2", [_, _]) => Float(float(0)?.atan2(float(1)?)),
        ("fmod", [_, _]) => Float(float(0)? % float(1)?),
        ("fposmod", [_, _]) => {
            let (x, y) = (float(0)?, float(1)?);
            let m = x % y;
            Float(
                if (m < 0. && y > 0.) || (m > 0. && y < 0.) {
                    m + y
                } else {
                    m
                } + 0.,
            )
        }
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
        ("wrap", [Int(n), Int(low), Int(high)]) | ("wrapi", [Int(n), Int(low), Int(high)]) => {
            Int(wrap(*n, *low, *high))
        }
        ("wrap" | "wrapf", [_, _, _]) => Float(wrapf(float(0)?, float(1)?, float(2)?)),
        ("snapped", [Int(_), Int(_)]) | ("snappedi", [_, _]) => {
            Int(snap(float(0)?, float(1)?) as i64)
        }
        ("snapped" | "snappedf", [Int(_) | Float(_), _]) => Float(snap(float(0)?, float(1)?)),
        ("lerp" | "lerpf", [Int(_) | Float(_), Int(_) | Float(_), _]) => {
            let (a, b) = (float(0)?, float(1)?);
            Float(a + (b - a) * float(2)?)
        }
        ("lerp", [v @ Math(..), to, weight]) => {
            method(v, "lerp", vec![to.clone(), weight.clone()])?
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
        ("move_toward", [_, _, _]) => {
            let (from, to, by) = (float(0)?, float(1)?, float(2)?);
            Float(if (to - from).abs() <= by {
                to
            } else {
                from + (to - from).signum() * by
            })
        }
        ("smoothstep", [_, _, _]) => {
            let (from, to, x) = (float(0)?, float(1)?, float(2)?);
            let s = if approx(from, to) {
                f64::from(u8::from(x > from))
            } else {
                ((x - from) / (to - from)).clamp(0., 1.)
            };
            Float(s * s * (3. - 2. * s))
        }
        ("is_equal_approx", [_, _]) => Bool(approx(float(0)?, float(1)?)),
        ("is_zero_approx", [_]) => Bool(float(0)?.abs() < EPSILON),
        ("is_nan", [_]) => Bool(float(0)?.is_nan()),
        ("is_inf", [_]) => Bool(float(0)?.is_infinite()),
        ("is_finite", [_]) => Bool(float(0)?.is_finite()),
        _ => bail!("{name}() with {} arguments is unsupported", args.len()),
    })
}

thread_local! {
    /// The favorite and the recent folders of every FileDialog.
    static FOLDERS: [std::cell::RefCell<Vec<Value>>; 2] = Default::default();
}

pub fn static_method(class: &str, name: &str, args: Vec<Value>) -> Result<Value> {
    match (class, name, args.as_slice()) {
        ("Vector2", "from_angle", [angle]) => {
            let (sin, cos) = angle.to_float()?.sin_cos();
            Ok(math(T::Vector2, [cos, sin]))
        }
        ("Basis", "from_euler", [Value::Math(T::Vector3, v)]) if v.iter().all(|c| *c == 0.) => {
            Ok(ops::default(T::Basis))
        }
        ("Color", "from_rgba8", _) => utility("Color8", args),
        ("String", "chr", _) => utility("char", args),
        ("Callable", "create", [receiver, name]) => Ok(Value::Callable(Rc::new(Callable::Method(
            receiver.clone(),
            name.to_text()?,
        )))),
        ("JSON", "stringify", [v]) => json(v).map(text),
        ("JSON", "parse_string", [v]) => json_parse(&v.to_text()?),
        ("Color", "html_is_valid", [v]) => {
            let s = v.to_text()?;
            let digits = s.strip_prefix('#').unwrap_or(&s);
            Ok(Value::Bool(
                matches!(digits.len(), 3 | 4 | 6 | 8)
                    && digits.chars().all(|c| c.is_ascii_hexdigit()),
            ))
        }
        ("FileAccess", "open", [path, mode]) => system::open_file(&path.to_text()?, mode.to_int()?),
        ("OS", "get_cmdline_user_args", []) => {
            array(system::user_args().iter().map(text).collect()).cast(T::PackedStringArray)
        }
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
        ("FileAccess", "file_exists", [path]) => {
            system::file_exists(&path.to_text()?).map(Value::Bool)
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
            ops::sort(&mut pairs, |(a, _), (b, _)| ops::order(a, b))?;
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

/// `String.to_int`: the digits before the first dot, whatever is between.
pub fn to_int(s: &str) -> i64 {
    let mut n = 0i64;
    let mut sign = 1;
    for c in s.split('.').next().unwrap_or_default().chars() {
        match c {
            '0'..='9' => n = n.saturating_mul(10).saturating_add(c as i64 - '0' as i64),
            '-' if n == 0 => sign = -sign,
            _ => {}
        }
    }
    n * sign
}

/// `String.to_float`: the longest prefix that is a number.
pub fn to_float(s: &str) -> f64 {
    let s = s.trim_start();
    (0..=s.len())
        .rev()
        .filter(|i| s.is_char_boundary(*i))
        .find_map(|i| s[..i].parse::<f64>().ok().filter(|f| f.is_finite()))
        .unwrap_or(0.)
}

/// `String.match`, with `*` and `?`.
pub fn matches_glob(s: &str, pattern: &str) -> bool {
    let (s, pattern): (Vec<_>, Vec<_>) = (s.chars().collect(), pattern.chars().collect());
    fn matches(s: &[char], pattern: &[char]) -> bool {
        match (pattern, s) {
            ([], rest) => rest.is_empty(),
            (['*', after @ ..], _) => (0..=s.len()).any(|i| matches(&s[i..], after)),
            ([p, after @ ..], [c, rest @ ..]) => (*p == '?' || p == c) && matches(rest, after),
            _ => false,
        }
    }
    matches(&s, &pattern)
}

pub fn duplicate(v: &Value, deep: bool) -> Result<Value> {
    let inner = |v: &Value| -> Result<Value> {
        match v {
            Value::Array(_) | Value::Dict(_) if deep => duplicate(v, true),
            Value::Packed(..) if deep => duplicate(v, true),
            _ => Ok(v.clone()),
        }
    };
    Ok(match v {
        Value::Array(a) | Value::Packed(_, a) => {
            let items = a
                .items
                .borrow()
                .iter()
                .map(inner)
                .collect::<Result<Vec<_>>>()?;
            let copy = Rc::new(Arr {
                items: items.into(),
                ty: a.ty.clone(),
                ..Default::default()
            });
            match v {
                Value::Packed(t, _) => Value::Packed(*t, copy),
                _ => Value::Array(copy),
            }
        }
        Value::Dict(d) => {
            let copy = Dict {
                ty: d.ty.clone(),
                ..Default::default()
            };
            for (k, v) in d.map.borrow().values() {
                copy.set(k.clone(), inner(v)?)?;
            }
            Value::Dict(copy.into())
        }
        _ => v.clone(),
    })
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
    typing::bound(known, &args, |args| run_method(v, name, args.to_vec()))
}
/// The names of a path are those before the first ":", and its subnames those after.
fn node_path(path: &Rc<str>, method: &str, args: &[Value]) -> Result<Option<Value>> {
    let (names, subnames) = path.split_once(':').unwrap_or((path, ""));
    let parts = |text: &str, end: char| -> Vec<String> {
        let all = text.split(end).filter(|s| !s.is_empty());
        all.map(Into::into).collect()
    };
    let (names, subnames) = (parts(names, '/'), parts(subnames, ':'));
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
    let joined = |names: &[String], subnames: &[String], is_absolute: bool| {
        let mut out = String::from(if is_absolute { "/" } else { "" });
        out += &names.join("/");
        for subname in subnames {
            out = out + ":" + subname;
        }
        Value::Path(out.into())
    };
    Ok(Some(match (method, args) {
        ("is_empty", []) => Value::Bool(path.is_empty()),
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
            if begin > end {
                return Ok(None);
            }
            let within = |all: &[String], from: usize| {
                let cut = |i: usize| i.saturating_sub(from).min(all.len());
                all[cut(begin)..cut(end)].to_vec()
            };
            let (first, last) = (within(&names, 0), within(&subnames, names.len()));
            joined(&first, &last, is_absolute && begin == 0)
        }
        _ => return Ok(None),
    }))
}
fn run_method(v: &Value, name: &str, args: Vec<Value>) -> Result<Value> {
    let found = match v {
        Value::Str(s) | Value::Name(s) => string(s, name, &args)?,
        Value::Path(path) => node_path(path, name, &args)?,
        Value::Array(a) | Value::Packed(_, a) => list(v, a, name, &args)?,
        Value::Dict(d) => dictionary(v, d, name, &args)?,
        Value::Callable(c) => callable(v, c, name, &args)?,
        Value::Signal(o, signal) => match (name, args.as_slice()) {
            ("connect", [c]) => Some(o.connect(signal, c.clone(), 0)?),
            ("connect", [c, flags]) => Some(o.connect(signal, c.clone(), flags.to_int()?)?),
            ("disconnect", [c]) => {
                o.disconnect(signal, c)?;
                Some(Value::Nil)
            }
            ("emit", args) => {
                o.emit(signal, args.to_vec())?;
                Some(Value::Nil)
            }
            ("is_connected", [c]) => Some(Value::Bool(o.is_connected(signal, c))),
            ("has_connections", []) => Some(Value::Bool(o.has_connections(signal))),
            ("get_name", []) => Some(Value::Name(signal.clone())),
            ("get_object", []) => Some(Value::Object(o.clone())),
            ("is_null", []) => Some(Value::Bool(false)),
            _ => None,
        },
        Value::Empty(_) => match (name, args.as_slice()) {
            ("is_valid", []) => Some(Value::Bool(false)),
            ("is_null", []) => Some(Value::Bool(true)),
            ("is_standard" | "is_custom", []) => Some(Value::Bool(false)),
            ("call", args) if v.kind() == T::Callable => Some(vm::call_value(v, args.to_vec())?),
            ("callv", [_]) if v.kind() == T::Callable => Some(Value::Nil),
            _ => None,
        },
        Value::Math(t, c) => vector(*t, c, name, &args)?,
        _ => None,
    };
    found.with_context(|| {
        format!(
            "{}.{name}() with {} arguments is unsupported",
            v.kind().name(),
            args.len()
        )
    })
}

fn vector(t: T, c: &[f64], name: &str, args: &[Value]) -> Result<Option<Value>> {
    if let (T::Rect2 | T::Rect2i, "has_point", [_]) = (t, name, args) {
        let point = match t {
            T::Rect2 => T::Vector2,
            _ => T::Vector2i,
        };
        let Value::Math(_, p) = args[0].clone().cast(point)? else {
            bail!("expected a {}", point.name())
        };
        let inside = |i: usize| p[i] >= c[i] && p[i] < f64::from((c[i] + c[i + 2]) as f32);
        return Ok(Some(Value::Bool(inside(0) && inside(1))));
    }
    if !matches!(
        t,
        T::Vector2 | T::Vector2i | T::Vector3 | T::Vector3i | T::Vector4 | T::Vector4i | T::Color
    ) {
        return Ok(None);
    }
    let other = match args.first() {
        Some(Value::Math(u, o)) if *u == t => Some(o.clone()),
        _ => None,
    };
    let map = |f: fn(f64) -> f64| Some(math(t, c.iter().map(|c| f(*c))));
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let single = |f: f64| Some(Value::Float(f as f32 as f64));
    let integers = super::value::components(t).is_some_and(|c| c.1);
    Ok(match (name, args) {
        ("lerp", [_, weight]) if let Some(o) = &other => {
            let w = weight.to_float()? as f32 as f64;
            Some(math(
                t,
                c.iter().zip(o.iter()).map(|(a, b)| a + (b - a) * w),
            ))
        }
        _ if t == T::Color => None,
        ("abs", []) => map(f64::abs),
        ("sign", []) => map(|c| if c == 0. { 0. } else { c.signum() }),
        ("length", []) => single(dot(c, c).sqrt()),
        ("length_squared", []) if integers => Some(Value::Int(dot(c, c) as i64)),
        ("length_squared", []) => single(dot(c, c)),
        ("distance_to" | "distance_squared_to" | "direction_to", [_]) if let Some(o) = &other => {
            let by: Vec<_> = o.iter().zip(c).map(|(b, a)| b - a).collect();
            return vector(
                t,
                &by,
                match name {
                    "distance_to" => "length",
                    "distance_squared_to" => "length_squared",
                    _ => "normalized",
                },
                &[],
            );
        }
        ("min" | "max", [_]) if let Some(o) = &other => {
            let f = if name == "min" { f64::min } else { f64::max };
            Some(math(t, c.iter().zip(o.iter()).map(|(a, b)| f(*a, *b))))
        }
        _ if integers => None,
        ("floor", []) => map(f64::floor),
        ("ceil", []) => map(f64::ceil),
        ("round", []) => map(f64::round),
        ("dot", [_]) if let Some(o) = &other => single(dot(c, o)),
        ("normalized", []) => {
            let length = dot(c, c).sqrt();
            Some(math(
                t,
                c.iter().map(|c| if length == 0. { 0. } else { c / length }),
            ))
        }
        ("is_zero_approx", []) => Some(Value::Bool(c.iter().all(|c| c.abs() < EPSILON))),
        ("is_equal_approx", [_]) if let Some(o) = &other => Some(Value::Bool(
            c.iter().zip(o.iter()).all(|(a, b)| approx(*a, *b)),
        )),
        ("is_finite", []) => Some(Value::Bool(c.iter().all(|c| c.is_finite()))),
        ("angle", []) if t == T::Vector2 => single(c[1].atan2(c[0])),
        ("orthogonal", []) if t == T::Vector2 => Some(math(t, [c[1], -c[0]])),
        ("rotated", [angle]) if t == T::Vector2 => {
            let (sin, cos) = (angle.to_float()? as f32).sin_cos();
            let (sin, cos) = (f64::from(sin), f64::from(cos));
            Some(math(t, [c[0] * cos - c[1] * sin, c[0] * sin + c[1] * cos]))
        }
        ("cross", [_]) if let Some(o) = &other => match t {
            T::Vector2 => single(c[0] * o[1] - c[1] * o[0]),
            T::Vector3 => Some(math(
                t,
                [
                    c[1] * o[2] - c[2] * o[1],
                    c[2] * o[0] - c[0] * o[2],
                    c[0] * o[1] - c[1] * o[0],
                ],
            )),
            _ => None,
        },
        ("limit_length", rest @ ([] | [_])) => {
            let length = dot(c, c).sqrt();
            let limit = rest.first().map_or(Ok(1.), Value::to_float)?;
            Some(if length > 0. && limit < length {
                math(t, c.iter().map(|c| c / length * limit))
            } else {
                math(t, c.iter().copied())
            })
        }
        ("move_toward", [_, by]) if let Some(o) = &other => {
            let by = by.to_float()?;
            let gap: Vec<_> = o.iter().zip(c).map(|(b, a)| b - a).collect();
            let length = dot(&gap, &gap).sqrt();
            Some(if length <= by || length < EPSILON {
                math(t, o.iter().copied())
            } else {
                math(t, c.iter().zip(&gap).map(|(a, g)| a + g / length * by))
            })
        }
        _ => None,
    })
}

/// A count of characters a script gives, as an index that exists.
fn place(i: i64, len: usize) -> usize {
    let at = if i < 0 { i + len as i64 } else { i };
    at.clamp(0, len as i64) as usize
}

fn string(s: &str, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let count = || s.chars().count();
    let take = |from: usize, len: usize| text(s.chars().skip(from).take(len).collect::<String>());
    let position =
        |at: Option<usize>| Value::Int(at.map_or(-1, |byte| s[..byte].chars().count() as i64));
    let other = args.first().and_then(Value::as_text);
    let other = other.as_deref();
    Ok(Some(match (name, other, args) {
        ("length", _, []) => Value::Int(count() as i64),
        ("is_empty", _, []) => Value::Bool(s.is_empty()),
        ("hash", _, []) => Value::Int(super::hash::string(s).into()),
        ("begins_with", Some(o), [_]) => Value::Bool(s.starts_with(o)),
        ("ends_with", Some(o), [_]) => Value::Bool(s.ends_with(o)),
        ("contains", Some(o), [_]) => Value::Bool(s.contains(o)),
        ("similarity", Some(o), [_]) => Value::Float(input::similarity(s, o).into()),
        ("trim_prefix", Some(o), [_]) => text(s.strip_prefix(o).unwrap_or(s)),
        ("trim_suffix", Some(o), [_]) => text(s.strip_suffix(o).unwrap_or(s)),
        ("find", Some(o), [_]) if !o.is_empty() => position(s.find(o)),
        ("rfind", Some(o), [_]) if !o.is_empty() => position(s.rfind(o)),
        ("replace", Some(o), [_, with]) if !o.is_empty() => text(s.replace(o, &with.to_text()?)),
        ("count", Some(o), [_]) if !o.is_empty() => Value::Int(s.matches(o).count() as i64),
        ("to_upper", _, []) => text(s.to_uppercase()),
        ("to_lower", _, []) => text(s.to_lowercase()),
        ("to_int", _, []) => Value::Int(to_int(s)),
        ("to_float", _, []) => Value::Float(to_float(s)),
        ("is_valid_int", _, []) => {
            let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
            Value::Bool(!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
        }
        ("c_escape", _, []) => text(escape(s)),
        ("left", _, [n]) => take(0, place(n.to_int()?, count())),
        ("right", _, [n]) => {
            let n = n.to_int()?;
            let skip = if n < 0 {
                n.unsigned_abs() as usize
            } else {
                count().saturating_sub(n as usize)
            };
            take(skip, usize::MAX)
        }
        ("substr", _, [from, rest @ ..]) if rest.len() <= 1 => {
            let len = rest.first().map_or(Ok(-1), Value::to_int)?;
            take(
                usize::try_from(from.to_int()?).context("negative position")?,
                usize::try_from(len).unwrap_or(usize::MAX),
            )
        }
        ("insert", _, [at, what]) => {
            let at = place(at.to_int()?, count());
            let head: String = s.chars().take(at).collect();
            let tail: String = s.chars().skip(at).collect();
            text(format!("{head}{}{tail}", what.to_text()?))
        }
        ("repeat", _, [n]) => text(s.repeat(n.to_int()?.try_into()?)),
        ("reverse", _, []) => text(s.chars().rev().collect::<String>()),
        ("strip_edges", _, []) => text(s.trim_matches(|c: char| c <= ' ')),
        ("lpad" | "rpad", _, [n, rest @ ..]) if rest.len() <= 1 => {
            let fill = rest.first().map_or(Ok(" ".into()), Value::to_text)?;
            let missing = usize::try_from(n.to_int()?)
                .unwrap_or(0)
                .saturating_sub(count());
            let pad = fill.repeat(missing);
            text(if name == "lpad" {
                pad + s
            } else {
                format!("{s}{pad}")
            })
        }
        ("split", Some(o), [_, rest @ ..]) if !o.is_empty() && rest.len() <= 1 => {
            let empty = rest.first().is_none_or(Value::truthy);
            let parts = s
                .split(o)
                .filter(|p| empty || !p.is_empty())
                .map(text)
                .collect();
            ops::packed(T::PackedStringArray, parts)?
        }
        ("join", _, [parts]) => {
            let parts = parts.items().context("expected strings")?;
            let parts: Vec<_> = parts.iter().map(Value::show).collect::<Result<_>>()?;
            text(parts.join(s))
        }
        ("get_slice", Some(o), [_, n]) if !o.is_empty() => {
            text(s.split(o).nth(n.to_int()?.try_into()?).unwrap_or(""))
        }
        ("get_slice_count", Some(o), [_]) if !o.is_empty() => Value::Int(s.split(o).count() as i64),
        ("get_base_dir", _, []) => {
            let (root, rest) = match s.find("://") {
                Some(at) => s.split_at(at + 3),
                None => ("", s),
            };
            text(format!(
                "{root}{}",
                rest.rsplit_once('/').map_or("", |p| p.0)
            ))
        }
        ("get_file", _, []) => text(s.rsplit('/').next().unwrap_or(s)),
        ("get_extension", _, []) => {
            let file = s.rsplit('/').next().unwrap_or(s);
            text(file.rsplit_once('.').map_or("", |p| p.1))
        }
        ("path_join", Some(o), [_]) => text(if s.is_empty() || s.ends_with('/') {
            format!("{s}{o}")
        } else {
            format!("{s}/{o}")
        }),
        ("unicode_at", _, [at]) => Value::Int(
            s.chars()
                .nth(at.to_int()?.try_into()?)
                .context("index out of range")? as i64,
        ),
        ("pad_decimals", _, [n]) => text(num(to_float(s), n.to_int()?.try_into()?)),
        _ => return Ok(None),
    }))
}

/// Calls what a method of an array was given. `None` when the call failed,
/// which is then reported.
fn callback(f: &Value, method: &str, returning: &str, args: Vec<Value>) -> Result<Option<Value>> {
    faults::or_call_fault(vm::call_value(f, args).map(Some), |fault| {
        report(
            &format!("Method/function failed. Returning: {returning}"),
            &format!(
                "Error calling method from '{method}': {}.",
                fault.of_callable(f)
            ),
        );
        None
    })
}

fn list(v: &Value, a: &Arr, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let packed = matches!(v, Value::Packed(..)).then(|| v.kind());
    let len = a.items.borrow().len();
    let find = |wanted: &Value| a.items.borrow().iter().position(|v| v.found(wanted));
    let with = |items: Vec<Value>| {
        let copy = Rc::new(Arr {
            items: items.into(),
            ty: a.ty.clone(),
            ..Default::default()
        });
        match v {
            Value::Packed(t, _) => Value::Packed(*t, copy),
            _ => Value::Array(copy),
        }
    };
    // Not `assign`, which Godot lets change a read-only array.
    let writes = matches!(
        name,
        "append"
            | "append_array"
            | "clear"
            | "erase"
            | "fill"
            | "insert"
            | "pop_at"
            | "pop_back"
            | "pop_front"
            | "push_back"
            | "push_front"
            | "remove_at"
            | "resize"
            | "reverse"
            | "set"
            | "shuffle"
            | "sort"
            | "sort_custom"
    );
    if writes && a.readonly.get() {
        let (value, returning) = match name {
            "resize" | "insert" => (Value::Int(23), " Returning: ERR_LOCKED"),
            "pop_at" | "pop_back" | "pop_front" => (Value::Nil, " Returning: Variant()"),
            _ => (Value::Nil, ""),
        };
        return refused(
            Some(value),
            &format!("Condition \"_p->read_only\" is true.{returning}"),
            "Array is in read-only state.",
        );
    }
    let at = |i: &Value| -> Result<usize> {
        ops::position(i, len)
            .with_context(|| format!("{name}() of an index out of range is unsupported"))
    };
    // What the array keeps of a value, or what the method gives without one.
    let element = |item: &Value, doing: &str| -> Result<Option<Value>> {
        match packed {
            Some(_) => a.element(packed, item.clone()).map(Some),
            None => a.validated(item.clone(), doing),
        }
    };
    let nothing = || Ok(Some(Value::Nil));
    let untouched = |i: &Value,
                     size: &str,
                     limit: usize,
                     returning: &str,
                     and: &str|
     -> Result<()> {
        let i = i.to_int()?;
        let p = if i < 0 { i + len as i64 } else { i };
        report(
            &format!("Index p_pos = {p} is out of bounds ({size} = {limit}).{returning}"),
            &format!(
                "The calculated index {p} is out of bounds (the array has {len} elements). Leaving \
                 the array untouched{and}."
            ),
        );
        Ok(())
    };
    Ok(Some(match (name, args) {
        ("size", []) => Value::Int(len as i64),
        ("is_empty", []) => Value::Bool(len == 0),
        ("push_back" | "append", [item]) => {
            let Some(item) = element(item, "push_back")? else {
                return nothing();
            };
            a.items.borrow_mut().push(item);
            if packed.is_some() {
                Value::Bool(false)
            } else {
                Value::Nil
            }
        }
        ("push_front", [item]) => {
            let Some(item) = element(item, "push_front")? else {
                return nothing();
            };
            a.items.borrow_mut().insert(0, item);
            Value::Nil
        }
        ("append_array", [other]) => {
            let mut items = vec![];
            for item in other.items().context("expected an array")? {
                let Some(item) = element(&item, "append_array")? else {
                    return nothing();
                };
                items.push(item);
            }
            a.items.borrow_mut().extend(items);
            Value::Nil
        }
        ("assign", [other]) => {
            a.assign(other)?;
            Value::Nil
        }
        ("insert", [index, item]) => {
            let Some(item) = element(item, "insert")? else {
                return Ok(Some(Value::Int(31)));
            };
            let i = index.to_int()?;
            let i = if i < 0 { i + len as i64 } else { i };
            let Some(i) = usize::try_from(i).ok().filter(|i| *i <= len) else {
                ensure!(
                    packed.is_none(),
                    "insert() of an index out of range is unsupported"
                );
                untouched(index, "_p->array.size() + 1", len + 1, "", "")?;
                return Ok(Some(Value::Int(31)));
            };
            a.items.borrow_mut().insert(i, item);
            Value::Int(0)
        }
        ("clear", []) => {
            drop(a.items.take());
            Value::Nil
        }
        ("resize", [n]) => {
            let n = usize::try_from(n.to_int()?)?;
            ensure!(n <= 1 << 27, "array too large");
            let fill = match (packed, &a.ty) {
                (Some(t), _) => ops::default(super::value::packed_element(t).0),
                (_, Some(ty)) if typing::builtin(ty) != T::Object => {
                    ops::default(typing::builtin(ty))
                }
                _ => Value::Nil,
            };
            let gone = a.items.borrow_mut().split_off(n.min(len));
            drop(gone);
            a.items.borrow_mut().resize(n, fill);
            Value::Int(0)
        }
        ("fill", [item]) => {
            let Some(item) = element(item, "fill")? else {
                return nothing();
            };
            drop(a.items.replace(vec![item; len]));
            Value::Nil
        }
        ("remove_at", [i]) if packed.is_none() && ops::position(i, len).is_none() => {
            untouched(i, "_p->array.size()", len, "", "")?;
            Value::Nil
        }
        ("pop_at", [i]) if packed.is_none() && ops::position(i, len).is_none() => {
            // An empty array has nothing to pop.
            if len > 0 {
                let returning = " Returning: Variant()";
                untouched(
                    i,
                    "_p->array.size()",
                    len,
                    returning,
                    " and returning `null`",
                )?;
            }
            Value::Nil
        }
        ("remove_at", [i]) => {
            let at = at(i)?;
            let gone = a.items.borrow_mut().remove(at);
            drop(gone);
            Value::Nil
        }
        ("erase" | "has" | "find" | "rfind" | "count", [item])
            if packed.is_none() && a.ty.is_some() =>
        {
            let doing = if name == "has" {
                "use 'has' with"
            } else {
                name
            };
            let Some(item) = element(item, doing)? else {
                return Ok(Some(match name {
                    "erase" => Value::Nil,
                    "has" => Value::Bool(false),
                    "count" => Value::Int(0),
                    _ => Value::Int(-1),
                }));
            };
            let untyped = Arr {
                items: a.items.borrow().clone().into(),
                ..Default::default()
            };
            if name != "erase" {
                return list(v, &untyped, name, &[item]);
            }
            if let Some(at) = find(&item) {
                let gone = a.items.borrow_mut().remove(at);
                drop(gone);
            }
            Value::Nil
        }
        ("erase", [item]) => {
            if let Some(at) = find(item) {
                let gone = a.items.borrow_mut().remove(at);
                drop(gone);
            }
            Value::Nil
        }
        ("pop_back", []) => a.items.borrow_mut().pop().unwrap_or(Value::Nil),
        ("pop_front", []) if len == 0 => Value::Nil,
        ("pop_front", []) => a.items.borrow_mut().remove(0),
        ("pop_at", [i]) => {
            let at = at(i)?;
            a.items.borrow_mut().remove(at)
        }
        ("get" | "set", [i, ..]) if !(0..len as i64).contains(&i.to_int()?) => {
            let i = i.to_int()?;
            let value = match (packed, name) {
                (Some(t), "get") => ops::default(super::value::packed_element(t).0),
                _ => Value::Nil,
            };
            let why = format!("Index p_index = {i} is out of bounds (p_instance->size() = {len}).");
            refused(value, &why, "")?
        }
        ("get", [i]) => a.items.borrow()[at(i)?].clone(),
        ("set", [i, item]) => {
            let Some(item) = element(item, "set")? else {
                return nothing();
            };
            let at = at(i)?;
            let old = std::mem::replace(&mut a.items.borrow_mut()[at], item);
            drop(old);
            Value::Nil
        }
        ("front" | "back" | "pick_random", []) if len == 0 && packed.is_none() => refused(
            Value::Nil,
            "Condition \"_p->array.is_empty()\" is true. Returning: Variant()",
            "Can't take value from empty array.",
        )?,
        ("front", []) => a.items.borrow().first().cloned().unwrap_or(Value::Nil),
        ("back", []) => a.items.borrow().last().cloned().unwrap_or(Value::Nil),
        ("has", [item]) => Value::Bool(find(item).is_some()),
        ("find", [item]) => Value::Int(find(item).map_or(-1, |i| i as i64)),
        ("rfind", [item]) => Value::Int(
            a.items
                .borrow()
                .iter()
                .rposition(|v| v.found(item))
                .map_or(-1, |i| i as i64),
        ),
        ("count", [item]) => {
            Value::Int(a.items.borrow().iter().filter(|v| v.found(item)).count() as i64)
        }
        ("duplicate", []) => duplicate(v, false)?,
        ("duplicate", [deep]) => duplicate(v, deep.truthy())?,
        ("reverse", []) => {
            a.items.borrow_mut().reverse();
            Value::Nil
        }
        ("shuffle", []) => {
            random::shuffle(&mut a.items.borrow_mut());
            Value::Nil
        }
        ("pick_random", []) if len > 0 => a.items.borrow()[random::bits() as usize % len].clone(),
        ("sort", []) => {
            let mut items = a.items.borrow().clone();
            ops::sort(&mut items, ops::order)?;
            a.items.replace(items);
            Value::Nil
        }
        ("sort_custom", [f]) => {
            let mut items = a.items.borrow().clone();
            ops::sort(&mut items, |a, b| {
                // How many times Godot reports it depends on its algorithm.
                faults::or_unsupported(vm::call_value(f, vec![a.clone(), b.clone()]), name)
                    .map(|v| v.truthy())
            })?;
            a.items.replace(items);
            Value::Nil
        }
        ("slice", [from, rest @ ..]) if rest.len() <= 1 => {
            let to = rest.first().map_or(Ok(i64::MAX), Value::to_int)?;
            let (from, to) = (place(from.to_int()?, len), place(to, len));
            if from > to && packed.is_none() && len > 0 {
                report(
                    "Condition \"p_step > 0 && begin > end\" is true. Returning: result",
                    "Slice step is positive, but bounds are decreasing.",
                );
            }
            with(a.items.borrow()[from.min(to)..to].to_vec())
        }
        ("map", [f]) => {
            let mut items = vec![];
            for item in a.items.borrow().clone() {
                match callback(f, name, "Array()", vec![item])? {
                    Some(item) => items.push(item),
                    None => return Ok(Some(array(vec![]))),
                }
            }
            array(items)
        }
        ("filter", [f]) => {
            let mut kept = vec![];
            for item in a.items.borrow().clone() {
                match callback(f, name, "Array()", vec![item.clone()])? {
                    Some(keep) if keep.truthy() => kept.push(item),
                    Some(_) => {}
                    None => return Ok(Some(array(vec![]))),
                }
            }
            with(kept)
        }
        ("reduce", [f, rest @ ..]) if rest.len() <= 1 => {
            let mut items = a.items.borrow().clone().into_iter();
            let mut total = match rest {
                [first] if first.kind() != T::Nil => first.clone(),
                _ => items.next().unwrap_or(Value::Nil),
            };
            for item in items {
                match callback(f, name, "Variant()", vec![total, item])? {
                    Some(v) => total = v,
                    None => return nothing(),
                }
            }
            total
        }
        ("any" | "all", [f]) => {
            let any = name == "any";
            for item in a.items.borrow().clone() {
                match callback(f, name, "false", vec![item])? {
                    Some(v) if v.truthy() == any => return Ok(Some(Value::Bool(any))),
                    Some(_) => {}
                    None => return Ok(Some(Value::Bool(false))),
                }
            }
            Value::Bool(!any)
        }
        ("min" | "max", []) => {
            let items = a.items.borrow().clone();
            extreme(name, &items)?
        }
        ("is_read_only", []) => Value::Bool(a.readonly.get()),
        ("make_read_only", []) => {
            a.readonly.set(true);
            Value::Nil
        }
        ("hash", []) if packed.is_none() => Value::Int(v.hash()?.into()),
        ("is_typed", []) => Value::Bool(a.ty.is_some()),
        ("get_typed_builtin" | "get_typed_class_name" | "get_typed_script", []) => {
            element_type(a.ty.as_deref(), name.trim_start_matches("get_typed_"))?
        }
        _ => return Ok(None),
    }))
}

/// What a typed container tells of its elements.
fn element_type(ty: Option<&DataType>, what: &str) -> Result<Value> {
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
        _ => Value::Nil,
    })
}

fn dictionary(v: &Value, d: &Dict, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let pairs = || -> Vec<(Value, Value)> { d.map.borrow().values().cloned().collect() };
    for (i, side) in ["get_typed_key_", "get_typed_value_"].iter().enumerate() {
        if let (Some(what @ ("builtin" | "class_name" | "script")), []) =
            (name.strip_prefix(side), args)
        {
            return element_type(d.ty.as_ref().map(|ty| &ty[i]), what).map(Some);
        }
    }
    let keyed = matches!(
        name,
        "erase" | "get" | "get_or_add" | "has" | "set" | "find_key"
    );
    // A typed dictionary looks for its own type of keys.
    let mut args = args.to_vec();
    if keyed && d.ty.is_some() && name != "set" {
        let side = usize::from(name == "find_key");
        let doing = match name {
            "has" => "use 'has'",
            "find_key" => "find_key",
            _ => name,
        };
        match d.validated(side, args[0].clone(), doing)? {
            Some(key) => args[0] = key,
            None => {
                return Ok(Some(match name {
                    "has" | "erase" => Value::Bool(false),
                    _ => args.get(1).cloned().unwrap_or_default(),
                }));
            }
        }
    }
    let args = args.as_slice();
    if d.readonly.get() && matches!(name, "clear" | "erase" | "merge" | "sort") {
        let (value, returning) = match name {
            "erase" => (Value::Bool(false), " Returning: false"),
            _ => (Value::Nil, ""),
        };
        return refused(
            Some(value),
            &format!("Condition \"_p->read_only\" is true.{returning}"),
            "Dictionary is in read-only state.",
        );
    }
    Ok(Some(match (name, args) {
        ("size", []) => Value::Int(d.map.borrow().len() as i64),
        ("is_empty", []) => Value::Bool(d.map.borrow().is_empty()),
        ("keys" | "values", []) => {
            let keys = name == "keys";
            let items: Vec<_> = pairs()
                .into_iter()
                .map(|(k, v)| if keys { k } else { v })
                .collect();
            let ty =
                d.ty.as_ref()
                    .map(|ty| ty[usize::from(!keys)].clone())
                    .filter(super::value::typed);
            Value::Array(Rc::new(Arr {
                items: items.into(),
                ty: ty.map(Rc::new),
                ..Default::default()
            }))
        }
        ("has", [key]) => Value::Bool(d.get(key).is_some()),
        ("has_all", [keys]) => Value::Bool(
            keys.items()
                .context("expected an Array")?
                .iter()
                .all(|k| d.get(k).is_some()),
        ),
        ("get", [key]) => d.get(key).unwrap_or(Value::Nil),
        ("get", [key, default]) => d.get(key).unwrap_or_else(|| default.clone()),
        ("get_or_add", [key, default]) => match d.get(key) {
            Some(v) => v,
            None => {
                ensure!(
                    !d.readonly.get(),
                    "get_or_add() of a read-only Dictionary is unsupported"
                );
                let Some(default) = d.validated(1, default.clone(), "add")? else {
                    return Ok(Some(default.clone()));
                };
                d.set(key.clone(), default.clone())?;
                default
            }
        },
        ("set", [key, value]) => Value::Bool(d.put(key.clone(), value.clone())?),
        ("erase", [key]) => {
            let gone = d.map.borrow_mut().shift_remove(&key.key());
            Value::Bool(gone.is_some())
        }
        ("clear", []) => {
            drop(d.map.take());
            Value::Nil
        }
        ("find_key", [value]) => pairs()
            .into_iter()
            .find(|(_, v)| v.same(value))
            .map_or(Value::Nil, |(k, _)| k),
        ("duplicate", []) => duplicate(v, false)?,
        ("duplicate", [deep]) => duplicate(v, deep.truthy())?,
        ("merge", [Value::Dict(other), rest @ ..]) if rest.len() <= 1 => {
            let overwrite = rest.first().is_some_and(Value::truthy);
            let others: Vec<_> = other.map.borrow().values().cloned().collect();
            for (k, v) in others {
                let Some(k) = d.validated(0, k, name)? else {
                    return Ok(Some(Value::Nil));
                };
                let Some(v) = d.validated(1, v, name)? else {
                    return Ok(Some(Value::Nil));
                };
                if overwrite || d.get(&k).is_none() {
                    d.set(k, v)?;
                }
            }
            Value::Nil
        }
        ("assign", [Value::Dict(other)]) => {
            d.assign(other)?;
            Value::Nil
        }
        ("is_read_only", []) => Value::Bool(d.readonly.get()),
        ("hash", []) => Value::Int(v.hash()?.into()),
        ("make_read_only", []) => {
            d.readonly.set(true);
            Value::Nil
        }
        ("is_typed", []) => Value::Bool(d.ty.is_some()),
        _ => return Ok(None),
    }))
}

fn arity(c: &Callable) -> Result<i64> {
    Ok(match c {
        Callable::Method(Value::Object(o), name) => match o.class.as_ref() {
            Some(class) if class.has_function(name) => class.arity(name),
            _ => vm::native_member(&o.native, |c| c.method_info(name).map(|m| m.args.len()))
                .context("unknown method")? as i64,
        },
        Callable::Method(Value::Class(class), name) if class.has_function(name) => {
            class.arity(name)
        }
        Callable::Method(v, name) => engine()
            .builtins
            .get(v.kind().name())
            .and_then(|b| b.methods.get(&**name))
            .context("unknown method")?
            .args
            .len() as i64,
        Callable::Lambda(l) => l.arity() as i64,
        Callable::Utility(name) => match &**name {
            "char" | "len" | "load" | "ord" | "type_exists" => 1,
            "is_instance_of" | "convert" => 2,
            _ => engine()
                .utility_functions
                .get(&**name)
                .context("unknown argument count")?
                .args
                .len() as i64,
        },
        Callable::Bind(inner, bound) => inner_arity(inner)? - bound.len() as i64,
        Callable::Unbind(inner, n) => inner_arity(inner)? + *n as i64,
        Callable::Resume(_) | Callable::Redraw(_) | Callable::SettingsChanged => 0,
        Callable::Custom(custom) => custom.arity(),
    })
}
fn inner_arity(v: &Value) -> Result<i64> {
    match v {
        Value::Callable(c) => arity(c),
        _ => bail!("expected a Callable"),
    }
}

fn callable(v: &Value, c: &Callable, name: &str, args: &[Value]) -> Result<Option<Value>> {
    Ok(Some(match (name, args) {
        ("call", args) => vm::call_value(v, args.to_vec())?,
        ("callv", [args]) => {
            // It doesn't tell when the call fails.
            let args = args.items().context("expected an Array")?;
            faults::or_call_fault(vm::call_value(v, args), |fault| match fault.kind {
                CallFaultKind::Unbound(_) => Value::Nil,
                _ => vm::fallback(v),
            })?
        }
        ("call_deferred", args) => {
            vm::defer(v.clone(), args.to_vec());
            Value::Nil
        }
        ("bind", args) => Value::Callable(Callable::Bind(v.clone(), args.to_vec()).into()),
        ("bindv", [args]) => {
            let args = args.items().context("expected an Array")?;
            Value::Callable(Callable::Bind(v.clone(), args).into())
        }
        ("unbind", [n]) => {
            let n = n.to_int()?;
            if n <= 0 {
                return refused(
                    Some(v.clone()),
                    "Condition \"p_argcount <= 0\" is true. Returning: Callable(*this)",
                    "Amount of unbind() arguments must be 1 or greater.",
                );
            }
            Value::Callable(Callable::Unbind(v.clone(), n as usize).into())
        }
        ("is_null", []) => Value::Bool(false),
        ("is_standard", []) => Value::Bool(matches!(c, Callable::Method(..))),
        ("is_custom", []) => Value::Bool(!matches!(c, Callable::Method(..))),
        ("is_valid", []) => Value::Bool(match c {
            Callable::Method(Value::Object(o), _) => !o.freed.get(),
            // The static methods of engine classes are only reachable by name.
            Callable::Method(Value::Native(_), _) => false,
            Callable::Lambda(_) | Callable::Utility(_) | Callable::Method(..) => true,
            Callable::Bind(inner, _) | Callable::Unbind(inner, _) => {
                method(inner, "is_valid", vec![])?.truthy()
            }
            Callable::Resume(_) | Callable::Redraw(_) | Callable::SettingsChanged => true,
            Callable::Custom(custom) => custom.is_valid(),
        }),
        ("get_method", []) => Value::Name(match c {
            Callable::Method(_, name) | Callable::Utility(name) => name.clone(),
            Callable::Lambda(l) => l.method().into(),
            Callable::Bind(inner, _) | Callable::Unbind(inner, _) => {
                method(inner, "get_method", vec![])?.to_text()?
            }
            Callable::Resume(_) | Callable::Redraw(_) | Callable::SettingsChanged => {
                "resume".into()
            }
            Callable::Custom(_) => "".into(),
        }),
        ("get_object", []) => match c {
            Callable::Method(v @ (Value::Object(_) | Value::Class(_)), _) => v.clone(),
            Callable::Bind(inner, _) | Callable::Unbind(inner, _) => {
                method(inner, "get_object", vec![])?
            }
            Callable::Custom(custom) => custom
                .object()
                .map_or(Value::Empty(T::Object), Value::Object),
            _ => return Ok(None),
        },
        ("get_argument_count", []) => Value::Int(arity(c)?),
        _ => return Ok(None),
    }))
}

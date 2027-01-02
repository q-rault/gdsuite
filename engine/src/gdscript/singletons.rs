//! The singletons of the engine as objects, and what `Engine` keeps.
use super::{
    builtins,
    faults::{failed, refused, report},
    input, settings,
    value::{Dict, Value, text},
    vm,
};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;
use std::cell::Cell;

/// `Engine`, and what the main loop tells it.
pub struct Engine {
    pub ticks: Cell<i64>,
    pub max_steps: Cell<i64>,
    pub jitter_fix: Cell<f64>,
    pub max_fps: Cell<i64>,
    pub time_scale: Cell<f64>,
    /// The frames that were drawn: none without a window.
    pub drawn: Cell<i64>,
    /// The frames of the last second.
    pub fps: Cell<f64>,
    /// How far the frame is between two physics steps.
    pub fraction: Cell<f64>,
    /// The length of the frame, whatever the time scale.
    pub step: Cell<f64>,
    pub prints: Cell<bool>,
    pub prints_errors: Cell<bool>,
}

thread_local! {
    pub static ENGINE: Engine = const {
        Engine {
            ticks: Cell::new(60),
            max_steps: Cell::new(8),
            jitter_fix: Cell::new(0.5),
            max_fps: Cell::new(0),
            time_scale: Cell::new(1.),
            drawn: Cell::new(0),
            fps: Cell::new(1.),
            fraction: Cell::new(0.),
            step: Cell::new(0.),
            prints: Cell::new(true),
            prints_errors: Cell::new(true),
        }
    };
}

/// Takes what the project sets.
pub fn configure() -> Result<()> {
    let set = |name, value| set_engine(name, &value);
    let int = |name| settings::get(name);
    set(
        "physics_ticks_per_second",
        int("physics/common/physics_ticks_per_second")?,
    )?;
    set(
        "max_physics_steps_per_frame",
        int("physics/common/max_physics_steps_per_frame")?,
    )?;
    set(
        "physics_jitter_fix",
        settings::get("physics/common/physics_jitter_fix")?,
    )?;
    set("max_fps", int("application/run/max_fps")?)?;
    ENGINE.with(|e| {
        e.prints
            .set(!settings::flag("application/run/disable_stdout")?);
        e.prints_errors
            .set(!settings::flag("application/run/disable_stderr")?);
        Ok(())
    })
}

/// A property of a singleton. `None` when it is unsupported.
pub fn property(singleton: &str, name: &str) -> Result<Option<Value>> {
    match singleton {
        "Engine" => {}
        "Input" => return Ok(input::property(name)),
        _ => return Ok(None),
    }
    ENGINE.with(|e| {
        Ok(Some(match name {
            "physics_ticks_per_second" => Value::Int(e.ticks.get()),
            "max_physics_steps_per_frame" => Value::Int(e.max_steps.get()),
            "physics_jitter_fix" => Value::Float(e.jitter_fix.get()),
            "max_fps" => Value::Int(e.max_fps.get()),
            "time_scale" => Value::Float(e.time_scale.get()),
            "print_to_stdout" => Value::Bool(e.prints.get()),
            "print_error_messages" => Value::Bool(e.prints_errors.get()),
            _ => return Ok(None),
        }))
    })
}
/// Tells whether the property is supported.
pub fn set_property(singleton: &str, name: &str, value: &Value) -> Result<bool> {
    match singleton {
        "Engine" => set_engine(name, value),
        "Input" => input::set_property(name, value),
        _ => Ok(false),
    }
}
fn set_engine(name: &str, value: &Value) -> Result<bool> {
    ENGINE.with(|e| {
        // Godot keeps them in 32 bits.
        let int = || value.to_int().map(|n| i64::from(n as i32));
        match name {
            "physics_ticks_per_second" => match int()? {
                n if n <= 0 => failed(
                    "p_ips <= 0",
                    "Engine iterations per second must be greater than 0.",
                )?,
                n => e.ticks.set(n),
            },
            "max_physics_steps_per_frame" => match int()? {
                n if n <= 0 => failed(
                    "p_max_physics_steps <= 0",
                    "Maximum number of physics steps per frame must be greater than 0.",
                )?,
                n => e.max_steps.set(n),
            },
            "physics_jitter_fix" => {
                let fix = value.to_float()?;
                e.jitter_fix.set(if fix < 0. { 0. } else { fix });
            }
            "max_fps" => e.max_fps.set(int()?.max(0)),
            "time_scale" => e.time_scale.set(value.to_float()?),
            "print_to_stdout" => e.prints.set(value.truthy()),
            "print_error_messages" => e.prints_errors.set(value.truthy()),
            _ => return Ok(false),
        }
        Ok(true)
    })
}

/// A method of a singleton. `None` when it is the accessor of a property.
pub fn call(singleton: &str, name: &str, args: &[Value]) -> Result<Option<Value>> {
    match singleton {
        "ProjectSettings" => settings::call(name, args),
        "Engine" => engine(name, args),
        "Input" => input::call(name, args),
        "InputMap" => input::call_map(name, args),
        _ => builtins::static_method(singleton, name, args.to_vec()).map(Some),
    }
}

fn engine(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let tree = |count: fn(&super::tree::Tree) -> i64| -> Result<Value> {
        // A singleton can be asked before the main loop exists.
        Ok(Value::Int(
            vm::tree().map_or(0, |tree| count(tree.scene_tree())),
        ))
    };
    Ok(Some(match (name, args) {
        ("has_singleton", [singleton]) => {
            Value::Bool(vm::find_singleton(&singleton.to_text()?).is_some())
        }
        ("get_singleton", [singleton]) => {
            let singleton = singleton.to_text()?;
            match vm::find_singleton(&singleton) {
                Some(found) => found,
                None => refused(
                    Value::Empty(T::Object),
                    "Condition \"!E\" is true. Returning: nullptr",
                    &format!("Failed to retrieve non-existent singleton '{singleton}'."),
                )?,
            }
        }
        ("register_singleton", [singleton, object]) => {
            let singleton = singleton.to_text()?;
            let valid = |name: &str| {
                let first = name.chars().next();
                first.is_some_and(|c| !c.is_ascii_digit())
                    && (name.chars()).all(|c| c.is_ascii_alphanumeric() || c == '_')
            };
            if vm::find_singleton(&singleton).is_some() {
                let why = format!("Singleton already registered: '{singleton}'.");
                failed("has_singleton(p_name)", &why)?;
            } else if !valid(&singleton) {
                let why = format!("Singleton name is not a valid identifier: '{singleton}'.");
                failed("!String(p_name).is_valid_ascii_identifier()", &why)?;
            } else {
                match object {
                    Value::Object(object) => vm::register_singleton(&singleton, object),
                    _ => report("Required object \"p_instance\" is null.", ""),
                }
            }
            Value::Nil
        }
        ("unregister_singleton", [singleton]) => {
            let singleton = singleton.to_text()?;
            if vm::find_singleton(&singleton).is_none() {
                let why = format!("Attempt to remove unregistered singleton: '{singleton}'.");
                failed("!has_singleton(p_name)", &why)?;
            } else if !vm::unregister_singleton(&singleton) {
                let why = format!("Attempt to remove non-user created singleton: '{singleton}'.");
                let code = "!::Engine::get_singleton()->is_singleton_user_created(p_name)";
                failed(code, &why)?;
            }
            Value::Nil
        }
        ("is_editor_hint" | "is_embedded_in_editor", []) => Value::Bool(false),
        ("get_main_loop", []) => vm::tree().map_or(Value::Empty(T::Object), Value::Object),
        ("get_frames_drawn", []) => Value::Int(ENGINE.with(|e| e.drawn.get())),
        ("get_process_frames", []) => tree(|t| t.process_frames.get())?,
        ("get_physics_frames", []) => tree(|t| t.physics_frames.get())?,
        ("is_in_physics_frame", []) => {
            Value::Bool(vm::tree().is_ok_and(|tree| tree.scene_tree().in_physics.get()))
        }
        ("get_frames_per_second", []) => Value::Float(ENGINE.with(|e| e.fps.get())),
        ("get_physics_interpolation_fraction", []) => {
            Value::Float(ENGINE.with(|e| e.fraction.get()))
        }
        ("get_version_info", []) => version()?,
        ("get_architecture_name", []) => text(super::extension::architecture()),
        ("get_write_movie_path", []) => text(""),
        _ => return Ok(None),
    }))
}

/// The version of Godot that the contract is about.
fn version() -> Result<Value> {
    let dict = Dict::default();
    for (key, value) in [
        ("major", Value::Int(4)),
        ("minor", Value::Int(8)),
        ("patch", Value::Int(0)),
        ("hex", Value::Int(0x04_08_00)),
        ("status", text("stable")),
        ("build", text("official")),
        ("hash", text("6b1d9928daae3867beddb1110a99468b4b09cf34")),
        ("timestamp", Value::Int(0)),
        ("string", text("4.8-stable (official)")),
    ] {
        dict.set(text(key), value)?;
    }
    Ok(Value::Dict(dict.into()))
}

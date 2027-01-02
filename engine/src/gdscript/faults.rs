//! The errors Godot reports before it goes on: how they are told apart from
//! what the engine doesn't support, and where they are written.
//!
//! A [`Fault`] travels as an `anyhow::Error`. A script error ends the function
//! that made it, and a call error ends its caller. Any other error means the
//! engine can't go on without guessing, and stops the project.
use super::{singletons::ENGINE, value::Value};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;
use std::{cell::RefCell, fmt};

#[derive(Debug)]
pub enum Fault {
    /// Godot reports it and leaves the function.
    Script(String),
    /// The call never started. Who made it says so in its own words.
    Call(CallFault),
}

/// `Callable::CallError`, with what its messages need.
#[derive(Debug)]
pub struct CallFault {
    pub kind: CallFaultKind,
    /// How many arguments the call had.
    pub given: usize,
    /// What the function itself says of it, or nothing.
    pub why: String,
}

#[derive(Debug)]
pub enum CallFaultKind {
    NoMethod,
    NoInstance,
    Argument {
        at: usize,
        expected: T,
        given: T,
        /// The full type of the argument, with its class or its elements.
        described: String,
    },
    TooMany(usize),
    TooFew(usize),
    Unbound(usize),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Script(text) => f.write_str(text),
            Self::Call(fault) => f.write_str(&fault.reason()),
        }
    }
}
impl std::error::Error for Fault {}

pub fn script(text: impl Into<String>) -> anyhow::Error {
    Fault::Script(text.into()).into()
}
pub fn call(kind: CallFaultKind, given: usize) -> anyhow::Error {
    explained(kind, given, "")
}
pub fn explained(kind: CallFaultKind, given: usize, why: &str) -> anyhow::Error {
    let why = why.into();
    Fault::Call(CallFault { kind, given, why }).into()
}
/// An argument of the wrong type.
pub fn argument(at: usize, expected: T, args: &[Value], why: &str) -> anyhow::Error {
    explained(
        CallFaultKind::Argument {
            at,
            expected,
            given: args[at].kind(),
            described: args[at].described().into(),
        },
        args.len(),
        why,
    )
}

/// Leaves with a script error.
macro_rules! fault {
    ($($text:tt)*) => {
        return Err($crate::gdscript::faults::script(format!($($text)*)))
    };
}
/// Leaves with a script error unless the condition holds.
macro_rules! demand {
    ($holds:expr, $($text:tt)*) => {
        if !$holds {
            $crate::gdscript::faults::fault!($($text)*);
        }
    };
}
pub(super) use {demand, fault};

impl CallFault {
    /// `Variant::get_call_error_text`, without the method.
    fn reason(&self) -> String {
        let given = self.given;
        match &self.kind {
            CallFaultKind::NoMethod => "Method not found".into(),
            CallFaultKind::NoInstance => "Instance is null".into(),
            CallFaultKind::Argument {
                at,
                expected,
                given,
                ..
            } => format!(
                "Cannot convert argument {} from {} to {}",
                at + 1,
                given.name(),
                expected.name()
            ),
            CallFaultKind::TooMany(n) | CallFaultKind::TooFew(n) => {
                format!("Method expected {n} argument(s), but called with {given}")
            }
            CallFaultKind::Unbound(n) => {
                format!("Callable unbinds {n} arguments, but called with {given}")
            }
        }
    }

    /// `GDScriptFunction::_get_call_error`.
    pub fn in_script(&self, place: &str) -> String {
        match &self.kind {
            CallFaultKind::NoMethod if self.why.is_empty() => {
                format!("Invalid call. Nonexistent {place}.")
            }
            CallFaultKind::NoMethod => format!("Invalid call {place}: {}", self.why),
            CallFaultKind::NoInstance => format!("Attempt to call {place} on a null instance."),
            CallFaultKind::TooMany(n) | CallFaultKind::TooFew(n) => {
                format!("Invalid call to {place}. Expected {n} argument(s).")
            }
            CallFaultKind::Unbound(_) => self.reason(),
            CallFaultKind::Argument {
                at,
                expected,
                given,
                described,
            } => {
                let n = at + 1;
                let same = expected == given;
                let why = match expected {
                    T::Object if same => format!(
                        "The Object-derived class of argument {n} ({described}) is not a subclass \
                         of the expected argument class."
                    ),
                    T::Array if same => format!(
                        "The array of argument {n} ({described}) does not have the same element \
                         type as the expected typed array argument."
                    ),
                    T::Dictionary if same => format!(
                        "The dictionary of argument {n} ({described}) does not have the same \
                         element type as the expected typed dictionary argument."
                    ),
                    _ => format!(
                        "Cannot convert argument {n} from {} to {}.",
                        given.name(),
                        expected.name()
                    ),
                };
                format!("Invalid type in {place}. {why}")
            }
        }
    }

    /// The same for a global function, `kind` being whose it is.
    pub fn in_utility(&self, kind: &str, name: &str) -> String {
        if self.why.is_empty() {
            self.in_script(&format!("{kind}utility function \"{name}()\""))
        } else {
            format!(
                "Error calling {kind}utility function \"{name}()\": {}",
                self.why
            )
        }
    }

    /// `Variant::get_callable_error_text`.
    pub fn of_callable(&self, callable: &Value) -> String {
        match self.kind {
            CallFaultKind::Unbound(_) => self.reason(),
            _ => format!("'{}': {}", callable.target(), self.reason()),
        }
    }
}

/// The result of a call that could not start, once `report` has told it.
pub fn or_call_fault<V>(result: Result<V>, tell: impl FnOnce(&CallFault) -> V) -> Result<V> {
    match result {
        Err(e) => match e.downcast_ref::<Fault>() {
            Some(Fault::Call(fault)) => Ok(tell(fault)),
            _ => Err(e),
        },
        ok => ok,
    }
}

/// For a call whose failure Godot reports in a way the engine doesn't follow.
pub fn or_unsupported<V>(result: Result<V>, what: &str) -> Result<V> {
    result.map_err(|e| match e.downcast_ref::<Fault>() {
        Some(Fault::Call(fault)) => {
            anyhow::anyhow!(
                "{what} can't make its call ({}): unsupported",
                fault.reason()
            )
        }
        _ => e,
    })
}

// ---- Output ----

/// What a GDScript test prints, as Godot's test runner gathers it.
#[derive(Default)]
struct Transcript {
    text: String,
    failed: bool,
}

thread_local! {
    static TRANSCRIPT: RefCell<Option<Transcript>> = const { RefCell::new(None) };
}

/// Whether the script runs as a case of Godot's test runner.
pub fn is_test() -> bool {
    TRANSCRIPT.with(|t| t.borrow().is_some())
}

/// Runs `f` on the transcript of the test, if one is running.
fn transcribed(f: impl FnOnce(&mut Transcript)) -> bool {
    TRANSCRIPT.with(|t| t.borrow_mut().as_mut().map(f).is_some())
}

/// From now on, gathers what is printed instead of writing it.
pub fn transcribe() {
    TRANSCRIPT.with(|t| t.replace(Some(Transcript::default())));
}
/// What was printed, and whether an error or a warning was.
pub fn transcript() -> (String, bool) {
    TRANSCRIPT
        .with(|t| t.take())
        .map_or_else(Default::default, |t| (t.text, t.failed))
}

pub fn print(text: &str) {
    if !transcribed(|t| t.text += text) && ENGINE.with(|e| e.prints.get()) {
        print!("{text}");
    }
}
pub fn print_error(text: &str) {
    if !transcribed(|t| t.text += text) && prints_errors() {
        eprint!("{text}");
    }
}

fn prints_errors() -> bool {
    ENGINE.with(|e| e.prints_errors.get())
}

fn write(kind: &str, code: &str, why: &str) {
    let gathered = transcribed(|t| {
        t.failed = true;
        t.text += &format!(">> {kind}: {code}\n");
        if !why.is_empty() {
            t.text += &format!(">>   {why}\n");
        }
    });
    if !gathered && prints_errors() {
        eprintln!("{kind}: {}", if why.is_empty() { code } else { why });
    }
}

/// An error of the engine, which does not end the script's function: the
/// condition that failed, and the explanation that replaces it on a terminal.
pub fn report(code: &str, why: &str) {
    write("ERROR", code, why);
}
pub fn warn(text: &str) {
    write("WARNING", text, "");
}
/// An engine function that reports an error and returns `value`.
pub fn refused<V>(value: V, code: &str, why: &str) -> Result<V> {
    report(code, why);
    Ok(value)
}
/// `ERR_FAIL_COND_MSG`, in a function that returns nothing.
pub fn failed(condition: &str, why: &str) -> Result<()> {
    refused((), &format!("Condition \"{condition}\" is true."), why)
}

/// An error that ended a function of a script.
pub fn report_script(text: &str, path: &str, line: i32, function: &str) {
    let gathered = transcribed(|t| {
        t.failed = true;
        let file = path.strip_prefix("res://").unwrap_or(path);
        t.text += &format!(">> SCRIPT ERROR at {file}:{line} on {function}(): {text}\n");
    });
    if !gathered && prints_errors() {
        eprintln!("SCRIPT ERROR: {text}\n   at: {function} ({path}:{line})");
    }
}

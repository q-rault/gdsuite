//! Native extensions: finds the `.gdextension` files of a project, loads their libraries, and
//! gives the engine the classes they register. Their code is trusted, as in Godot: it runs in
//! the process of the engine and can do anything.
mod abi;
mod binds;
mod descriptor;
mod interface;
mod lend;
mod objects;

pub use abi::immortal;
pub use binds::builtin_hash;
pub use descriptor::{architecture, has_feature};
pub use lend::{settle, take_back};
pub use objects::{Extended, by_id};

use super::{
    classdb,
    faults::{self, CallFaultKind, report},
    members::{Method, Property},
    object::Obj,
    system,
    value::{Callable, Value},
    vm,
};
use abi::{
    CallError, CallVirtual, ClassInfo, CustomInfo, Initialization, MainLoop, Ptr, Variant, Variants,
};
use anyhow::{Context, Result};
use binds::Room;
use gdanalyzer::{
    engine::{self, Engine, NativeClass},
    types::VariantType as T,
};
use indexmap::IndexMap;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    rc::Rc,
};

/// A function of an extension that the engine only passes around, or calls without arguments.
pub type Callback = Option<unsafe extern "C" fn()>;

/// CORE, SERVERS, SCENE and EDITOR. Godot's editor build, which this engine follows, also
/// reaches the last one when it runs a project.
const LEVELS: std::ops::Range<i32> = 0..4;
const SCENE: i32 = 2;

/// An open library. Its address is what it passes to say who calls.
pub struct Library {
    /// Where the library is.
    pub path: String,
    initialization: Initialization,
    main_loop: Cell<MainLoop>,
    /// It stays open until the process ends.
    _code: libloading::Library,
}

/// A class an extension registered.
pub struct Class {
    pub name: &'static str,
    pub parent: Rc<str>,
    pub info: ClassInfo,
    pub is_editor: bool,
    library: *const Library,
    methods: RefCell<IndexMap<Rc<str>, Rc<Bound>>>,
    virtuals: RefCell<Vec<Method>>,
    signals: RefCell<Vec<Method>>,
    properties: RefCell<Vec<Exposed>>,
    constants: RefCell<Vec<Constant>>,
    /// The virtual methods the engine asked for.
    found: RefCell<HashMap<Rc<str>, Option<Virtual>>>,
}
pub struct Constant {
    pub name: Rc<str>,
    pub value: i64,
    pub of: Rc<str>,
    pub is_bitfield: bool,
}
/// A property or the name of a group of them.
pub struct Exposed {
    pub property: Property,
    pub setter: Rc<str>,
    pub getter: Rc<str>,
    pub index: i64,
}
/// A method, with what its functions take.
pub struct Bound {
    method: Method,
    userdata: Ptr,
    call: Option<unsafe extern "C" fn(Ptr, Ptr, abi::Args, i64, *mut Variant, *mut CallError)>,
}
#[derive(Clone, Copy)]
enum Virtual {
    Function(CallVirtual),
    Data(Ptr),
}

#[derive(Default)]
struct Extensions {
    libraries: RefCell<Vec<&'static Library>>,
    level: Cell<i32>,
    classes: RefCell<IndexMap<Rc<str>, Rc<Class>>>,
    /// The API with their classes, made again once one changes.
    engine: Cell<Option<&'static Engine>>,
    /// How many functions of extensions are running.
    depth: Cell<usize>,
}
thread_local! {
    /// Never destroyed, as the last objects of the thread still ask for their class.
    static EXTENSIONS: &'static Extensions = Box::leak(Box::default());
    /// Whether this is the thread of the engine, the only one that can use it.
    static IS_MAIN: Cell<bool> = const { Cell::new(false) };
}

/// Ends the process: an error can't go through the functions of an extension.
pub fn unsupported(what: &str) -> ! {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    eprintln!("Error: {what} is unsupported");
    std::process::exit(1)
}
fn check_thread() {
    if !IS_MAIN.get() {
        unsupported("calling the engine from another thread of an extension");
    }
}

/// Runs a function of an extension.
fn enter<R>(f: impl FnOnce() -> R) -> R {
    EXTENSIONS.with(|e| e.depth.set(e.depth.get() + 1));
    let result = f();
    let depth = EXTENSIONS.with(|e| {
        e.depth.set(e.depth.get() - 1);
        e.depth.get()
    });
    if depth == 0 {
        lend::end();
    }
    result
}

/// The engine API scripts see, with the classes of the extensions.
pub fn engine() -> &'static Engine {
    if let Some(known) = EXTENSIONS.with(|e| e.engine.get()) {
        return known;
    }
    let classes: Vec<_> = EXTENSIONS.with(|e| e.classes.borrow().values().cloned().collect());
    let known = match classes.is_empty() {
        true => engine::engine(),
        false => {
            let mut extended = engine::engine().clone();
            for class in &classes {
                let described = class.described();
                extended.classes.insert(class.name.into(), described);
            }
            Box::leak(Box::new(extended))
        }
    };
    EXTENSIONS.with(|e| e.engine.set(Some(known)));
    known
}
/// A class changed: what was made of them no longer holds.
fn changed() {
    EXTENSIONS.with(|e| e.engine.set(None));
    classdb::forget_extensions();
}

pub fn class(name: &str) -> Option<Rc<Class>> {
    EXTENSIONS.with(|e| e.classes.borrow().get(name).cloned())
}
pub fn classes() -> Vec<Rc<Class>> {
    EXTENSIONS.with(|e| e.classes.borrow().values().cloned().collect())
}
/// A class and those it inherits, as far as extensions registered them.
fn chain(name: &str) -> impl Iterator<Item = Rc<Class>> {
    std::iter::successors(class(name), |c| class(&c.parent))
}
/// A method of an extension, with the class that has it.
pub fn method(of: &str, name: &str) -> Option<(Rc<Class>, Rc<Bound>)> {
    chain(of).find_map(|class| {
        let found = class.methods.borrow().get(name).cloned()?;
        Some((class, found))
    })
}

// ---- Classes ----

fn type_name(property: &Property) -> String {
    if property.kind == T::Nil as i64 {
        return "Variant".into();
    }
    property.type_name()
}

impl Class {
    fn described(&self) -> NativeClass {
        let mut described = NativeClass {
            inherits: self.parent.to_string(),
            instantiable: self.info.create.is_some()
                && self.info.is_virtual == 0
                && self.info.is_abstract == 0,
            ..NativeClass::default()
        };
        for (name, bound) in self.methods.borrow().iter() {
            let method = bound.method.described(engine::MethodKind::Bound);
            described.methods.insert(name.to_string(), method);
        }
        for method in self.virtuals.borrow().iter() {
            let described_method = method.described(engine::MethodKind::Virtual);
            described
                .methods
                .insert(method.name.to_string(), described_method);
        }
        for exposed in self.properties.borrow().iter() {
            if !exposed.property.is_group() {
                let ty = type_name(&exposed.property);
                let readonly = exposed.setter.is_empty();
                let name = exposed.property.name.to_string();
                described.properties.insert(name, (ty, readonly));
            }
        }
        for signal in self.signals.borrow().iter() {
            described.signals.insert(signal.name.to_string());
        }
        for constant in self.constants.borrow().iter() {
            let name = constant.name.to_string();
            if constant.of.is_empty() {
                described.constants.insert(name, constant.value);
                continue;
            }
            described.enums.insert(constant.of.to_string());
            described.enum_values.insert(name.clone());
            let of = described.enum_members.entry(constant.of.to_string());
            of.or_default().push((name, constant.value));
        }
        described
    }

    /// What ClassDB says of it.
    pub fn members(&self) -> classdb::Native {
        let methods = self.methods.borrow();
        classdb::Native::extension(
            methods.values().map(|m| m.method.clone()).collect(),
            self.virtuals.borrow().clone(),
            self.signals.borrow().clone(),
            &self.properties.borrow(),
            &self.constants.borrow(),
        )
    }

    fn virtual_method(&self, name: &str) -> Option<Virtual> {
        if let Some(known) = self.found.borrow().get(name) {
            return *known;
        }
        let hash = classdb::virtual_hash(self.name, name) as u32;
        let info = &self.info;
        let found = objects::with_name(name, |name| unsafe {
            match (info.get_virtual_data, info.call_virtual, info.get_virtual) {
                (Some(get), Some(_), _) => {
                    let data = enter(|| get(info.userdata, name, hash));
                    (!data.is_null()).then_some(Virtual::Data(data))
                }
                (_, _, Some(get)) => {
                    enter(|| get(info.userdata, name, hash)).map(Virtual::Function)
                }
                _ => None,
            }
        });
        self.found.borrow_mut().insert(name.into(), found);
        found
    }
}

/// Calls a virtual method, whose arguments have the types Godot gives it.
fn call_virtual(
    class: &Class,
    found: Virtual,
    instance: Ptr,
    name: &str,
    args: &[Value],
) -> Result<Value> {
    let method = vm::native_member(class.name, |c| c.method_info(name).cloned());
    let method = method.with_context(|| format!("{}.{name}() isn't virtual", class.name))?;
    let rooms: Vec<_> = (args.iter().zip(&method.args))
        .map(|(value, ty)| Room::new(value, binds::raw_type(ty)))
        .collect();
    let pointers: Vec<_> = rooms.iter().map(Room::address).collect();
    let mut out = Room::empty(binds::raw_type(&method.ret));
    enter(|| unsafe {
        match found {
            Virtual::Function(call) => call(instance, pointers.as_ptr(), out.address_mut()),
            Virtual::Data(data) => {
                if let Some(call) = class.info.call_virtual {
                    objects::with_name(name, |name| {
                        call(instance, name, data, pointers.as_ptr(), out.address_mut());
                    });
                }
            }
        }
    });
    vm::take_error()?;
    Ok(match &*method.ret {
        "void" => Value::Nil,
        ret => out.returned(ret),
    })
}

/// Calls a method of an extension as `MethodBind::call` does.
pub fn call(bound: &Bound, instance: Ptr, args: &[Value]) -> Result<Value> {
    let Some(function) = bound.call else {
        unsupported(&format!("{}() without a call function", bound.method.name));
    };
    let given = Variants::new(args);
    let (mut out, mut error) = (Variant::default(), CallError::default());
    enter(|| unsafe {
        let count = args.len() as i64;
        function(
            bound.userdata,
            instance,
            given.pointers(),
            count,
            &mut out,
            &mut error,
        );
    });
    let value = out.value();
    out.destroy();
    vm::take_error()?;
    checked(value, &error, args)
}

/// What a call gave, or the error that prevented it.
fn checked(value: Value, error: &CallError, args: &[Value]) -> Result<Value> {
    let expected = error.expected.max(0) as usize;
    Err(faults::call(
        match error.error {
            0 => return Ok(value),
            2 => {
                let at = error.argument.max(0) as usize;
                if at < args.len() {
                    let expected = abi::kind(error.expected as u32);
                    return Err(faults::argument(at, expected, args, ""));
                }
                CallFaultKind::NoMethod
            }
            3 => CallFaultKind::TooMany(expected),
            4 => CallFaultKind::TooFew(expected),
            5 => CallFaultKind::NoInstance,
            _ => CallFaultKind::NoMethod,
        },
        args.len(),
    ))
}

// ---- Objects ----

/// An object of a class that an extension registered: its function makes it.
pub fn instantiate(class: &Class) -> Result<Obj> {
    let create = class.info.create.context("the class can't be made")?;
    let made = enter(|| unsafe { create(class.info.userdata, 1) });
    vm::take_error()?;
    objects::taken(made).with_context(|| format!("the extension made no {}", class.name))
}

impl Obj {
    /// A property that an extension registered.
    pub fn exposed_property(&self, name: &str) -> Result<Option<Value>> {
        let Some((_, getter, index)) = accessors(&self.native, name) else {
            return Ok(None);
        };
        if getter.is_empty() {
            return Ok(Some(Value::Nil));
        }
        let value = self.call_native(&getter, &index)?;
        value
            .with_context(|| format!("{}.{getter}() doesn't exist", &*self.native))
            .map(Some)
    }
    pub fn set_exposed_property(&self, name: &str, value: &Value) -> Result<bool> {
        let Some((setter, _, mut args)) = accessors(&self.native, name) else {
            return Ok(false);
        };
        args.push(value.clone());
        let result = self.call_native(&setter, &args)?;
        result.with_context(|| format!("{}.{setter}() doesn't exist", &*self.native))?;
        Ok(true)
    }
}
/// The setter and the getter of a property, and the index they take.
fn accessors(of: &str, name: &str) -> Option<(Rc<str>, Rc<str>, Vec<Value>)> {
    chain(of).find_map(|class| {
        let all = class.properties.borrow();
        let found = all
            .iter()
            .find(|e| !e.property.is_group() && &*e.property.name == name)?;
        let index = (found.index >= 0).then_some(Value::Int(found.index));
        let index = index.into_iter().collect();
        Some((found.setter.clone(), found.getter.clone(), index))
    })
}

// ---- Callables ----

/// A callable of an extension.
pub struct Custom(CustomInfo);
impl Drop for Custom {
    fn drop(&mut self) {
        if let Some(free) = self.0.free {
            enter(|| unsafe { free(self.0.userdata) });
        }
    }
}
impl Custom {
    pub fn is_valid(&self) -> bool {
        match self.0.is_valid {
            Some(valid) => enter(|| unsafe { valid(self.0.userdata) } != 0),
            None => self.0.object == 0 || objects::by_id(self.0.object).is_some(),
        }
    }
    /// The object it says it is for.
    pub fn object(&self) -> Option<Obj> {
        objects::by_id(self.0.object)
    }
    pub fn call(&self, args: &[Value]) -> Result<Value> {
        let call = self.0.call.context("a callable without a function")?;
        let given = Variants::new(args);
        let (mut out, mut error) = (Variant::default(), CallError::default());
        enter(|| unsafe {
            let count = args.len() as i64;
            call(
                self.0.userdata,
                given.pointers(),
                count,
                &mut out,
                &mut error,
            );
        });
        let value = out.value();
        out.destroy();
        vm::take_error()?;
        checked(value, &error, args)
    }
    pub fn show(&self) -> Rc<str> {
        let (mut valid, mut out) = (0, None);
        if let Some(to_string) = self.0.to_string {
            enter(|| unsafe { to_string(self.0.userdata, &mut valid, (&raw mut out).cast()) });
        }
        match valid {
            0 => "<CallableCustom>".into(),
            _ => abi::from_text(&out),
        }
    }
    pub fn hash(&self) -> u32 {
        match self.0.hash {
            Some(hash) => enter(|| unsafe { hash(self.0.userdata) }),
            None => (self.0.userdata as usize as u64 >> 4) as u32,
        }
    }
    pub fn arity(&self) -> i64 {
        let mut valid = 0;
        let count = self.0.argument_count;
        let found = count.map(|f| enter(|| unsafe { f(self.0.userdata, &mut valid) }));
        found.filter(|_| valid != 0).unwrap_or(0)
    }
}
/// Two callables of an extension are the same when it says so.
#[derive(Clone)]
pub struct CustomKey(pub Rc<Callable>);
impl CustomKey {
    fn custom(&self) -> &CustomInfo {
        match &*self.0 {
            Callable::Custom(custom) => &custom.0,
            _ => unsupported("the key of another callable"),
        }
    }
}
impl PartialEq for CustomKey {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.custom(), other.custom());
        Rc::ptr_eq(&self.0, &other.0)
            || match (a.equal, b.equal) {
                (Some(f), Some(g)) => {
                    f as usize == g as usize && enter(|| unsafe { f(a.userdata, b.userdata) } != 0)
                }
                (None, None) => a.userdata == b.userdata,
                _ => false,
            }
    }
}
impl Eq for CustomKey {}
impl Hash for CustomKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let custom = self.custom();
        match custom.hash {
            Some(hash) => enter(|| unsafe { hash(custom.userdata) }).hash(state),
            None => (custom.userdata as usize).hash(state),
        }
    }
}

// ---- Libraries ----

/// Opens the extensions of the project and takes them through every level.
pub fn start() -> Result<()> {
    let descriptors = descriptor::find()?;
    if descriptors.is_empty() {
        return Ok(());
    }
    IS_MAIN.set(true);
    EXTENSIONS.with(|e| e.level.set(-1));
    for path in descriptors {
        if let Some(library) = open(&path)? {
            EXTENSIONS.with(|e| e.libraries.borrow_mut().push(library));
        }
    }
    for level in LEVELS {
        for library in libraries() {
            let initialization = &library.initialization;
            match initialization.initialize {
                Some(f) => enter(|| unsafe { f(initialization.userdata, level) }),
                None => report("Parameter \"initialization.initialize\" is null.", ""),
            }
        }
        EXTENSIONS.with(|e| e.level.set(level));
        vm::take_error()?;
    }
    Ok(())
}
fn libraries() -> Vec<&'static Library> {
    EXTENSIONS.with(|e| e.libraries.borrow().clone())
}

pub enum Moment {
    Startup,
    Frame,
    Shutdown,
}
/// Tells the extensions that asked for it where the main loop is.
pub fn main_loop(moment: &Moment) -> Result<()> {
    for library in libraries() {
        let callbacks = library.main_loop.get();
        let function = match moment {
            Moment::Startup => callbacks.startup,
            Moment::Frame => callbacks.frame,
            Moment::Shutdown => callbacks.shutdown,
        };
        if let Some(f) = function {
            enter(|| unsafe { f() });
        }
    }
    vm::take_error()
}

/// Takes the extensions back down through the levels.
pub fn finish() -> Result<()> {
    if libraries().is_empty() {
        return Ok(());
    }
    vm::forget_objects();
    for level in LEVELS.rev() {
        for library in libraries() {
            let initialization = &library.initialization;
            if let Some(f) = initialization.deinitialize {
                enter(|| unsafe { f(initialization.userdata, level) });
            }
        }
        EXTENSIONS.with(|e| e.level.set(level - 1));
    }
    vm::take_error()
}

/// Opens a library and calls its entry point. Godot reports an extension it can't load, and
/// runs the project without it.
fn open(path: &str) -> Result<Option<&'static Library>> {
    let found = match descriptor::Descriptor::read(path, &system::read_text(path)?) {
        Ok(found) => found,
        Err(descriptor::Refused::Skipped) => return Ok(None),
        Err(descriptor::Refused::Invalid(why)) => {
            report(&why, "");
            return refuse(path, false);
        }
        Err(descriptor::Refused::Missing(why)) => {
            report(&why, "");
            return refuse(path, true);
        }
    };
    let wanted = system::global_path(&found.library)?;
    let Some(file) = locate(&wanted) else {
        let why = format!(
            "Can't open dynamic library, file not found: '{}'.",
            wanted.display()
        );
        match cfg!(windows) {
            true => report(
                "Condition \"!FileAccess::exists(path)\" is true. Returning: ERR_FILE_NOT_FOUND",
                "",
            ),
            false => report("Condition \"!FileAccess::exists(path)\" is true.", &why),
        }
        return refuse(path, true);
    };
    for dependency in &found.dependencies {
        // The library finds those that are open. It fails below without the others.
        if let Ok(code) = open_code(&system::global_path(dependency)?) {
            std::mem::forget(code);
        }
    }
    let code = match open_code(&file) {
        Ok(code) => code,
        Err(e) => {
            let file = file.display();
            report(
                &format!("Can't open dynamic library: {file}. Error: {e}."),
                "",
            );
            return refuse(path, false);
        }
    };
    let shown = file.display().to_string().replace('\\', "/");
    // The signature is that of the interface. Nothing checks it.
    let entry = unsafe { code.get::<abi::Entry>(found.entry.as_bytes()).map(|f| *f) };
    let entry = match entry {
        Ok(entry) => entry,
        Err(e) => {
            let name = &found.entry;
            let why = match cfg!(windows) {
                true => format!("Can't resolve symbol {name}, error: \"{e}\"."),
                false => format!("Can't resolve symbol {name}. Error: {e}."),
            };
            report(&why, "");
            let why = format!("GDExtension entry point '{name}' not found in library {shown}.");
            report(&why, "");
            return give_up(path);
        }
    };
    let library = Box::leak(Box::new(Library {
        path: shown,
        initialization: Initialization::default(),
        main_loop: Cell::default(),
        _code: code,
    }));
    let mut initialization = Initialization::default();
    let accepted = enter(|| unsafe { entry(interface::lookup, library, &mut initialization) });
    library.initialization = initialization;
    vm::take_error()?;
    if accepted == 0 {
        let name = found.entry;
        let why = format!("GDExtension initialization function '{name}' returned an error.");
        report(&why, "");
        return give_up(path);
    }
    Ok(Some(library))
}
fn refuse(path: &str, is_missing: bool) -> Result<Option<&'static Library>> {
    let (code, why) = match is_missing {
        true => (
            "Condition \"err == ERR_FILE_NOT_FOUND\" is true. Returning: err",
            format!("GDExtension dynamic library not found: '{path}'."),
        ),
        false => (
            "Condition \"err != OK\" is true. Returning: err",
            format!("Can't open GDExtension dynamic library: '{path}'."),
        ),
    };
    report(code, &why);
    give_up(path)
}
fn give_up(path: &str) -> Result<Option<&'static Library>> {
    report(&format!("Error loading extension: '{path}'."), "");
    Ok(None)
}
/// A library that isn't in the project can be next to the executable.
fn locate(file: &Path) -> Option<PathBuf> {
    let engine = std::env::current_exe().ok();
    let folder = engine.as_deref().and_then(Path::parent);
    let aside = |place: &str| Some(folder?.join(place).join(file.file_name()?));
    let places = [
        Some(file.to_owned()),
        aside(""),
        aside("../lib").filter(|_| cfg!(unix)),
    ];
    places.into_iter().flatten().find(|place| place.is_file())
}
/// On Windows, the libraries next to this one count as its own.
fn open_code(file: &Path) -> Result<libloading::Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
        let library = unsafe { Library::load_with_flags(file, LOAD_WITH_ALTERED_SEARCH_PATH) };
        library.map(Into::into)
    }
    #[cfg(not(windows))]
    {
        unsafe { libloading::Library::new(file) }
    }
}

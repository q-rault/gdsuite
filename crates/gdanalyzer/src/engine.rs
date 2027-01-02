//! What the analyzer needs to know about the engine: built-in operators, native
//! classes and their members, global enums and utility functions. Extracted from
//! `extension_api.json` and ClassDB by scripts/slim_api.py.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// A method or utility function's signature, as the extension API gives it.
#[derive(Debug, Clone)]
pub struct Method {
    /// "void" when it returns nothing, "Variant" when it returns anything.
    pub ret: String,
    pub is_static: bool,
    /// The arguments' types ("int", "Node", "enum::Node.ProcessMode",
    /// "typedarray::Node", "Variant"...).
    pub args: Vec<String>,
    /// Parameter names in the same order as `args`.
    pub arg_names: Vec<String>,
    /// How many of the last arguments have a default value.
    pub defaults: usize,
    pub is_vararg: bool,
    pub kind: MethodKind,
    /// Only known for a built-in type's method.
    pub is_const: bool,
}

/// How Godot knows a method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MethodKind {
    /// It has a MethodBind, as nearly all methods do.
    Bound,
    /// Without a MethodBind, for scripts to define: `Node._ready`.
    Virtual,
    /// Neither: `Object.free()`, that `Object::callp` handles itself.
    Unbound,
}

#[derive(Clone, Default)]
pub struct NativeClass {
    pub inherits: String,
    pub instantiable: bool,
    /// The documented methods. `method_info` finds the internal ones too.
    pub methods: HashMap<String, Method>,
    /// The documented properties, name -> (type, read-only). `property` finds
    /// the internal ones too.
    pub properties: HashMap<String, (String, bool)>,
    /// The documented signals. `has_signal` finds the internal ones too.
    pub signals: HashSet<String>,
    pub internal: InternalMembers,
    /// Without the enums' values: `has_integer_constant` finds both.
    pub constants: HashMap<String, i64>,
    pub enums: HashSet<String>,
    pub enum_values: HashSet<String>,
    /// enum -> its values, in order.
    pub enum_members: HashMap<String, Vec<(String, i64)>>,
}

/// A native class's members that only ClassDB has, not the extension API:
/// `Control._set_position`. Scripts can use them, so they count wherever Godot
/// asks ClassDB, but nothing should suggest them. Their names start with "_".
#[derive(Clone, Default)]
pub struct InternalMembers {
    pub methods: HashMap<String, Method>,
    /// name -> (type, read-only)
    pub properties: HashMap<String, (String, bool)>,
    pub signals: HashSet<String>,
}

/// What Godot asks ClassDB about a class, without its parents: each function is
/// the one of the same name, with `p_no_inheritance`. `Engine::owner` walks up
/// the parents.
impl NativeClass {
    /// `ClassDB::get_method_info`: any method, virtual and `free` included.
    pub fn method_info(&self, name: &str) -> Option<&Method> {
        self.methods
            .get(name)
            .or_else(|| self.internal.methods.get(name))
    }

    /// `ClassDB::has_method`: a method with a MethodBind.
    pub fn has_method(&self, name: &str) -> bool {
        self.method_info(name)
            .is_some_and(|m| m.kind == MethodKind::Bound)
    }

    /// `Object::has_method`, for an object without a script: what can be called
    /// by its name.
    pub fn object_has_method(&self, name: &str) -> bool {
        self.method_info(name)
            .is_some_and(|m| m.kind != MethodKind::Virtual)
    }

    /// `ClassDB::has_property`, with its (type, read-only).
    pub fn property(&self, name: &str) -> Option<&(String, bool)> {
        self.properties
            .get(name)
            .or_else(|| self.internal.properties.get(name))
    }

    /// `ClassDB::has_signal`.
    pub fn has_signal(&self, name: &str) -> bool {
        self.signals.contains(name) || self.internal.signals.contains(name)
    }

    /// `ClassDB::has_integer_constant`: the values of enums too.
    pub fn has_integer_constant(&self, name: &str) -> bool {
        self.constants.contains_key(name) || self.enum_values.contains(name)
    }

    /// `ClassDB::has_enum`.
    pub fn has_enum(&self, name: &str) -> bool {
        self.enums.contains(name)
    }
}

#[derive(Clone)]
pub struct BuiltinClass {
    pub methods: HashMap<String, Method>,
    pub members: HashMap<String, String>,
    pub constants: HashMap<String, String>,
    pub enums: HashSet<String>,
    /// enum -> its values, in order.
    pub enum_members: HashMap<String, Vec<(String, i64)>>,
    /// Each constructor's argument types.
    pub constructors: Vec<Vec<String>>,
}

#[derive(Clone)]
pub struct Engine {
    /// (left type, operator, right type) -> return type. "Variant" as right
    /// type means any type; "" means a unary operator.
    pub operators: HashMap<(String, String, String), String>,
    pub classes: HashMap<String, NativeClass>,
    pub builtins: HashMap<String, BuiltinClass>,
    pub singletons: HashSet<String>,
    /// Every global enum value, e.g. `KEY_A`, `OK`.
    pub global_enum_values: HashMap<String, (String, i64)>,
    pub global_enums: HashSet<String>,
    /// Global enum -> its values.
    pub global_enum_members: HashMap<String, Vec<(String, i64)>>,
    pub utility_functions: HashMap<String, Method>,
}

/// The Godot versions whose engine API gdanalyzer has: a project analyzed
/// for 4.6 doesn't see what 4.7 added, changed or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum GodotVersion {
    V4_6,
    V4_7,
    #[default]
    V4_8,
}

impl GodotVersion {
    pub const LATEST: GodotVersion = GodotVersion::V4_8;

    /// The release whose engine API and analyzer gdanalyzer follows.
    pub fn as_str(self) -> &'static str {
        match self {
            GodotVersion::V4_6 => "4.6.3",
            GodotVersion::V4_7 => "4.7.2",
            GodotVersion::V4_8 => "4.8",
        }
    }

    /// The version of a Godot series: `"4.7"`. `None` for one gdanalyzer
    /// does not have.
    pub fn of_series(series: &str) -> Option<GodotVersion> {
        match series {
            "4.6" => Some(GodotVersion::V4_6),
            "4.7" => Some(GodotVersion::V4_7),
            "4.8" => Some(GodotVersion::V4_8),
            _ => None,
        }
    }

    /// The version a project is made with, from `config/features` in its
    /// `project.godot` (`PackedStringArray("4.6", "Forward Plus")`). Godot
    /// 4.5 and older get 4.6's API (4.5 is deprecated); a newer or unknown
    /// version, the latest.
    pub fn of_project_godot(text: &str) -> GodotVersion {
        let features = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("config/features="))
            .unwrap_or("");
        let version = features.split('"').skip(1).step_by(2).find_map(|f| {
            let (major, minor) = f.split_once('.')?;
            Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
        });
        match version {
            Some((4, minor)) if minor <= 6 => GodotVersion::V4_6,
            Some((4, 7)) => GodotVersion::V4_7,
            _ => GodotVersion::LATEST,
        }
    }
}

static ENGINE_4_6: OnceLock<Engine> = OnceLock::new();
static ENGINE_4_7: OnceLock<Engine> = OnceLock::new();
static ENGINE_4_8: OnceLock<Engine> = OnceLock::new();
static DATA_4_6: &str = include_str!("../data/engine-4.6.3.json");
static DATA_4_7: &str = include_str!("../data/engine-4.7.2.json");
static DATA_4_8: &str = include_str!("../data/engine-4.8.json");

/// The latest version's engine API.
pub fn engine() -> &'static Engine {
    engine_for(GodotVersion::LATEST)
}

/// The engine API of a Godot version.
pub fn engine_for(version: GodotVersion) -> &'static Engine {
    match version {
        GodotVersion::V4_6 => ENGINE_4_6.get_or_init(|| load(DATA_4_6)),
        GodotVersion::V4_7 => ENGINE_4_7.get_or_init(|| load(DATA_4_7)),
        GodotVersion::V4_8 => ENGINE_4_8.get_or_init(|| load(DATA_4_8)),
    }
}

fn load(data: &str) -> Engine {
    {
        let v: Value = serde_json::from_str(data).expect("engine data");
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let method = |v: &Value, has_static: bool| -> Method {
            // [ret, static, args, defaults, vararg, flag, arg_names] or,
            // for utility functions, [ret, args, vararg, arg_names].
            let (args, rest) = if has_static { (&v[2], 3) } else { (&v[1], 2) };
            Method {
                ret: s(&v[0]),
                is_static: has_static && v[1].as_bool().unwrap_or(false),
                args: args
                    .as_array()
                    .map(|a| a.iter().map(s).collect())
                    .unwrap_or_default(),
                arg_names: v[if has_static { 6 } else { 3 }]
                    .as_array()
                    .map(|a| a.iter().map(s).collect())
                    .unwrap_or_default(),
                defaults: if has_static {
                    v[rest].as_u64().unwrap_or(0) as usize
                } else {
                    0
                },
                is_vararg: v[if has_static { rest + 1 } else { rest }]
                    .as_bool()
                    .unwrap_or(false),
                kind: MethodKind::Bound,
                is_const: false,
            }
        };
        // The sixth value: virtual for a class's method, const for a built-in
        // type's.
        let flag = |v: &Value| v[5].as_bool().unwrap_or(false);
        let native_methods = |m: &Value, unbound: &HashSet<String>| -> HashMap<String, Method> {
            m.as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| {
                            let kind = if flag(v) {
                                MethodKind::Virtual
                            } else if unbound.contains(k) {
                                MethodKind::Unbound
                            } else {
                                MethodKind::Bound
                            };
                            (
                                k.clone(),
                                Method {
                                    kind,
                                    ..method(v, true)
                                },
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let builtin_methods = |m: &Value| -> HashMap<String, Method> {
            m.as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| {
                            (
                                k.clone(),
                                Method {
                                    is_const: flag(v),
                                    ..method(v, true)
                                },
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let properties = |p: &Value| -> HashMap<String, (String, bool)> {
            p.as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), (s(&v[0]), v[1].as_bool().unwrap_or(false))))
                        .collect()
                })
                .unwrap_or_default()
        };
        let enum_members = |m: &Value| -> HashMap<String, Vec<(String, i64)>> {
            m.as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| {
                            let mut values: Vec<(String, i64)> = v
                                .as_object()
                                .map(|vals| {
                                    vals.iter()
                                        .map(|(n, x)| (n.clone(), x.as_i64().unwrap_or(0)))
                                        .collect()
                                })
                                .unwrap_or_default();
                            values.sort_by_key(|(_, x)| *x);
                            (k.clone(), values)
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let names = |m: &Value| -> HashSet<String> {
            match m {
                Value::Object(o) => o.keys().cloned().collect(),
                Value::Array(a) => a.iter().map(s).collect(),
                _ => HashSet::new(),
            }
        };
        let strmap = |m: &Value| -> HashMap<String, String> {
            m.as_object()
                .map(|o| o.iter().map(|(k, v)| (k.clone(), s(v))).collect())
                .unwrap_or_default()
        };
        let mut operators = HashMap::new();
        for op in v["operators"].as_array().unwrap() {
            operators.insert((s(&op[0]), s(&op[1]), s(&op[2])), s(&op[3]));
        }
        let mut classes = HashMap::new();
        for (name, c) in v["classes"].as_object().unwrap() {
            let unbound = names(&c["unbound"]);
            let internal = &c["internal"];
            classes.insert(
                name.clone(),
                NativeClass {
                    inherits: s(&c["inherits"]),
                    instantiable: c["instantiable"].as_bool().unwrap_or(false),
                    methods: native_methods(&c["methods"], &unbound),
                    properties: properties(&c["properties"]),
                    signals: names(&c["signals"]),
                    internal: InternalMembers {
                        methods: native_methods(&internal["methods"], &unbound),
                        properties: properties(&internal["properties"]),
                        signals: names(&internal["signals"]),
                    },
                    constants: c["constants"]
                        .as_object()
                        .map(|o| {
                            o.iter()
                                .map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0)))
                                .collect()
                        })
                        .unwrap_or_default(),
                    enums: names(&c["enums"]),
                    enum_members: enum_members(&c["enums"]),
                    enum_values: c["enums"]
                        .as_object()
                        .map(|o| {
                            o.values()
                                .flat_map(|v| v.as_object().unwrap().keys().cloned())
                                .collect()
                        })
                        .unwrap_or_default(),
                },
            );
        }
        let mut builtins = HashMap::new();
        for (name, b) in v["builtins"].as_object().unwrap() {
            builtins.insert(
                name.clone(),
                BuiltinClass {
                    methods: builtin_methods(&b["methods"]),
                    members: strmap(&b["members"]),
                    constants: strmap(&b["constants"]),
                    enums: names(&b["enums"]),
                    enum_members: enum_members(&b["enums"]),
                    constructors: b["constructors"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .map(|c| {
                                    c.as_array()
                                        .map(|x| x.iter().map(s).collect())
                                        .unwrap_or_default()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                },
            );
        }
        let mut global_enum_values = HashMap::new();
        let mut global_enums = HashSet::new();
        for (name, values) in v["global_enums"].as_object().unwrap() {
            global_enums.insert(name.clone());
            for (k, val) in values.as_object().unwrap() {
                global_enum_values.insert(k.clone(), (name.clone(), val.as_i64().unwrap_or(0)));
            }
        }
        let global_enum_members = enum_members(&v["global_enums"]);
        Engine {
            operators,
            classes,
            builtins,
            singletons: names(&v["singletons"]),
            global_enum_values,
            global_enums,
            global_enum_members,
            utility_functions: v["utility_functions"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), method(v, false)))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

impl Engine {
    pub fn class_exists(&self, name: &str) -> bool {
        self.classes.contains_key(name)
    }

    /// `class` or the nearest of its parents for which `has` is true, such as
    /// `|c| c.has_method("get_name")`.
    pub fn owner(&self, class: &str, has: impl Fn(&NativeClass) -> bool) -> Option<&str> {
        let (mut name, mut class) = self.classes.get_key_value(class)?;
        loop {
            if has(class) {
                return Some(name);
            }
            (name, class) = self.classes.get_key_value(&class.inherits)?;
        }
    }

    pub fn is_parent_class(&self, class: &str, parent: &str) -> bool {
        let mut c = class.to_string();
        loop {
            if c == parent {
                return true;
            }
            match self.classes.get(&c) {
                Some(info) if !info.inherits.is_empty() => c = info.inherits.clone(),
                // Not in extension_api.json: the type of a native class
                // used as a value (`Node`).
                None if c == "GDScriptNativeClass" => c = "RefCounted".to_string(),
                _ => return false,
            }
        }
    }

    /// `Variant::get_operator_return_type`, or None when the operator is
    /// not defined for these types.
    pub fn operator_return(&self, op: &str, left: &str, right: &str) -> Option<&str> {
        let k = |r: &str| (left.to_string(), op.to_string(), r.to_string());
        // The API names Godot's `Variant::NIL` "Variant": an operand that is
        // `null`, or none for a unary operator. Not any type: `1 == "1"` has
        // no operator.
        let nil = right.is_empty() || right == "Nil" || right == "null";
        self.operators
            .get(&k(right))
            .or_else(|| nil.then(|| self.operators.get(&k("Variant"))).flatten())
            .map(|s| s.as_str())
    }
}

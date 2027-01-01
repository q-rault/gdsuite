use anyhow::{Context, Result, bail, ensure};
use gdsyntax::{
    ast::{AstNode, Expr},
    literal::LiteralValue,
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Class {
    Object,
    RefCounted,
    Resource,
    Shader,
    AStar3D,
    PacketPeerUDP,
}

impl Class {
    fn lookup(name: &str) -> Result<Self> {
        match name {
            "Object" => Ok(Self::Object),
            "RefCounted" => Ok(Self::RefCounted),
            "Resource" => Ok(Self::Resource),
            "Shader" => Ok(Self::Shader),
            "AStar3D" => Ok(Self::AStar3D),
            "PacketPeerUDP" => Ok(Self::PacketPeerUDP),
            _ => bail!("unsupported class {name}"),
        }
    }

    fn inherits(self, base: Self) -> bool {
        self == base
            || base == Self::Object
            || (self != Self::Object && base == Self::RefCounted)
            || (self == Self::Shader && base == Self::Resource)
    }
}

#[derive(Clone)]
pub enum Value {
    Nil,
    Array(Rc<Vec<Value>>),
    StringName(String),
    NodePath(String),
    // Payload-free default values expose only their type and null comparison.
    DefaultKind(&'static str),
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
    Vector3([f32; 3]),
    Ids(Vec<i64>),
    Point(i32, i32),
    Rect(i32, i32, i32, i32),
    Object(Rc<Instance>),
}

pub struct Instance {
    class: Class,
    freed: Cell<bool>,
    resource_name: String,
    graph: Option<std::cell::RefCell<crate::navigation::Graph>>,
    mode: Option<i64>,
    peer: Option<std::cell::RefCell<crate::udp::Peer>>,
}

pub enum Expression {
    Constant(Value),
    Array(Vec<Self>),
    Index(Box<Self>, Box<Self>),
    Local(String),
    Preload(String),
    New(String),
    Builtin(String, Vec<Self>),
    Method(Box<Self>, String, Vec<Self>),
    Binary(Box<Self>, String, Box<Self>),
    Negate(Box<Self>),
}

pub type Locals = HashMap<String, Value>;

impl Expression {
    pub fn compile(expr: Expr) -> Result<Self> {
        Ok(match expr {
            Expr::Array(a) => Self::Array(a.elements().map(Self::compile).collect::<Result<_>>()?),
            Expr::Dict(d) if d.entries().next().is_none() => {
                Self::Constant(Value::DefaultKind("Dictionary"))
            }
            Expr::Paren(p) => Self::compile(p.inner().context("missing expression")?)?,
            Expr::Subscript(s) => Self::Index(
                Box::new(Self::compile(s.base().context("missing array")?)?),
                Box::new(Self::compile(s.index().context("missing index")?)?),
            ),
            Expr::Preload(p) => {
                let Some(Expr::Literal(l)) = p.path() else {
                    bail!("expected path")
                };
                let Some(LiteralValue::String(path)) = l.value() else {
                    bail!("expected string")
                };
                Self::Preload(path)
            }
            Expr::Literal(l) => Self::Constant(match l.value().context("invalid literal")? {
                LiteralValue::Int(i) => Value::Int(i),
                LiteralValue::Float(f) => Value::Float(f),
                LiteralValue::String(s) => Value::Text(s),
                LiteralValue::Bool(b) => Value::Bool(b),
                LiteralValue::Null => Value::Nil,
                LiteralValue::StringName(s) => Value::StringName(s),
                LiteralValue::NodePath(s) => Value::NodePath(s),
            }),
            Expr::Name(n) if n.name().is_some_and(|t| t.text() == "PI") => {
                Self::Constant(Value::Float(std::f64::consts::PI))
            }
            Expr::Name(n) => Self::Local(n.name().context("missing local")?.text().into()),
            Expr::Unary(u)
                if u.operator().is_some_and(|op| op.text() == "-")
                    && let Some(Expr::Literal(l)) = u.operand()
                    && let Some(i) = gdsyntax::literal::int_value(&format!(
                        "-{}",
                        l.syntax().text().to_string().trim()
                    )) =>
            {
                Self::Constant(Value::Int(i))
            }
            Expr::Unary(u) if u.operator().is_some_and(|op| op.text() == "-") => Self::Negate(
                Box::new(Self::compile(u.operand().context("missing operand")?)?),
            ),
            Expr::Binary(b) => Self::Binary(
                Box::new(Self::compile(b.lhs().context("missing lhs")?)?),
                b.operator().context("missing operator")?.text().into(),
                Box::new(Self::compile(b.rhs().context("missing rhs")?)?),
            ),
            Expr::Call(c) if matches!(c.callee(), Some(Expr::Name(_))) => {
                let Some(Expr::Name(n)) = c.callee() else {
                    unreachable!()
                };
                Self::Builtin(
                    n.name().context("missing builtin")?.text().into(),
                    c.arguments().map(Self::compile).collect::<Result<_>>()?,
                )
            }
            Expr::Call(c) => {
                let Some(Expr::Attribute(a)) = c.callee() else {
                    bail!("expected method")
                };
                let base = a.base().context("missing receiver")?;
                let method = a.name().context("missing method")?;
                if matches!(&base,Expr::Name(n) if n.name().is_some_and(|t|t.text()=="ClassDB")) {
                    Self::Builtin(
                        format!("ClassDB.{}", method.text()),
                        c.arguments().map(Self::compile).collect::<Result<_>>()?,
                    )
                } else if method.text() == "new"
                    && c.arguments().next().is_none()
                    && let Expr::Name(n) = &base
                {
                    let name = n.name().context("missing class")?;
                    Class::lookup(name.text())?;
                    Self::New(name.text().into())
                } else {
                    Self::Method(
                        Box::new(Self::compile(base)?),
                        method.text().into(),
                        c.arguments().map(Self::compile).collect::<Result<_>>()?,
                    )
                }
            }
            _ => bail!("unsupported expression {}", expr.syntax()),
        })
    }

    pub fn eval(&self, locals: &Locals) -> Result<Value> {
        use Value::*;
        Ok(match self {
            Self::Constant(v) => v.clone(),
            Self::Array(items) => Array(Rc::new(
                items
                    .iter()
                    .map(|e| e.eval(locals))
                    .collect::<Result<_>>()?,
            )),
            Self::Index(array, index) => {
                let (Array(items), Int(i)) = (array.eval(locals)?, index.eval(locals)?) else {
                    bail!("expected indexed array")
                };
                let i = if i < 0 { items.len() as i64 + i } else { i };
                items
                    .get(usize::try_from(i)?)
                    .context("index out of range")?
                    .clone()
            }
            Self::Preload(path) => locals.get(path).context("unresolved preload")?.clone(),
            Self::Builtin(name, args) => {
                let args = args
                    .iter()
                    .map(|arg| arg.eval(locals))
                    .collect::<Result<Vec<_>>>()?;
                match (name.as_str(), args.as_slice()) {
                    ("Vector3", [Int(x), Int(y), Int(z)]) => {
                        Vector3([*x as f32, *y as f32, *z as f32])
                    }
                    ("maxi", [Int(a), Int(b)]) => Int(*a.max(b)),
                    ("floor", [Float(n)]) => Float(n.floor()),
                    ("Vector2", []) => Point(0, 0),
                    ("Rect2", []) => Rect(0, 0, 0, 0),
                    ("Vector3", []) => Vector3([0.; 3]),
                    ("PackedByteArray", []) => Bytes(Vec::new()),
                    ("PackedInt64Array", []) => Ids(Vec::new()),
                    (kind, []) if let Some(&known) = DEFAULTS.iter().find(|&&k| k == kind) => {
                        DefaultKind(known)
                    }
                    ("Vector2", [Int(x), Int(y)]) => Point((*x).try_into()?, (*y).try_into()?),
                    ("Rect2", [Int(x), Int(y), Int(w), Int(h)]) => Rect(
                        (*x).try_into()?,
                        (*y).try_into()?,
                        (*w).try_into()?,
                        (*h).try_into()?,
                    ),
                    ("mini", [Int(a), Int(b)]) => Int(*a.min(b)),
                    ("str", args) => Text(
                        args.iter()
                            .map(Value::display)
                            .collect::<Result<Vec<_>>>()?
                            .concat(),
                    ),
                    ("ClassDB.class_exists", [Text(class)]) => Bool(Class::lookup(class).is_ok()),
                    ("ClassDB.is_parent_class", [Text(class), Text(base)]) => {
                        Bool(Class::lookup(class)?.inherits(Class::lookup(base)?))
                    }
                    ("var_to_bytes", [Int(n)]) => {
                        let mut bytes = Vec::new();
                        if let Ok(small) = i32::try_from(*n) {
                            bytes.extend(2u32.to_le_bytes());
                            bytes.extend(small.to_le_bytes());
                        } else {
                            bytes.extend(0x10002u32.to_le_bytes());
                            bytes.extend(n.to_le_bytes());
                        }
                        Bytes(bytes)
                    }
                    ("bytes_to_var", [Bytes(bytes)]) => match bytes.as_slice() {
                        [2, 0, 0, 0, tail @ ..] => Int(i32::from_le_bytes(tail.try_into()?).into()),
                        [2, 0, 1, 0, tail @ ..] => Int(i64::from_le_bytes(tail.try_into()?)),
                        _ => bail!("unsupported Variant encoding"),
                    },
                    _ => bail!("unsupported builtin {name}"),
                }
            }
            Self::Local(name) => locals
                .get(name)
                .with_context(|| format!("unknown variable {name}"))?
                .clone(),
            Self::New(name) => Object(Rc::new(Instance {
                class: Class::lookup(name)?,
                graph: (name == "AStar3D").then(Default::default),
                peer: (name == "PacketPeerUDP").then(Default::default),
                mode: (name == "Shader").then_some(0),
                freed: Cell::new(false),
                resource_name: String::new(),
            })),
            Self::Negate(expr) => match expr.eval(locals)? {
                Int(i) => Int(i.wrapping_neg()),
                Float(f) => Float(-f),
                _ => bail!("expected number"),
            },
            Self::Binary(lhs, op, rhs) => match (lhs.eval(locals)?, op.as_str(), rhs.eval(locals)?)
            {
                (Int(a), "+", Int(b)) => Int(a.wrapping_add(b)),
                (Int(a), "-", Int(b)) => Int(a.wrapping_sub(b)),
                (Int(a), "<<", Int(b)) if (0..64).contains(&b) => Int(a << b),
                (Float(a), "-", Int(b)) => Float(a - b as f64),
                (Nil, "==", v) | (v, "==", Nil) => Bool(matches!(v, Nil)),
                (Nil, "!=", v) | (v, "!=", Nil) => Bool(!matches!(v, Nil)),
                (Int(a), "*", Int(b)) => Int(a.wrapping_mul(b)),
                (Int(a), "==", Int(b)) => Bool(a == b),
                (Int(a), ">", Int(b)) => Bool(a > b),
                (Int(a), "<", Int(b)) => Bool(a < b),
                (Text(a), "==", Text(b)) => Bool(a == b),
                (Text(a), "+", Text(b)) => Text(a + &b),
                (Object(a), "==", Object(b)) => Bool(Rc::ptr_eq(&a, &b)),
                _ => bail!("unsupported operands for {op}"),
            },
            Self::Method(receiver, name, args) => {
                let receiver = receiver.eval(locals)?;
                if let Rect(x, y, w, h) = receiver
                    && name == "has_point"
                    && let [arg] = args.as_slice()
                    && let Point(px, py) = arg.eval(locals)?
                {
                    return Ok(Bool(
                        px >= x && py >= y && px < x.saturating_add(w) && py < y.saturating_add(h),
                    ));
                }
                if let Text(action) = &receiver
                    && name == "is_action_pressed"
                    && let [arg] = args.as_slice()
                    && let Text(key) = arg.eval(locals)?
                {
                    return Ok(Bool(*action == key));
                }
                let Object(obj) = receiver else {
                    bail!("expected object")
                };
                ensure!(!obj.freed.get(), "object was freed");
                let args = args
                    .iter()
                    .map(|arg| arg.eval(locals))
                    .collect::<Result<Vec<_>>>()?;
                match (name.as_str(), args.as_slice()) {
                    ("get_mode", []) => Int(obj.mode.context("expected shader")?),
                    ("add_point", [Int(id), Vector3(p)]) => {
                        obj.graph
                            .as_ref()
                            .context("expected graph")?
                            .borrow_mut()
                            .add(*id, *p)?;
                        Nil
                    }
                    ("connect_points", [Int(a), Int(b), rest @ ..]) => {
                        let both = match rest {
                            [] => true,
                            [Bool(b)] => *b,
                            _ => bail!("expected direction"),
                        };
                        obj.graph
                            .as_ref()
                            .context("expected graph")?
                            .borrow_mut()
                            .connect(*a, *b, both)?;
                        Nil
                    }
                    ("get_id_path", [Int(a), Int(b)]) => Ids(obj
                        .graph
                        .as_ref()
                        .context("expected graph")?
                        .borrow()
                        .path(*a, *b)?),
                    ("free", []) if obj.class == Class::Object => {
                        obj.freed.set(true);
                        Nil
                    }
                    ("get_class", []) => Text(format!("{:?}", obj.class)),
                    ("get_name", []) if obj.class == Class::Resource => {
                        Text(obj.resource_name.clone())
                    }
                    ("is_class", [Text(base)]) => {
                        Bool(Class::lookup(base).is_ok_and(|base| obj.class.inherits(base)))
                    }
                    _ if obj.peer.is_some() => obj
                        .peer
                        .as_ref()
                        .context("missing peer")?
                        .borrow_mut()
                        .call(name, &args)?,
                    _ => bail!("unsupported method {name}"),
                }
            }
        })
    }
}

const DEFAULTS: &[&str] = &[
    "Vector2i",
    "Rect2i",
    "Vector3i",
    "Transform2D",
    "Vector4",
    "Vector4i",
    "Plane",
    "Quaternion",
    "AABB",
    "Basis",
    "Transform3D",
    "Projection",
    "Color",
    "RID",
    "Callable",
    "Signal",
    "PackedInt32Array",
    "PackedFloat32Array",
    "PackedFloat64Array",
    "PackedStringArray",
    "PackedVector2Array",
    "PackedVector3Array",
    "PackedColorArray",
    "PackedVector4Array",
];

impl Value {
    pub fn shader(source: &str) -> Result<Self> {
        let declaration = source.split_once(';').context("missing shader type")?.0;
        let mode = match declaration
            .split_whitespace()
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["shader_type", "spatial"] => 0,
            ["shader_type", "canvas_item"] => 1,
            _ => bail!("unsupported shader declaration"),
        };
        Ok(Self::Object(Rc::new(Instance {
            class: Class::Shader,
            freed: Cell::new(false),
            resource_name: String::new(),
            graph: None,
            mode: Some(mode),
            peer: None,
        })))
    }
    pub fn resource(resource_name: String) -> Self {
        Self::Object(Rc::new(Instance {
            class: Class::Resource,
            graph: None,
            mode: None,
            peer: None,
            freed: Cell::new(false),
            resource_name,
        }))
    }
    pub fn display(&self) -> Result<String> {
        Ok(match self {
            Self::Nil => "<null>".into(),
            Self::Array(_) => bail!("array formatting unsupported"),
            Self::StringName(s) | Self::NodePath(s) => s.clone(),
            Self::DefaultKind(kind) => bail!("{kind} formatting unsupported"),
            Self::Bool(b) => b.to_string(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => format!("{f:?}"),
            Self::Text(s) => s.clone(),
            Self::Bytes(b) => format!("{b:?}"),
            Self::Ids(ids) => format!("{ids:?}"),
            Self::Vector3(v) => format!("({:?}, {:?}, {:?})", v[0], v[1], v[2]),
            Self::Point(..) | Self::Rect(..) => bail!("geometry formatting unsupported"),
            Self::Object(_) => bail!("object formatting unsupported"),
        })
    }
}

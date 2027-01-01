use anyhow::{Context, Result, bail, ensure};
use gdsyntax::{ast::Expr, literal::LiteralValue};
use std::{cell::Cell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Class {
    Object,
    RefCounted,
    Resource,
}

impl Class {
    fn lookup(name: &str) -> Result<Self> {
        match name {
            "Object" => Ok(Self::Object),
            "RefCounted" => Ok(Self::RefCounted),
            "Resource" => Ok(Self::Resource),
            _ => bail!("unsupported class {name}"),
        }
    }

    fn inherits(self, base: Self) -> bool {
        self == base || base == Self::Object || (self == Self::Resource && base == Self::RefCounted)
    }
}

#[derive(Clone)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
    Point(i32, i32),
    Rect(i32, i32, i32, i32),
    Object(Rc<Instance>),
}

pub struct Instance {
    class: Class,
    freed: Cell<bool>,
    resource_name: String,
}

pub enum Expression {
    Constant(Value),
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
                _ => bail!("unsupported literal"),
            }),
            Expr::Name(n) => Self::Local(n.name().context("missing local")?.text().into()),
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
            Self::Preload(path) => locals.get(path).context("unresolved preload")?.clone(),
            Self::Builtin(name, args) => {
                let args = args
                    .iter()
                    .map(|arg| arg.eval(locals))
                    .collect::<Result<Vec<_>>>()?;
                match (name.as_str(), args.as_slice()) {
                    ("maxi", [Int(a), Int(b)]) => Int(*a.max(b)),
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
                    _ => bail!("unsupported method {name}"),
                }
            }
        })
    }
}

impl Value {
    pub fn resource(resource_name: String) -> Self {
        Self::Object(Rc::new(Instance {
            class: Class::Resource,
            freed: Cell::new(false),
            resource_name,
        }))
    }
    pub fn display(&self) -> Result<String> {
        Ok(match self {
            Self::Nil => "<null>".into(),
            Self::Bool(b) => b.to_string(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => format!("{f:?}"),
            Self::Text(s) => s.clone(),
            Self::Bytes(b) => format!("{b:?}"),
            Self::Point(..) | Self::Rect(..) => bail!("geometry formatting unsupported"),
            Self::Object(_) => bail!("object formatting unsupported"),
        })
    }
}

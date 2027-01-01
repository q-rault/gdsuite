use anyhow::{Context, Result, bail, ensure};
use gdsyntax::{
    ast::{self, AstNode, Expr, Member, Stmt},
    literal::LiteralValue,
};

use crate::Position;
use crate::value::Expression;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Script {
    pub resources: crate::value::Locals,
    pub methods: HashMap<String, Vec<Instruction>>,
    pub signals: HashSet<String>,
}

pub enum Instruction {
    Let(String, Expression),
    Assign(String, Expression),
    Evaluate(Expression),
    Print(Vec<Field>),
    Move { relative: bool, value: Position },
    Connect(String, String),
    Emit(String),
    Defer(String),
    Free,
    Reparent(String, bool),
    MoveChild(String, usize),
}

pub enum Field {
    Value(Expression),
    Name,
    Local,
    Global,
    Queued,
    ChildName(usize),
}

// Only one user argument exists in this contract. Resolve this pure read once
// when loading the script, before any node enters the tree.
fn coordinate(expr: &Expr, input: i32) -> Result<i32> {
    let tokens: Vec<_> = ast::code_tokens(expr.syntax()).collect();
    let words: Vec<_> = tokens.iter().map(|t| t.text()).collect();
    match words.as_slice() {
        [
            "OS",
            ".",
            "get_cmdline_user_args",
            "(",
            ")",
            "[",
            "0",
            "]",
            ".",
            "to_int",
            "(",
            ")",
        ] => Ok(input),
        [n] => Ok(n.parse()?),
        ["-", n] => Ok(format!("-{n}").parse()?),
        _ => bail!("unsupported coordinate: {}", expr.syntax()),
    }
}

fn field(expr: Expr) -> Result<Field> {
    if let Expr::Attribute(a) = &expr
        && a.name().is_some_and(|n| n.text() == "name")
        && let Some(Expr::Call(c)) = a.base()
        && named(c.callee(), "get_child")
        && let [index] = c.arguments().collect::<Vec<_>>().as_slice()
    {
        return Ok(Field::ChildName(
            index.syntax().text().to_string().trim().parse()?,
        ));
    }
    if let Expr::Call(c) = &expr
        && named(c.callee(), "is_queued_for_deletion")
        && c.arguments().next().is_none()
    {
        return Ok(Field::Queued);
    }
    if let Expr::Name(name) = &expr {
        match name.name().context("missing property")?.text() {
            "name" => return Ok(Field::Name),
            "position" => return Ok(Field::Local),
            "global_position" => return Ok(Field::Global),
            _ => {}
        }
    }
    Ok(Field::Value(Expression::compile(expr)?))
}

fn named(expr: Option<Expr>, expected: &str) -> bool {
    matches!(expr, Some(Expr::Name(n)) if n.name().is_some_and(|t| t.text() == expected))
}

fn string(expr: &Expr) -> Result<String> {
    if let Expr::Literal(l) = expr
        && let Some(LiteralValue::String(s)) = l.value()
    {
        return Ok(s);
    }
    bail!("expected string literal")
}

fn path(expr: &Expr) -> Result<String> {
    if let Expr::Call(c) = expr
        && named(c.callee(), "get_node")
        && let [arg] = c.arguments().collect::<Vec<_>>().as_slice()
    {
        return string(arg);
    }
    bail!("expected get_node with a relative path")
}

fn instruction(stmt: Stmt, input: i32) -> Result<Instruction> {
    if let Stmt::Var(v) = &stmt {
        ensure!(v.declared_type().is_none(), "typed local unsupported");
        return Ok(Instruction::Let(
            v.name().context("missing local")?.text().into(),
            v.initializer()
                .map(Expression::compile)
                .transpose()?
                .unwrap_or(Expression::Constant(crate::value::Value::Nil)),
        ));
    }
    if let Stmt::Expr(s) = &stmt {
        match s.expr() {
            Some(Expr::Call(c)) if named(c.callee(), "print") => {
                return Ok(Instruction::Print(
                    c.arguments().map(field).collect::<Result<_>>()?,
                ));
            }
            Some(Expr::Call(c)) => {
                let args = c.arguments().collect::<Vec<_>>();
                match (c.callee(), args.as_slice()) {
                    (Some(Expr::Attribute(a)), args) => {
                        let Some(Expr::Name(n)) = a.base() else {
                            bail!("expected signal")
                        };
                        let signal = n.name().context("missing signal")?.text().to_owned();
                        match (a.name().context("missing method")?.text(), args) {
                            ("free" | "close", []) | ("add_point" | "connect_points", _) => {
                                return Ok(Instruction::Evaluate(Expression::compile(
                                    Expr::Call(c),
                                )?));
                            }
                            ("connect", [Expr::Name(method)]) => {
                                return Ok(Instruction::Connect(
                                    signal,
                                    method.name().context("missing callback")?.text().to_owned(),
                                ));
                            }
                            ("emit", []) => return Ok(Instruction::Emit(signal)),
                            _ => {}
                        }
                    }
                    (Some(Expr::Name(n)), args) => {
                        match (n.name().context("missing method")?.text(), args) {
                            ("queue_free", []) => return Ok(Instruction::Free),
                            ("call_deferred", [method]) => {
                                return Ok(Instruction::Defer(string(method)?));
                            }
                            ("move_child", [child, index]) => {
                                return Ok(Instruction::MoveChild(
                                    path(child)?,
                                    index.syntax().text().to_string().trim().parse()?,
                                ));
                            }
                            ("reparent", [parent]) => {
                                return Ok(Instruction::Reparent(path(parent)?, true));
                            }
                            ("reparent", [parent, keep]) => {
                                return Ok(Instruction::Reparent(
                                    path(parent)?,
                                    keep.syntax().text().to_string().trim().parse()?,
                                ));
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            Some(Expr::Assignment(a)) if named(a.target(), "position") => {
                let relative = match a.operator().context("missing operator")?.text() {
                    "=" => false,
                    "+=" => true,
                    op => bail!("unsupported position operator {op}"),
                };
                if let Some(Expr::Call(c)) = a.value()
                    && named(c.callee(), "Vector2")
                    && let [x, y] = c.arguments().collect::<Vec<_>>().as_slice()
                {
                    return Ok(Instruction::Move {
                        relative,
                        value: Position::new(coordinate(x, input)?, coordinate(y, input)?)?,
                    });
                }
            }
            Some(Expr::Assignment(a))
                if a.operator().is_some_and(|op| op.text() == "=")
                    && let Some(Expr::Name(n)) = a.target() =>
            {
                return Ok(Instruction::Assign(
                    n.name().context("missing local")?.text().into(),
                    Expression::compile(a.value().context("missing value")?)?,
                ));
            }
            _ => {}
        }
    }
    bail!("unsupported statement: {}", stmt.syntax())
}

pub fn compile(source: &str, input: i32) -> Result<Script> {
    compile_script(source, input, false)
}

pub fn compile_script(source: &str, input: i32, standalone: bool) -> Result<Script> {
    let tree = gdsyntax::parse(source);
    if let Some(error) = tree.errors().first() {
        bail!("line {}: {}", error.start.line, error.message);
    }
    let file = tree.file();
    ensure!(
        file.class_name().is_none()
            && file.annotations().next().is_none()
            && file.extends().map_or(standalone, |e| e.path().is_none()
                && (e.names().map(|n| n.text().to_owned()).eq(["Node2D"])
                    || e.names().map(|n| n.text().to_owned()).eq(["Node3D"]))),
        "expected extends Node2D or Node3D"
    );
    let mut script = Script::default();
    for member in file.members() {
        if let Member::Signal(s) = &member {
            ensure!(
                s.params().is_none_or(|p| p.params().next().is_none()),
                "signal parameters unsupported"
            );
            ensure!(
                script
                    .signals
                    .insert(s.name().context("missing signal name")?.text().into()),
                "duplicate signal"
            );
            continue;
        }
        let Member::Func(f) = member else {
            bail!("unsupported script member: {}", member.syntax())
        };
        ensure!(
            !f.is_static()
                && f.annotations().next().is_none()
                && f.params()
                    .context("missing parameters")?
                    .params()
                    .next()
                    .is_none()
                && f.return_type().is_none_or(|t| t.text().trim() == "void"),
            "expected instance callback with no parameters and void return"
        );
        let name = f.name().context("missing function name")?;
        ensure!(
            !matches!(name.text(), "_init" | "_process" | "_physics_process"),
            "unsupported callback"
        );
        let mut body = Vec::new();
        let mut locals = HashSet::new();
        for stmt in f.body().context("missing body")?.statements() {
            let op = instruction(stmt, input)?;
            match &op {
                Instruction::Let(name, _) => {
                    ensure!(locals.insert(name.clone()), "duplicate local")
                }
                Instruction::Assign(name, _) => {
                    ensure!(locals.contains(name), "unknown local {name}")
                }
                _ => {}
            }
            body.push(op);
        }
        ensure!(
            script.methods.insert(name.text().into(), body).is_none(),
            "duplicate callback"
        );
    }
    Ok(script)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_code_is_not_silently_skipped() {
        for source in [
            "func _process(delta): print(name)",
            "func _ready(): queue_free(1)",
            "func _ready(): rotation = 1",
            "func _ready(): print(self.scale)",
            "func _ready(): position += Vector2(1 + 1, 0)",
        ] {
            assert!(
                compile(&format!("extends Node2D\n{source}\n"), 0).is_err(),
                "{source}"
            );
        }
    }
}

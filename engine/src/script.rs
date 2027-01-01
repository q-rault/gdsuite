use anyhow::{Context, Result, bail, ensure};
use gdsyntax::{
    ast::{self, AstNode, Expr, Member, Stmt},
    literal::LiteralValue,
};

use crate::Position;

#[derive(Default)]
pub struct Script {
    pub enter: Vec<Instruction>,
    pub ready: Vec<Instruction>,
}

pub enum Instruction {
    Print(Vec<Field>),
    Move { relative: bool, value: Position },
}

pub enum Field {
    Text(String),
    Name,
    Local,
    Global,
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
    if let Expr::Literal(literal) = &expr
        && let Some(LiteralValue::String(text)) = literal.value()
    {
        return Ok(Field::Text(text));
    }
    if let Expr::Name(name) = &expr {
        match name.name().context("missing property")?.text() {
            "name" => return Ok(Field::Name),
            "position" => return Ok(Field::Local),
            "global_position" => return Ok(Field::Global),
            _ => {}
        }
    }
    bail!("unsupported print argument: {}", expr.syntax())
}

fn named(expr: Option<Expr>, expected: &str) -> bool {
    matches!(expr, Some(Expr::Name(n)) if n.name().is_some_and(|t| t.text() == expected))
}

fn instruction(stmt: Stmt, input: i32) -> Result<Instruction> {
    if let Stmt::Expr(s) = &stmt {
        match s.expr() {
            Some(Expr::Call(c)) if named(c.callee(), "print") => {
                return Ok(Instruction::Print(
                    c.arguments().map(field).collect::<Result<_>>()?,
                ));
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
            _ => {}
        }
    }
    bail!("unsupported statement: {}", stmt.syntax())
}

pub fn compile(source: &str, input: i32) -> Result<Script> {
    let tree = gdsyntax::parse(source);
    if let Some(error) = tree.errors().first() {
        bail!("line {}: {}", error.start.line, error.message);
    }
    let file = tree.file();
    ensure!(
        file.class_name().is_none()
            && file.annotations().next().is_none()
            && file.extends().is_some_and(
                |e| e.path().is_none() && e.names().map(|n| n.text().to_owned()).eq(["Node2D"])
            ),
        "expected extends Node2D"
    );
    let mut script = Script::default();
    for member in file.members() {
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
        let body = match f.name().context("missing function name")?.text() {
            "_enter_tree" => &mut script.enter,
            "_ready" => &mut script.ready,
            name => bail!("unsupported callback {name}"),
        };
        ensure!(body.is_empty(), "duplicate callback");
        for stmt in f.body().context("missing body")?.statements() {
            body.push(instruction(stmt, input)?);
        }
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
            "func _ready(): queue_free()",
            "func _ready(): rotation = 1",
            "func _ready(): print(scale)",
            "func _ready(): position += Vector2(1 + 1, 0)",
        ] {
            assert!(
                compile(&format!("extends Node2D\n{source}\n"), 0).is_err(),
                "{source}"
            );
        }
    }
}

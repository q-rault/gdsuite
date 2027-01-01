mod project;
mod script;

use anyhow::{Result, bail, ensure};
use script::{Field, Instruction, Script};
use std::{
    env,
    io::{self, Write},
    path::Path,
    rc::Rc,
};

#[derive(Clone, Copy, Default)]
struct Position(i32, i32);

impl Position {
    fn new(x: i32, y: i32) -> Result<Self> {
        ensure!(
            x.unsigned_abs() <= 99999 && y.unsigned_abs() <= 99999,
            "coordinate outside supported range"
        );
        Ok(Self(x, y))
    }

    fn translated(self, offset: Self) -> Result<Self> {
        Self::new(self.0 + offset.0, self.1 + offset.1)
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "({}.0, {}.0)", self.0, self.1)
    }
}

#[derive(Default)]
struct Node {
    name: String,
    children: Vec<usize>,
    position: Position,
    script: Rc<Script>,
}

enum Event {
    Enter,
    Ready,
}

fn run(nodes: &mut [Node], out: &mut impl Write) -> Result<()> {
    // Collect postorder during entry, then drain it after the entire tree
    // has entered. Reversing preorder would also reverse sibling order.
    let mut ready = Vec::new();
    let mut pending = vec![(0, Event::Enter, Position::default())];
    while let Some((id, event, parent)) = pending.pop() {
        if matches!(event, Event::Ready) {
            ready.push((id, parent));
            continue;
        }
        let node = &mut nodes[id];
        node.execute(Event::Enter, parent, out)?;
        // Only self writes are allowed. The parent's translation stays
        // fixed until all its children finish their ready callbacks.
        let global = parent.translated(node.position)?;
        pending.push((id, Event::Ready, parent));
        pending.extend(
            node.children
                .iter()
                .rev()
                .map(|&child| (child, Event::Enter, global)),
        );
    }
    for (id, parent) in ready {
        nodes[id].execute(Event::Ready, parent, out)?;
    }
    Ok(())
}

impl Node {
    fn execute(&mut self, event: Event, parent: Position, out: &mut impl Write) -> Result<()> {
        let body = match event {
            Event::Enter => &self.script.enter,
            Event::Ready => &self.script.ready,
        };
        for instruction in body {
            match instruction {
                Instruction::Move { relative, value } => {
                    self.position = if *relative {
                        self.position.translated(*value)?
                    } else {
                        *value
                    };
                }
                Instruction::Print(fields) => {
                    for field in fields {
                        match field {
                            Field::Name => write!(out, "{}", self.name)?,
                            Field::Text(s) => write!(out, "{s}")?,
                            Field::Local => write!(out, "{}", self.position)?,
                            Field::Global => write!(out, "{}", parent.translated(self.position)?)?,
                        }
                    }
                    writeln!(out)?;
                }
            }
        }
        Ok(())
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [flag, path, separator, input] = args.as_slice() else {
        bail!("usage: gdsuite-engine --path PROJECT -- INTEGER");
    };
    ensure!(
        flag == "--path" && separator == "--",
        "expected --path PROJECT -- INTEGER"
    );
    let mut nodes = project::load(Path::new(path), input.to_string_lossy().parse()?)?;
    run(&mut nodes, &mut io::stdout().lock())
}

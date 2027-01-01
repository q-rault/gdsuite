use crate::{Field, Instruction, Node, Position};

use anyhow::{Context, Result, ensure};
use std::{collections::VecDeque, io::Write};

struct Tree<'a, W> {
    nodes: &'a mut [Node],
    out: &'a mut W,
    deferred: VecDeque<(usize, String)>,
    deletion: VecDeque<usize>,
    alive: Vec<bool>,
    dispatches: usize,
}

pub fn run(nodes: &mut [Node], out: &mut impl Write) -> Result<()> {
    for node in nodes.iter_mut() {
        node.order.clone_from(&node.children)
    }
    let mut tree = Tree {
        alive: vec![true; nodes.len()],
        nodes,
        out,
        deferred: VecDeque::new(),
        deletion: VecDeque::new(),
        dispatches: 0,
    };
    tree.lifecycle(0, "_enter_tree")?;
    tree.lifecycle(0, "_ready")?;
    while let Some((id, method)) = tree.deferred.pop_front() {
        tree.call(id, &method, 0)?;
    }
    while let Some(id) = tree.deletion.pop_front() {
        if tree.alive[id] {
            tree.lifecycle(id, "_exit_tree")?;
            tree.detach(id);
            for child in tree.walk(id, false) {
                tree.alive[child] = false;
            }
        }
    }
    if tree.alive[0] {
        tree.lifecycle(0, "_exit_tree")?;
    }
    Ok(())
}

impl<W: Write> Tree<'_, W> {
    // The pinned oracle visits children in insertion order for tree
    // notifications even when move_child changes the indexed order.
    fn walk(&self, root: usize, reverse_children: bool) -> Vec<usize> {
        let mut stack = vec![root];
        let mut ids = Vec::new();
        while let Some(id) = stack.pop() {
            ids.push(id);
            let children = &self.nodes[id].children;
            if reverse_children {
                stack.extend(children)
            } else {
                stack.extend(children.iter().rev())
            }
        }
        ids
    }

    fn lifecycle(&mut self, root: usize, event: &str) -> Result<()> {
        let mut ids = self.walk(root, event == "_ready");
        if event != "_enter_tree" {
            ids.reverse();
        }
        for id in ids {
            if self.nodes[id].script.methods.contains_key(event) {
                self.call(id, event, 0)?;
            }
        }
        Ok(())
    }

    fn global(&self, id: usize) -> Result<Position> {
        let mut ancestors = Vec::new();
        let mut current = Some(id);
        while let Some(i) = current {
            ancestors.push(i);
            current = self.nodes[i].parent;
        }
        ancestors
            .into_iter()
            .rev()
            .try_fold(Position::default(), |p, i| {
                p.translated(self.nodes[i].position)
            })
    }

    fn resolve(&self, mut id: usize, path: &str) -> Result<usize> {
        for part in path.split('/') {
            id = match part {
                "." => id,
                ".." => self.nodes[id].parent.context("above scene root")?,
                name => *self.nodes[id]
                    .children
                    .iter()
                    .find(|&&i| self.nodes[i].name == name)
                    .with_context(|| format!("unknown node {path}"))?,
            };
        }
        Ok(id)
    }

    fn detach(&mut self, id: usize) {
        if let Some(parent) = self.nodes[id].parent.take() {
            let node = &mut self.nodes[parent];
            node.children.retain(|&child| child != id);
            node.order.retain(|&child| child != id);
        }
    }

    fn reparent(&mut self, id: usize, parent: usize, keep: bool) -> Result<()> {
        ensure!(
            id != 0 && !self.walk(id, false).contains(&parent),
            "invalid reparent"
        );
        if self.nodes[id].parent == Some(parent) {
            return Ok(());
        }
        ensure!(
            !self.nodes[parent]
                .children
                .iter()
                .any(|&i| self.nodes[i].name == self.nodes[id].name),
            "duplicate child name"
        );
        let before = self.global(id)?;
        self.lifecycle(id, "_exit_tree")?;
        self.detach(id);
        self.nodes[id].parent = Some(parent);
        self.nodes[parent].children.push(id);
        self.nodes[parent].order.push(id);
        self.lifecycle(id, "_enter_tree")?;
        if keep {
            let p = self.global(parent)?;
            self.nodes[id].position = Position::new(before.0 - p.0, before.1 - p.1)?;
        }
        Ok(())
    }

    fn call(&mut self, id: usize, method: &str, depth: usize) -> Result<()> {
        self.dispatches += 1;
        ensure!(
            depth < 32 && self.dispatches <= 100000,
            "callback limit exceeded"
        );
        let script = self.nodes[id].script.clone();
        let body = script
            .methods
            .get(method)
            .with_context(|| format!("missing method {method}"))?;
        let mut locals = script.resources.clone();
        for instruction in body {
            match instruction {
                Instruction::Let(name, expr) => {
                    let value = expr.eval(&locals)?;
                    ensure!(
                        locals.insert(name.clone(), value).is_none(),
                        "duplicate local"
                    );
                }
                Instruction::Assign(name, expr) => {
                    let value = expr.eval(&locals)?;
                    *locals.get_mut(name).context("unknown local")? = value;
                }
                Instruction::Evaluate(expr) => {
                    expr.eval(&locals)?;
                }
                Instruction::Move { relative, value } => {
                    ensure!(self.nodes[id].spatial.is_none(), "3D writes unsupported");
                    let p = &mut self.nodes[id].position;
                    *p = if *relative {
                        p.translated(*value)?
                    } else {
                        *value
                    };
                }
                Instruction::Print(fields) => {
                    let node = &self.nodes[id];
                    for field in fields {
                        match field {
                            Field::Name => write!(self.out, "{}", node.name)?,
                            Field::Value(expr) => {
                                write!(self.out, "{}", expr.eval(&locals)?.display()?)?
                            }
                            Field::Local | Field::Global if node.spatial.is_some() => {
                                let mut xyz = [0i32; 3];
                                let mut current = Some(id);
                                while let Some(i) = current {
                                    for (target, offset) in xyz
                                        .iter_mut()
                                        .zip(self.nodes[i].spatial.context("expected Node3D")?)
                                    {
                                        *target = target
                                            .checked_add(offset)
                                            .context("translation overflow")?;
                                        ensure!(
                                            target.unsigned_abs() <= 99999,
                                            "translation outside supported range"
                                        );
                                    }
                                    current = if matches!(field, Field::Global) {
                                        self.nodes[i].parent
                                    } else {
                                        None
                                    };
                                }
                                write!(self.out, "({}.0, {}.0, {}.0)", xyz[0], xyz[1], xyz[2])?;
                            }
                            Field::Local => write!(self.out, "{}", node.position)?,
                            Field::Global => write!(self.out, "{}", self.global(id)?)?,
                            Field::Queued => write!(self.out, "{}", node.queued)?,
                            Field::ChildName(index) => write!(
                                self.out,
                                "{}",
                                self.nodes
                                    [*node.order.get(*index).context("invalid child index")?]
                                .name
                            )?,
                        }
                    }
                    writeln!(self.out)?;
                }
                Instruction::Free => {
                    if !self.nodes[id].queued {
                        self.nodes[id].queued = true;
                        self.deletion.push_back(id);
                    }
                }
                Instruction::Defer(name) => self.deferred.push_back((id, name.clone())),
                Instruction::Connect(signal, name) => {
                    ensure!(
                        script.signals.contains(signal) && script.methods.contains_key(name),
                        "unknown signal or method"
                    );
                    let slots = self.nodes[id]
                        .connections
                        .entry(signal.clone())
                        .or_default();
                    ensure!(!slots.contains(name), "duplicate connection");
                    slots.push(name.clone());
                }
                Instruction::Emit(signal) => {
                    ensure!(script.signals.contains(signal), "unknown signal");
                    if let Some(slots) = self.nodes[id].connections.get(signal).cloned() {
                        for slot in slots {
                            self.call(id, &slot, depth + 1)?;
                        }
                    }
                }
                Instruction::MoveChild(path, index) => {
                    let child = self.resolve(id, path)?;
                    let order = &mut self.nodes[id].order;
                    let old = order
                        .iter()
                        .position(|&i| i == child)
                        .context("not a direct child")?;
                    ensure!(*index < order.len(), "invalid child index");
                    order.remove(old);
                    order.insert(*index, child);
                }
                Instruction::Reparent(path, keep) => {
                    ensure!(self.nodes[id].spatial.is_none(), "3D reparent unsupported");
                    ensure!(
                        depth == 0 && !matches!(method, "_enter_tree" | "_exit_tree" | "_ready"),
                        "reparent requires a deferred method"
                    );
                    self.reparent(id, self.resolve(id, path)?, *keep)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn execute(source: &str) -> Result<String> {
        let mut script = crate::script::compile_script(source, 0, true)?;
        let test = script.methods.remove("test").context("missing test")?;
        script.methods.insert("_ready".into(), test);
        let mut output = Vec::new();
        run(
            &mut [Node {
                script: script.into(),
                ..Default::default()
            }],
            &mut output,
        )?;
        Ok(String::from_utf8(output)?)
    }

    mod upstream {
        use super::*;

        macro_rules! cases{
            ($($name:ident),*)=>{$(
                #[test]
                fn $name()->Result<()>{
                    let source=include_str!(concat!("../conformance/upstream/",stringify!($name),".gd"));
                    let expected=include_str!(concat!("../conformance/upstream/",stringify!($name),".out"));
                    assert_eq!(format!("GDTEST_OK\n{}", execute(source)?),expected.replace("\r\n","\n"));
                    Ok(())
                }
            )*}
        }
        cases!(
            object_constructor,
            number_separators,
            number_literals_with_sign,
            compare_builtin_equals_null,
            compare_null_equals_builtin,
            compare_builtin_not_equals_null,
            compare_null_not_equals_builtin
        );
    }

    /// Lists the tests of GODOT_TESTS, Godot's GDScript tests, whose whole
    /// output matches, for conformance/coverage.py.
    #[test]
    #[ignore = "needs Godot's GDScript tests"]
    fn godot_test_coverage() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var("GODOT_TESTS")?);
        let mut folders = vec![root.clone()];
        let mut passed = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder)? {
                let path = entry?.path();
                let script = path.with_extension("gd");
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "out") && script.is_file() {
                    let expected = std::fs::read_to_string(&path)?.replace("\r\n", "\n");
                    let source = std::fs::read_to_string(script)?;
                    let output = std::panic::catch_unwind(|| execute(&source));
                    if let Ok(Ok(output)) = output
                        && format!("GDTEST_OK\n{output}") == expected
                    {
                        let name = path.strip_prefix(&root)?.with_extension("");
                        passed.push(name.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        std::fs::write(std::env::var("GODOT_TESTS_REPORT")?, passed.join("\n"))?;
        Ok(())
    }

    #[test]
    fn aliases_observe_explicit_free_and_reference_counted_objects_reject_it() {
        for source in [
            "func test():\n\tvar a = Object.new()\n\tvar b = a\n\ta.free()\n\tprint(b.get_class())\n",
            "func test():\n\tvar a = Resource.new()\n\ta.free()\n",
        ] {
            assert!(execute(source).is_err());
        }
    }
}

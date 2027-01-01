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
        for instruction in body {
            match instruction {
                Instruction::Move { relative, value } => {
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
                            Field::Text(s) => write!(self.out, "{s}")?,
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

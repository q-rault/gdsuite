//! What a PackedScene holds: `SceneState`, in `scene/resources/packed_scene.cpp`.
//! Nodes name each other, their properties and their values by number.
use super::value::{Dict, Value, array, packed_ints, text};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use std::{cell::RefCell, rc::Rc};

/// A node given by its path, in place of its number. The same bit is set on
/// the scene of a node that is only a placeholder, and on the name of a
/// property that holds a node.
pub const FLAG: i64 = 1 << 30;
pub const ID: i64 = (1 << 24) - 1;
/// The type of a node that another scene makes.
pub const INSTANTIATED: i64 = 0x7FFF_FFFF;
const NAME_BITS: u32 = 18;
/// What a connection that a scene holds always has.
pub const PERSIST: i64 = 2;

#[derive(Default)]
pub struct State {
    pub names: Vec<Rc<str>>,
    pub variants: Vec<Value>,
    pub nodes: Vec<Node>,
    /// The number each node keeps when it is renamed or moved.
    pub ids: RefCell<Vec<i64>>,
    pub links: Vec<Link>,
    /// The nodes of other scenes, and those numbers on the way to each.
    pub node_paths: Vec<Rc<str>>,
    pub id_paths: Vec<Vec<i64>>,
    pub editable: Vec<Rc<str>>,
    /// The scene that the root inherits.
    pub base: Option<i64>,
}

pub struct Node {
    pub parent: i64,
    pub owner: i64,
    pub class: i64,
    pub name: i64,
    pub instance: i64,
    pub index: i64,
    pub properties: Vec<(i64, i64)>,
    pub groups: Vec<i64>,
}

pub struct Link {
    pub from: i64,
    pub to: i64,
    pub signal: i64,
    pub method: i64,
    pub flags: i64,
    pub binds: Vec<i64>,
    pub unbinds: i64,
}

/// The numbers of a bundled scene, one after the other.
struct Numbers(std::vec::IntoIter<Value>);
impl Numbers {
    fn next(&mut self) -> Result<i64> {
        self.0.next().context("the scene is truncated")?.to_int()
    }
    /// A list that its length precedes.
    fn list<V>(&mut self, mut read: impl FnMut(&mut Self) -> Result<V>) -> Result<Vec<V>> {
        let count = usize::try_from(self.next()?)?;
        ensure!(count <= self.0.len(), "the scene is truncated");
        (0..count).map(|_| read(self)).collect()
    }
}

/// `NodePath::simplified`, for a path without a property.
pub fn simplified(path: &str) -> String {
    let mut parts: Vec<&str> = path.split('/').collect();
    let mut i = 0;
    while i < parts.len() && parts.len() > 1 {
        if parts[i] == "." {
            parts.remove(i);
        } else if i > 0 && parts[i] == ".." && !matches!(parts[i - 1], "." | ".." | "") {
            parts.drain(i - 1..=i);
            i -= 1;
            if parts.is_empty() {
                parts.push(".");
            }
        } else {
            i += 1;
        }
    }
    parts.join("/")
}

fn of<V>(items: &[V], index: i64) -> Result<&V> {
    let found = usize::try_from(index).ok().and_then(|i| items.get(i));
    found.with_context(|| format!("the scene has no item {index}"))
}

impl State {
    /// Reads what a PackedScene keeps in `_bundled`.
    pub fn read(bundle: &Value) -> Result<Self> {
        let Value::Dict(fields) = bundle else {
            bail!("expected a dictionary in _bundled")
        };
        let field = |name: &str| fields.get(&text(name));
        let number = |name: &str, default: Option<i64>| match field(name) {
            Some(v) => v.to_int(),
            None => default.with_context(|| format!("the scene has no {name}")),
        };
        let list = |name: &str| match field(name) {
            Some(v) => v
                .items()
                .with_context(|| format!("expected a list in {name}")),
            None => Ok(vec![]),
        };
        let texts = |name: &str| -> Result<Vec<Rc<str>>> {
            list(name)?.iter().map(Value::to_text).collect()
        };
        let integers =
            |items: Vec<Value>| -> Result<Vec<i64>> { items.iter().map(Value::to_int).collect() };
        let version = number("version", Some(1))?;
        ensure!(
            (1..=3).contains(&version),
            "the version {version} of scenes is unsupported"
        );
        let mut numbers = Numbers(list("nodes")?.into_iter());
        let nodes = (0..number("node_count", None)?)
            .map(|_| {
                let (parent, owner) = (numbers.next()?, numbers.next()?);
                let (class, name) = (numbers.next()?, numbers.next()? as u32);
                Ok(Node {
                    parent,
                    owner,
                    class,
                    name: i64::from(name & ((1 << NAME_BITS) - 1)),
                    index: i64::from(name >> NAME_BITS) - 1,
                    instance: numbers.next()?,
                    properties: numbers.list(|n| Ok((n.next()?, n.next()?)))?,
                    groups: numbers.list(Numbers::next)?,
                })
            })
            .collect::<Result<_>>()?;
        let mut numbers = Numbers(list("conns")?.into_iter());
        let links = (0..number("conn_count", None)?)
            .map(|_| {
                Ok(Link {
                    from: numbers.next()?,
                    to: numbers.next()?,
                    signal: numbers.next()?,
                    method: numbers.next()?,
                    flags: numbers.next()?,
                    binds: numbers.list(Numbers::next)?,
                    unbinds: match version {
                        3 => numbers.next()?,
                        _ => 0,
                    },
                })
            })
            .collect::<Result<_>>()?;
        let base = number("base_scene", Some(-1))?;
        Ok(Self {
            names: texts("names")?,
            variants: list("variants")?,
            nodes,
            ids: integers(list("node_ids")?)?.into(),
            links,
            node_paths: texts("node_paths")?,
            id_paths: (list("id_paths")?.into_iter())
                .map(|path| integers(path.items().context("expected a list in id_paths")?))
                .collect::<Result<_>>()?,
            editable: texts("editable_instances")?,
            base: (base >= 0).then_some(base),
        })
    }

    /// `_bundled`.
    pub fn bundle(&self) -> Result<Value> {
        let integers = |items: Vec<i64>| packed_ints(T::PackedInt32Array, items);
        let count = |len: usize| Value::Int(len as i64);
        let paths = |paths: &[Rc<str>]| array(paths.iter().cloned().map(Value::Path).collect());
        let mut nodes = vec![];
        for node in &self.nodes {
            let index = match node.index {
                index if index < (1 << (32 - NAME_BITS)) - 1 => index + 1,
                _ => 0,
            };
            let name = node.name as u32 | (index as u32) << NAME_BITS;
            let name = i64::from(name as i32);
            nodes.extend([node.parent, node.owner, node.class, name, node.instance]);
            nodes.push(node.properties.len() as i64);
            nodes.extend(
                node.properties
                    .iter()
                    .flat_map(|(name, value)| [name, value]),
            );
            nodes.push(node.groups.len() as i64);
            nodes.extend(&node.groups);
        }
        let mut links = vec![];
        for link in &self.links {
            links.extend([link.from, link.to, link.signal, link.method, link.flags]);
            links.push(link.binds.len() as i64);
            links.extend(&link.binds);
            links.push(link.unbinds);
        }
        let names: Vec<_> = self.names.iter().cloned().map(Value::Str).collect();
        let id_paths = self.id_paths.iter().cloned().map(integers);
        let dict = Dict::default();
        for (name, value) in [
            ("names", array(names).cast(T::PackedStringArray)?),
            ("variants", array(self.variants.clone())),
            ("node_count", count(self.nodes.len())),
            ("nodes", integers(nodes)),
            ("node_ids", integers(self.ids.borrow().clone())),
            ("conn_count", count(self.links.len())),
            ("conns", integers(links)),
            ("node_paths", paths(&self.node_paths)),
            ("id_paths", array(id_paths.collect())),
            ("editable_instances", paths(&self.editable)),
        ] {
            dict.set(text(name), value)?;
        }
        if let Some(base) = self.base {
            dict.set(text("base_scene"), Value::Int(base))?;
        }
        dict.set(text("version"), Value::Int(3))?;
        Ok(Value::Dict(dict.into()))
    }

    // ---- As a text file fills it: nothing is shared ----

    pub fn add_name(&mut self, name: impl Into<Rc<str>>) -> i64 {
        self.names.push(name.into());
        self.names.len() as i64 - 1
    }
    pub fn add_value(&mut self, value: Value) -> i64 {
        self.variants.push(value);
        self.variants.len() as i64 - 1
    }
    pub fn add_path(&mut self, path: impl Into<Rc<str>>, ids: Vec<i64>) -> i64 {
        self.node_paths.push(path.into());
        self.id_paths.push(ids);
        (self.node_paths.len() as i64 - 1) | FLAG
    }

    // ---- What the numbers stand for ----

    pub fn name(&self, index: i64) -> Result<Rc<str>> {
        of(&self.names, index).cloned()
    }
    pub fn value(&self, index: i64) -> Result<Value> {
        of(&self.variants, index).cloned()
    }

    /// The path of a node, which a flag gives in place of its number.
    pub fn path(&self, id: i64) -> Result<String> {
        if id & FLAG != 0 {
            return Ok(of(&self.node_paths, id & ID)?.to_string());
        }
        let node = of(&self.nodes, id)?;
        Ok(match self.parent(node)? {
            None => ".".into(),
            Some(parent) => format!("{parent}/{}", self.name(node.name)?),
        })
    }
    /// The path of the parent of a node, which the root doesn't have.
    pub fn parent(&self, node: &Node) -> Result<Option<String>> {
        if node.parent < 0 {
            return Ok(None);
        }
        // Only a node before this one can be its parent.
        let known = node.parent & FLAG != 0
            || usize::try_from(node.parent)
                .ok()
                .and_then(|i| self.nodes.get(i))
                .is_some_and(|parent| (parent as *const Node) < node as *const Node);
        ensure!(known, "unknown node {}", node.parent);
        self.path(node.parent).map(Some)
    }
    /// The numbers on the way to a node given by its path.
    pub fn ids_to(&self, id: i64) -> &[i64] {
        let known = (id >= 0 && id & FLAG != 0).then_some((id & ID) as usize);
        let found = known.and_then(|i| self.id_paths.get(i));
        found.map_or(&[], Vec::as_slice)
    }

    /// The value that holds the scene a node comes from.
    pub fn instance(&self, node: &Node) -> Result<Option<Value>> {
        let base = self.base.filter(|_| node.parent < 0);
        match node.instance {
            ..0 => base.map(|base| self.value(base)).transpose(),
            instance if instance & FLAG != 0 => Ok(None),
            instance => self.value(instance).map(Some),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_simplified_as_godot_does() {
        for (path, expected) in [
            (".", "."),
            ("./A/B", "A/B"),
            ("A/./B", "A/B"),
            ("A/../B", "B"),
            ("A/..", "."),
            ("../A", "../A"),
        ] {
            assert_eq!(simplified(path), expected, "{path}");
        }
    }
}

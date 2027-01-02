//! `PackedScene.pack`: what `SceneState` keeps of a node and of those it owns,
//! in `scene/resources/packed_scene.cpp`.
use super::{
    faults::{refused, report},
    members::hint,
    object::Obj,
    random::Random,
    resource::Scene,
    saver::{Stored, stored},
    state::{FLAG, INSTANTIATED, Link, Node, PERSIST, State},
    value::{Callable, Dict, Key, Value, array},
    vm,
};
use anyhow::{Result, bail};
use gdanalyzer::types::VariantType as T;
use indexmap::IndexMap;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

const INVALID_PARAMETER: i64 = 31;
const CANT_OPEN: i64 = 19;
/// A connection that the scene below makes too.
const INHERITED: i64 = 32;
/// The parent of a node whose parent isn't in the scene.
const NOT_SAVED: i64 = -1;

struct Packer {
    root: Obj,
    state: State,
    names: HashMap<Rc<str>, i64>,
    variants: HashMap<(T, Key), i64>,
    /// The number of each node in the scene.
    nodes: HashMap<u64, i64>,
    /// The others that the scene refers to.
    others: IndexMap<u64, Obj>,
    ids: HashSet<i64>,
}

/// A new scene with a node and those it owns, and the error if there is one.
pub fn pack(root: &Value) -> Result<(Scene, i64)> {
    let root = match root {
        Value::Object(root) if root.is_node() && !root.freed.get() => root.clone(),
        _ => {
            let condition = "Parameter \"p_scene\" is null.";
            return refused((Scene::default(), INVALID_PARAMETER), condition, "");
        }
    };
    let mut packer = Packer {
        root: root.clone(),
        state: State::default(),
        names: HashMap::new(),
        variants: HashMap::new(),
        nodes: HashMap::new(),
        others: IndexMap::new(),
        ids: HashSet::new(),
    };
    if !packer.node(&root, NOT_SAVED)? {
        let condition = "Method/function failed. Returning: err";
        return refused((Scene::default(), CANT_OPEN), condition, "");
    }
    packer.connections(&root)?;
    for other in packer.others.values() {
        let path = root.path_to(other)?;
        packer.state.add_path(path, ids_to(&root, other));
    }
    Ok((Scene::new(packer.state)?, 0))
}

/// The numbers of the nodes on the way from the root to a node, through those
/// that own each other, if all have one.
fn ids_to(root: &Obj, node: &Obj) -> Vec<i64> {
    let mut ids = vec![];
    let mut next = Some(node.clone());
    while let Some(node) = next {
        match node.data().unique_id.get() {
            0 => break,
            id => ids.push(id),
        }
        next = node.owner();
        if next.as_ref().is_some_and(|owner| owner.is(root)) {
            ids.reverse();
            return ids;
        }
    }
    vec![]
}

/// `ResourceUID.create_id`. It leaves the random numbers of scripts alone.
fn new_id() -> i64 {
    thread_local! {
        static RANDOM: RefCell<Option<Random>> = const { RefCell::new(None) };
    }
    RANDOM.with(|random| {
        let mut random = random.borrow_mut();
        let random = random.get_or_insert_with(|| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            Random::new(now.map_or(1, |now| now.as_nanos() as u64))
        });
        i64::from(random.bits() & 0x7FFF_FFFF).max(1)
    })
}

/// `PropertyUtils::is_property_value_different`.
fn is_different(value: &Value, default: &Value) -> bool {
    if let (Value::Float(a), Value::Float(b)) = (value, default) {
        let (a, b) = (*a as f32, *b as f32);
        let tolerance = (0.00001 * a.abs()).max(0.00001);
        return !(a == b || (a - b).abs() < tolerance);
    }
    match (value, default) {
        (Value::Nil | Value::Empty(T::Object), Value::Nil | Value::Empty(T::Object)) => false,
        _ => !value.identical(default),
    }
}

fn is_local(resource: &Value) -> bool {
    matches!(resource, Value::Object(o) if o.is_native("Resource")
        && o.kept_property("resource_local_to_scene").is_some_and(|v| v.truthy()))
}

/// Whether the elements that `PROPERTY_HINT_TYPE_STRING` describes are nodes:
/// `24/34:Node`.
fn holds_nodes(described: &str) -> Result<bool> {
    let kind = described.split(':').next().unwrap_or_default();
    Ok(kind == format!("{}/{}", T::Object as i64, hint("NODE_TYPE")?))
}

impl Packer {
    fn name(&mut self, name: &str) -> i64 {
        if let Some(known) = self.names.get(name) {
            return *known;
        }
        let index = self.state.add_name(name);
        self.names.insert(name.into(), index);
        index
    }
    fn value(&mut self, value: Value) -> i64 {
        let key = (value.kind(), value.key());
        if let Some(known) = self.variants.get(&key) {
            return *known;
        }
        let index = self.state.add_value(value);
        self.variants.insert(key, index);
        index
    }
    /// How the scene names a node that it has, or the path of another one.
    fn place(&mut self, node: &Obj) -> i64 {
        if let Some(known) = self.nodes.get(&node.id) {
            return *known;
        }
        let (index, _) = self.others.insert_full(node.id, node.clone());
        index as i64 | FLAG
    }

    fn owns(&self, node: &Obj) -> bool {
        node.owner().is_some_and(|owner| owner.is(&self.root))
    }
    /// Whether the scene keeps the changes of the instance that owns a node.
    fn edits_owner(&self, node: &Obj) -> bool {
        node.owner()
            .is_some_and(|owner| self.root.is_editable(&owner))
    }

    /// `_parse_node`. Tells whether the scene of an instance was found.
    fn node(&mut self, node: &Obj, parent: i64) -> Result<bool> {
        let root = self.root.clone();
        let is_root = node.is(&root);
        let owned = self.owns(node);
        if !is_root && !owned && !self.edits_owner(node) {
            return Ok(true);
        }
        let scene = node.data().scene_path.borrow().clone();
        let mut in_instance = !is_root && !scene.is_empty() && root.is_editable(node);
        if in_instance {
            self.state.editable.push(root.path_to(node)?.into());
        } else if let Some(owner) = node.owner() {
            in_instance = root.is_ancestor_of(&owner) && root.is_editable(&owner);
        }

        let name = self.name(&node.node_name());
        let is_near = |parent: Obj| parent.is(&root) || self.owns(&parent);
        let index = match node.index() {
            Some(index) if !is_root && !(owned && node.parent().is_some_and(is_near)) => {
                index as i64
            }
            _ => -1,
        };
        let mut instance = -1;
        if owned && !scene.is_empty() {
            let scene = vm::load_or_null(&scene)?;
            if !scene.truthy() {
                return Ok(false);
            }
            instance = self.value(scene);
        }
        let mut properties = vec![];
        for property in stored(node)? {
            if let Some((value, is_node)) = self.property(node, &property)? {
                let name = self.name(&property.name) | if is_node { FLAG } else { 0 };
                properties.push((name, self.value(value)));
            }
        }
        let groups = node.data().groups.borrow().clone();
        let groups: Vec<_> = (groups.iter())
            .filter(|(_, persistent)| **persistent)
            .map(|(group, _)| self.name(group))
            .collect();
        let class = match in_instance {
            true => INSTANTIATED,
            false => self.name(&node.native),
        };

        let mut number = NOT_SAVED;
        let saved = is_root || owned;
        if saved || !properties.is_empty() || !groups.is_empty() {
            number = self.state.nodes.len() as i64;
            self.nodes.insert(node.id, number);
            let parent = match node.parent() {
                Some(above) if parent == NOT_SAVED && !is_root => self.place(&above),
                _ => parent,
            };
            let mut id = node.data().unique_id.get();
            if saved && (id == 0 || self.ids.contains(&id)) {
                while id == 0 || self.ids.contains(&id) {
                    id = new_id();
                }
                node.data().unique_id.set(id);
            }
            self.ids.insert(id);
            self.state.ids.get_mut().push(id);
            self.state.nodes.push(Node {
                parent,
                owner: if owned { 0 } else { -1 },
                class,
                name,
                instance,
                index,
                properties,
                groups,
            });
        }
        for child in node.children() {
            if !self.node(&child, number)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The value the scene keeps for a property, if it keeps one, and whether
    /// it stands for nodes by their paths.
    fn property(&self, node: &Obj, property: &Stored) -> Result<Option<(Value, bool)>> {
        let path = |value: &Value| match value {
            Value::Object(o) if o.is_node() && !o.freed.get() => {
                node.path_to(o).map(|path| Value::Path(path.into()))
            }
            _ => Ok(value.clone()),
        };
        let mut value = property.value.clone();
        let mut is_node = false;
        let describes = property.hint == hint("TYPE_STRING")?;
        if property.kind == T::Object as i64 && property.hint == hint("NODE_TYPE")? {
            value = path(&value)?;
            if value.kind() != T::NodePath {
                return Ok(None);
            }
            is_node = true;
        } else if let Value::Array(items) = &value
            && describes
            && holds_nodes(&property.hint_string)?
        {
            let items = items.items.borrow().clone();
            value = array(items.iter().map(path).collect::<Result<_>>()?);
            is_node = true;
        } else if let Value::Dict(dict) = &value
            && describes
            && let Some((key, item)) = property.hint_string.split_once(';')
        {
            let (keys, items) = (holds_nodes(key)?, holds_nodes(item)?);
            if keys || items {
                let paths = Dict::default();
                for (key, item) in dict.map.borrow().values() {
                    let key = if keys { path(key)? } else { key.clone() };
                    paths.set(key, if items { path(item)? } else { item.clone() })?;
                }
                value = Value::Dict(paths.into());
                is_node = true;
            }
        }
        if let Some(default) = &property.default
            && !is_different(&value, default)
        {
            let has_local = match &value {
                Value::Array(a) => a.items.borrow().iter().any(is_local),
                Value::Dict(d) => {
                    let map = d.map.borrow();
                    map.values()
                        .any(|(key, item)| is_local(key) || is_local(item))
                }
                _ => false,
            };
            if !has_local {
                return Ok(None);
            }
        }
        Ok(Some((value, is_node)))
    }

    /// `_parse_connections`.
    fn connections(&mut self, node: &Obj) -> Result<()> {
        if !node.is(&self.root)
            && let Some(owner) = node.owner()
            && !owner.is(&self.root)
            && !self.root.is_editable(&owner)
        {
            return Ok(());
        }
        let mut found = vec![];
        for (signal, callable, flags) in node.connections() {
            if flags & PERSIST != 0
                && let Some(target) = Target::of(&callable)?
            {
                found.push((signal, target, flags));
            }
        }
        // `Callable::operator<`.
        found.sort_by_key(|(signal, target, _)| {
            let bound = (target.binds.len(), target.unbinds);
            (signal.clone(), target.kind, target.node.id, bound)
        });
        for (signal, target, flags) in found {
            if common_parent(&target.node, node).is_none() {
                report("Condition \"!common_parent\" is true. Continuing.", "");
                continue;
            }
            let (from, to) = (self.place(node), self.place(&target.node));
            let method = self.name(&target.method);
            let signal = self.name(&signal);
            let binds = target.binds.into_iter().map(|v| self.value(v)).collect();
            self.state.links.push(Link {
                from,
                to,
                signal,
                method,
                flags: flags & !INHERITED,
                binds,
                unbinds: target.unbinds as i64,
            });
        }
        for child in node.children() {
            self.connections(&child)?;
        }
        Ok(())
    }
}

fn common_parent(a: &Obj, b: &Obj) -> Option<Obj> {
    let mut above = Some(a.clone());
    while let Some(node) = above {
        if node.is(b) || node.is_ancestor_of(b) {
            return Some(node);
        }
        above = node.parent();
    }
    None
}

/// What a connection calls.
struct Target {
    node: Obj,
    method: Rc<str>,
    binds: Vec<Value>,
    unbinds: usize,
    /// Calls without arguments of their own go first.
    kind: u8,
}

impl Target {
    /// `None` when it isn't a node.
    fn of(callable: &Value) -> Result<Option<Self>> {
        let Value::Callable(callable) = callable else {
            return Ok(None);
        };
        let (inner, binds, unbinds, kind) = match &**callable {
            Callable::Bind(Value::Callable(inner), binds) => (inner, binds.clone(), 0, 2),
            Callable::Unbind(Value::Callable(inner), unbinds) => match &**inner {
                Callable::Bind(Value::Callable(bound), binds) => {
                    (bound, binds.clone(), *unbinds, 1)
                }
                _ => (inner, vec![], *unbinds, 1),
            },
            _ => (callable, vec![], 0, 0),
        };
        match &**inner {
            Callable::Method(Value::Object(node), method) => Ok(Some(Self {
                node: node.clone(),
                method: method.clone(),
                binds,
                unbinds,
                kind,
            })
            .filter(|target| target.node.is_node() && !target.node.freed.get())),
            Callable::Method(..) => Ok(None),
            _ => bail!(
                "packing a connection to anything but a method, with arguments or not, is \
                 unsupported"
            ),
        }
    }
}

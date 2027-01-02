//! The node tree: entering and leaving it, names, owners, groups, process
//! lists, pause and deletion, in the order `node.cpp` and `scene_tree.cpp`
//! give them.
use super::{
    event::INTERNAL,
    extension,
    faults::{self, failed, refused, report},
    input,
    object::{Native, Obj, WeakObj},
    singletons::ENGINE,
    space::{self, Space2, Space3, Transform2, Transform3},
    system,
    value::{Callable, Value, array, text},
    vm,
    window::Window,
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use indexmap::IndexMap;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};

pub const PREDELETE: i64 = 1;
const PREDELETE_CLEANUP: i64 = 3;
const ENTER_TREE: i64 = 10;
const TRANSFORM_CHANGED: i64 = 2000;
const EXIT_TREE: i64 = 11;
const READY: i64 = 13;
const PAUSED: i64 = 14;
const UNPAUSED: i64 = 15;
const PHYSICS_PROCESS: i64 = 16;
const PROCESS: i64 = 17;
const PARENTED: i64 = 18;
const UNPARENTED: i64 = 19;
const SCENE_INSTANTIATED: i64 = 20;
const PATH_RENAMED: i64 = 23;
const CHILD_ORDER_CHANGED: i64 = 24;
const POST_ENTER_TREE: i64 = 27;
const DISABLED: i64 = 28;
const ENABLED: i64 = 29;
const DRAW: i64 = 30;
const VISIBILITY_CHANGED: i64 = 31;
const ENTER_CANVAS: i64 = 32;
const EXIT_CANVAS: i64 = 33;
const ENTER_WORLD: i64 = 41;
const EXIT_WORLD: i64 = 42;
const VISIBILITY_CHANGED_3D: i64 = 43;
const TRANSLATION_CHANGED: i64 = 2010;

const INHERIT: i64 = 0;
const PAUSABLE: i64 = 1;
const WHEN_PAUSED: i64 = 2;
const ALWAYS: i64 = 3;
const MODE_DISABLED: i64 = 4;

const INPUTS: [&str; 4] = [
    "_input",
    "_shortcut_input",
    "_unhandled_key_input",
    "_unhandled_input",
];

/// The node classes whose behavior exists here. Any other one in a scene is
/// an error instead of a node that does nothing. The root is a Window, but
/// other windows are unsupported.
const CLASSES: [&str; 4] = ["Node", "Node2D", "Node3D", "AudioStreamPlayer2D"];

/// Whether the engine has this class or the one an extension made it from.
fn is_supported(class: &str) -> bool {
    match extension::class(class) {
        Some(class) => is_supported(&class.parent),
        None => CLASSES.contains(&class),
    }
}

pub struct Rect {
    pub at: [i64; 2],
    pub size: [i64; 2],
    pub color: u32,
}

#[derive(Default)]
pub struct NodeData {
    canvas: bool,
    space2: Option<RefCell<Space2>>,
    space3: Option<RefCell<Space3>>,
    /// A CanvasItem's global transform, until something above it moves.
    global: Cell<Option<Transform2>>,
    name: RefCell<Rc<str>>,
    /// In the order of their indices.
    children: RefCell<Vec<Obj>>,
    /// When it was added to its parent: the tree is walked in that order.
    added: Cell<u64>,
    parent: RefCell<Option<WeakObj>>,
    owner: RefCell<Option<WeakObj>>,
    unique: Cell<bool>,
    inside: Cell<bool>,
    ready_notified: Cell<bool>,
    was_ready: Cell<bool>,
    blocked: Cell<u32>,
    /// Whether a scene saves each.
    pub groups: RefCell<IndexMap<Rc<str>, bool>>,
    /// The number that stays when the node is renamed, or nothing.
    pub unique_id: Cell<i64>,
    /// Whether a scene saves the changes of what this instance holds.
    pub editable: Cell<bool>,
    mode: Cell<i64>,
    process_owner: RefCell<Option<WeakObj>>,
    process: Cell<bool>,
    physics: Cell<bool>,
    priority: Cell<i64>,
    physics_priority: Cell<i64>,
    inputs: [Cell<bool>; 4],
    hidden: Cell<bool>,
    parent_visible: Cell<bool>,
    redraw: Cell<bool>,
    /// Whether it is in the list of nodes that moved.
    moved: Cell<bool>,
    drawing: Cell<bool>,
    pub drawn: RefCell<Vec<Rect>>,
    pub stream: RefCell<Value>,
    pub scene_path: RefCell<Rc<str>>,
}

thread_local! {
    /// How many nodes were made and not freed.
    static ALIVE: Cell<usize> = const { Cell::new(0) };
}

/// How many nodes are outside of the tree.
pub fn orphans() -> usize {
    fn count(node: &Obj) -> usize {
        1 + node
            .data()
            .children
            .borrow()
            .iter()
            .map(count)
            .sum::<usize>()
    }
    let inside = vm::tree().map_or(0, |tree| count(&tree.scene_tree().root));
    ALIVE.get().saturating_sub(inside)
}

impl NodeData {
    pub fn new(class: &str) -> Self {
        ALIVE.set(ALIVE.get() + 1);
        Self {
            canvas: vm::inherits(class, "CanvasItem"),
            space2: vm::inherits(class, "Node2D").then(Default::default),
            space3: vm::inherits(class, "Node3D").then(Default::default),
            ..Default::default()
        }
    }
}

pub struct Tree {
    pub root: Obj,
    /// What the root has as a window.
    pub window: Window,
    pub current: RefCell<Option<Obj>>,
    /// The scene to show at the end of this frame, and the one it replaces.
    pending: RefCell<Option<Obj>>,
    previous: RefCell<Option<Obj>>,
    groups: RefCell<IndexMap<Rc<str>, Vec<Obj>>>,
    process: ProcessList,
    physics: ProcessList,
    /// Nodes that left the tree while a list of nodes was being called.
    removed: RefCell<HashSet<u64>>,
    calling: Cell<u32>,
    deleted: RefCell<Vec<Obj>>,
    timers: RefCell<Vec<Obj>>,
    /// Nodes that will hear that their transform changed, the last first.
    moved: RefCell<Vec<Obj>>,
    paused: Cell<bool>,
    /// `auto_accept_quit` and `quit_on_go_back`.
    accepts: [Cell<bool>; 2],
    pub quit: Cell<Option<i32>>,
    pub frame: Cell<i64>,
    pub process_frames: Cell<i64>,
    pub physics_frames: Cell<i64>,
    pub in_physics: Cell<bool>,
    delta: Cell<f64>,
    physics_delta: Cell<f64>,
}

#[derive(Default)]
struct ProcessList {
    nodes: RefCell<Vec<Obj>>,
    unsorted: Cell<bool>,
}

pub struct Timer {
    pub left: Cell<f64>,
    always: bool,
    physics: bool,
    /// Whether `Engine.time_scale` changes nothing for it.
    unscaled: bool,
}

impl Tree {
    pub fn create(accepts: [bool; 2], window: Window) -> Obj {
        let root = Obj::new("Window", None);
        *root.data().name.borrow_mut() = "root".into();
        // The root is never Inherit.
        root.data().mode.set(PAUSABLE);
        let tree = Self {
            root,
            window,
            current: Default::default(),
            pending: Default::default(),
            previous: Default::default(),
            groups: Default::default(),
            process: Default::default(),
            physics: Default::default(),
            removed: Default::default(),
            calling: Cell::new(0),
            deleted: Default::default(),
            timers: Default::default(),
            moved: Default::default(),
            paused: Cell::new(false),
            accepts: accepts.map(Cell::new),
            quit: Cell::new(None),
            frame: Cell::new(0),
            process_frames: Cell::new(0),
            physics_frames: Cell::new(0),
            in_physics: Cell::new(false),
            delta: Cell::new(0.),
            physics_delta: Cell::new(0.),
        };
        Obj::with("SceneTree", None, Native::Tree(tree.into()))
    }

    /// The window asks to close.
    pub fn close(&self) {
        if self.accepts[0].get() && self.quit.get().is_none() {
            self.quit.set(Some(0));
        }
    }
    /// `SceneTree::_notification`: what the system tells it goes to the nodes.
    pub fn system_notification(&self, what: i64) -> Result<()> {
        // From the lack of memory to picture in picture.
        if (2009..=2020).contains(&what) && what != 2018 {
            if let input::APPLICATION_FOCUS_IN | input::APPLICATION_FOCUS_OUT = what {
                input::focus(what == input::APPLICATION_FOCUS_IN)?;
            }
            self.root.propagate(what)?;
        }
        Ok(())
    }

    /// Runs `f` while remembering the nodes that leave the tree.
    fn guarded<R>(&self, f: impl FnOnce() -> Result<R>) -> Result<R> {
        self.calling.set(self.calling.get() + 1);
        let result = f();
        self.calling.set(self.calling.get() - 1);
        if self.calling.get() == 0 {
            self.removed.take();
        }
        result
    }
    fn is_gone(&self, node: &Obj) -> bool {
        node.freed.get() || self.removed.borrow().contains(&node.id)
    }

    fn group(&self, name: &str) -> Vec<Obj> {
        let mut nodes = self.groups.borrow().get(name).cloned().unwrap_or_default();
        nodes.sort_by_cached_key(Obj::position_in_tree);
        nodes
    }

    fn list(&self, physics: bool) -> &ProcessList {
        if physics {
            &self.physics
        } else {
            &self.process
        }
    }

    pub fn start(&self) -> Result<()> {
        self.root.set_inside(true)
    }

    fn flush_deleted(&self) -> Result<()> {
        loop {
            let next = self.deleted.borrow().first().cloned();
            let Some(object) = next else {
                return Ok(());
            };
            if !object.freed.get() {
                object.free()?;
            }
            self.deleted.borrow_mut().remove(0);
        }
    }

    fn call_list(&self, physics: bool) -> Result<()> {
        let list = self.list(physics);
        if list.unsorted.replace(false) {
            let mut nodes = list.nodes.take();
            nodes.sort_by_cached_key(|n| {
                let n_data = n.data();
                let priority = if physics {
                    n_data.physics_priority.get()
                } else {
                    n_data.priority.get()
                };
                (priority, n.position_in_tree())
            });
            *list.nodes.borrow_mut() = nodes;
        }
        let nodes = list.nodes.borrow().clone();
        self.guarded(|| {
            for node in nodes {
                if self.is_gone(&node) || !node.can_process() {
                    continue;
                }
                let (on, what) = if physics {
                    (node.data().physics.get(), PHYSICS_PROCESS)
                } else {
                    (node.data().process.get(), PROCESS)
                };
                if on {
                    node.notification(what)?;
                }
            }
            Ok(())
        })
    }

    fn run_timers(&self, delta: f64, physics: bool) -> Result<()> {
        let timers = self.timers.borrow().clone();
        for timer in timers {
            let Native::Timer(t) = &timer.native_data else {
                continue;
            };
            if (self.paused.get() && !t.always) || t.physics != physics {
                continue;
            }
            let delta = match t.unscaled {
                true => ENGINE.with(|e| e.step.get()),
                false => delta,
            };
            t.left.set(t.left.get() - delta);
            if t.left.get() <= 0. {
                timer.emit("timeout", vec![])?;
                self.timers.borrow_mut().retain(|other| !other.is(&timer));
            }
        }
        Ok(())
    }

    fn end_step(&self, delta: f64, physics: bool) -> Result<()> {
        vm::flush()?;
        if !physics {
            self.flush_moved()?;
        }
        if !physics {
            self.change_scene()?;
        }
        self.run_timers(delta, physics)?;
        self.flush_moved()?;
        self.flush_deleted()
    }

    fn flush_moved(&self) -> Result<()> {
        // One that moves again meanwhile waits for the next time.
        for node in self.moved.take().iter().rev() {
            if node.data().moved.replace(false) {
                node.notification(TRANSFORM_CHANGED)?;
            }
        }
        Ok(())
    }

    fn change_scene(&self) -> Result<()> {
        let Some(next) = self.pending.take() else {
            return Ok(());
        };
        if let Some(previous) = self.previous.take()
            && !previous.freed.get()
        {
            previous.free()?;
        }
        if next.freed.get() {
            report(
                "Scene instance has been freed before becoming the current scene. No current scene \
                 is set.",
                "",
            );
            return Ok(());
        }
        *self.current.borrow_mut() = Some(next.clone());
        self.root.add_child(&next, false)?;
        vm::tree()?.emit("scene_changed", vec![])
    }

    fn change_scene_to(&self, next: Obj) -> Result<Value> {
        if next.is_inside() {
            return refused(
                Value::Int(3),
                "Condition \"node->is_inside_tree()\" is true. Returning: ERR_UNCONFIGURED",
                "The new scene node can't already be inside scene tree.",
            );
        }
        if let Some(pending) = self.pending.take() {
            self.deleted.borrow_mut().push(pending);
        }
        if let Some(current) = self.take_current() {
            *self.previous.borrow_mut() = Some(current.clone());
            // Godot goes on with the change when this is refused.
            self.root.remove_child(&current)?;
        }
        *self.pending.borrow_mut() = Some(next);
        Ok(Value::Int(0))
    }
    fn take_current(&self) -> Option<Obj> {
        self.current.take().filter(|scene| !scene.freed.get())
    }

    /// Returns whether to quit. As in Godot, a `quit()` from the flush that
    /// follows a step only counts after the next one.
    pub fn physics_step(&self, tree: &Obj, delta: f64) -> Result<bool> {
        self.in_physics.set(true);
        self.physics_frames.set(self.physics_frames.get() + 1);
        self.frame.set(self.frame.get() + 1);
        self.flush_moved()?;
        self.physics_delta.set(delta);
        tree.emit("physics_frame", vec![])?;
        self.call_list(true)?;
        self.end_step(delta, true)?;
        let quit = self.quit.get().is_some();
        if !quit {
            vm::flush()?;
        }
        self.in_physics.set(false);
        Ok(quit)
    }

    pub fn process_step(&self, tree: &Obj, delta: f64) -> Result<bool> {
        self.delta.set(delta);
        tree.emit("process_frame", vec![])?;
        vm::flush()?;
        self.flush_moved()?;
        self.call_list(false)?;
        self.end_step(delta, false)?;
        let quit = self.quit.get().is_some();
        vm::flush()?;
        Ok(quit)
    }

    /// Sends an event to the nodes that want this kind, the last in the tree
    /// first, until one handles it.
    pub fn send(&self, kind: usize, event: &Obj) -> Result<()> {
        let is_internal = event.event_int("device")? == INTERNAL;
        let mut nodes = self.nodes();
        nodes.retain(|n| n.data().inputs[kind].get());
        self.guarded(|| {
            for node in nodes.into_iter().rev() {
                if self.window.is_handled() {
                    break;
                }
                if !is_internal && !self.is_gone(&node) && node.can_process() {
                    node.call_virtual(INPUTS[kind], vec![Value::Object(event.clone())])?;
                }
            }
            Ok(())
        })
    }

    /// Every node in tree order.
    pub fn nodes(&self) -> Vec<Obj> {
        let mut nodes = vec![];
        collect(&self.root, &mut nodes);
        nodes
    }

    pub fn finish(&self) -> Result<()> {
        self.flush_deleted()?;
        self.root.set_inside(false)?;
        self.root.after_exit()?;
        self.root.free()?;
        self.flush_deleted()
    }

    /// `SceneTree` methods. `None` when it is not one of these.
    fn call(&self, tree: &Obj, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let group_call = |group: &Value, f: &dyn Fn(&Obj) -> Result<()>| -> Result<Value> {
            self.guarded(|| {
                for node in self.group(&group.to_text()?) {
                    if !self.is_gone(&node) {
                        f(&node)?;
                    }
                }
                Ok(Value::Nil)
            })
        };
        Ok(Some(match (name, args) {
            ("quit", rest @ ([] | [_])) => {
                let code = rest.first().map_or(Ok(0), Value::to_int)?;
                self.quit.set(Some(code as i32));
                Value::Nil
            }
            ("get_frame", []) => Value::Int(self.frame.get()),
            ("get_node_count", []) => Value::Int(self.nodes().len() as i64),
            ("create_timer", [time, rest @ ..]) if rest.len() <= 3 => {
                let flag = |i: usize, default| rest.get(i).map_or(default, Value::truthy);
                let timer = Obj::with(
                    "SceneTreeTimer",
                    None,
                    Native::Timer(Timer {
                        left: Cell::new(time.to_float()?),
                        always: flag(0, true),
                        physics: flag(1, false),
                        unscaled: flag(2, false),
                    }),
                );
                self.timers.borrow_mut().push(timer.clone());
                Value::Object(timer)
            }
            ("has_group", [group]) => Value::Bool(!self.group(&group.to_text()?).is_empty()),
            ("get_nodes_in_group", [group]) => {
                let nodes = self.group(&group.to_text()?);
                array(nodes.into_iter().map(Value::Object).collect())
            }
            ("get_first_node_in_group", [group]) => object(self.group(&group.to_text()?).first()),
            ("get_node_count_in_group", [group]) => {
                Value::Int(self.group(&group.to_text()?).len() as i64)
            }
            ("call_group", [group, method, rest @ ..]) => {
                let method = method.to_text()?;
                group_call(group, &|node| {
                    if node.responds_to(&method) {
                        let receiver = Value::Object(node.clone());
                        let result = vm::call_locked(&receiver, &method, rest.to_vec());
                        faults::or_call_fault(result, |fault| {
                            let callable = Callable::Method(receiver.clone(), method.clone());
                            let why = fault.of_callable(&Value::Callable(callable.into()));
                            let name = node.node_name();
                            report(
                                &format!("Error calling group method on node \"{name}\": {why}."),
                                "",
                            );
                            Value::Nil
                        })?;
                    }
                    Ok(())
                })?
            }
            ("set_group", [group, property, value]) => {
                let property = property.to_text()?;
                group_call(group, &|node| {
                    vm::try_set_member(node, &property, value.clone())
                })?
            }
            ("notify_group", [group, what]) => {
                let what = what.to_int()?;
                group_call(group, &|node| node.user_notification(what))?
            }
            ("queue_delete", [Value::Object(o)]) => {
                self.queue_delete(o);
                Value::Nil
            }
            ("change_scene_to_file", [path]) => self.change_scene_to_file(&path.to_text()?)?,
            ("change_scene_to_packed" | "change_scene_to_node", [next]) if !next.truthy() => {
                let (kind, param) = match name {
                    "change_scene_to_node" => ("node", "p_node"),
                    _ => ("scene", "p_scene"),
                };
                refused(
                    Value::Int(31),
                    &format!("Required object \"{param}\" is null."),
                    &format!(
                        "Can't change to a null {kind}. Use unload_current_scene() if you wish to \
                         unload it."
                    ),
                )?
            }
            ("change_scene_to_packed", [scene]) => self.change_scene_to(instance(scene)?)?,
            ("change_scene_to_node", [Value::Object(node)]) => {
                self.change_scene_to(node.clone())?
            }
            ("reload_current_scene", []) => {
                let current = self.current.borrow().clone().filter(|c| !c.freed.get());
                let Some(current) = current else {
                    return refused(
                        Some(Value::Int(3)),
                        "Parameter \"current_scene\" is null.",
                        "",
                    );
                };
                let path = current.data().scene_path.borrow().clone();
                self.change_scene_to_file(&path)?
            }
            ("unload_current_scene", []) => {
                if let Some(scene) = self.take_current() {
                    scene.free()?;
                }
                Value::Nil
            }
            _ => return property_method(tree, name, args),
        }))
    }

    fn change_scene_to_file(&self, path: &str) -> Result<Value> {
        match vm::load_or_null(path)? {
            Value::Nil | Value::Empty(_) => Ok(Value::Int(19)),
            scene => self.change_scene_to(instance(&scene)?),
        }
    }

    fn queue_delete(&self, object: &Obj) {
        object.queued.set(true);
        self.deleted.borrow_mut().push(object.clone());
    }
}

fn instance(scene: &Value) -> Result<Obj> {
    match vm::call_method(scene, "instantiate", vec![])? {
        Value::Object(node) => Ok(node),
        _ => bail!("expected a scene"),
    }
}

fn collect(node: &Obj, found: &mut Vec<Obj>) {
    found.push(node.clone());
    for child in node.data().children.borrow().iter() {
        collect(child, found);
    }
}

/// Which of `INPUTS` a method like `set_process_input` is about.
fn input_kind(method: &str, prefix: &str) -> Option<usize> {
    let kind = method.strip_prefix(prefix)?;
    INPUTS.iter().position(|input| *input == kind)
}

fn object(o: Option<&Obj>) -> Value {
    o.map_or(Value::Empty(T::Object), |o| Value::Object(o.clone()))
}

/// The accessors every engine property has: `get_x`, `is_x` and `set_x`.
pub fn property_method(obj: &Obj, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let known = |property: &str| {
        vm::native_member(&obj.native, |c| c.property(property).map(|_| ())).is_some()
    };
    match args {
        [] => {
            let property = ["get_", "is_"]
                .iter()
                .find_map(|prefix| name.strip_prefix(prefix).filter(|p| known(p)));
            let property = match property {
                Some(property) => Some(property),
                None => super::classdb::property_of(&obj.native, name, 1)?,
            };
            match property {
                Some(property) => obj.native_property(property),
                None => Ok(None),
            }
        }
        [value] => match name.strip_prefix("set_").filter(|p| known(p)) {
            Some(property) => {
                obj.set_native_property(property, value.clone())?;
                Ok(Some(Value::Nil))
            }
            None => Ok(None),
        },
        _ => Ok(None),
    }
}

/// `increase_numeric_string`.
fn increase(digits: &str) -> String {
    let mut out: Vec<u8> = digits.bytes().collect();
    for digit in out.iter_mut().rev() {
        if *digit != b'9' {
            *digit += 1;
            return String::from_utf8_lossy(&out).into();
        }
        *digit = b'0';
    }
    format!("1{}", String::from_utf8_lossy(&out))
}

impl Obj {
    /// What only nodes have. Callers check the class first.
    pub fn data(&self) -> &NodeData {
        match &self.native_data {
            Native::Node(data) => data,
            _ => unreachable!("{} is not a node", self.native),
        }
    }
    pub fn is_node(&self) -> bool {
        matches!(self.native_data, Native::Node(_))
    }
    pub fn is_canvas(&self) -> bool {
        self.is_node() && self.data().canvas
    }
    pub fn is_inside(&self) -> bool {
        self.data().inside.get()
    }
    pub fn parent(&self) -> Option<Obj> {
        self.data().parent.borrow().as_ref()?.upgrade()
    }
    pub fn owner(&self) -> Option<Obj> {
        self.data().owner.borrow().as_ref()?.upgrade()
    }
    pub fn node_name(&self) -> Rc<str> {
        self.data().name.borrow().clone()
    }
    /// A name as a scene file gives it.
    pub fn name_node(&self, name: &str) {
        *self.data().name.borrow_mut() = name.into();
    }

    /// How errors name a node.
    fn description(&self) -> String {
        match &*self.node_name() {
            _ if self.is_inside() => self.path(),
            "" => self.native.to_string(),
            name => name.into(),
        }
    }

    /// In the order of their indices.
    pub fn children(&self) -> Vec<Obj> {
        self.data().children.borrow().clone()
    }
    fn by_addition(&self) -> Vec<Obj> {
        let mut children = self.data().children.borrow().clone();
        children.sort_by_key(|c| c.data().added.get());
        children
    }
    pub fn index(&self) -> Option<usize> {
        let parent = self.parent()?;
        let children = parent.data().children.borrow();
        children.iter().position(|c| c.is(self))
    }
    /// Orders nodes as the tree shows them: a parent, then its children.
    fn position_in_tree(&self) -> Vec<usize> {
        let mut path = vec![];
        let mut node = Some(self.clone());
        while let Some(n) = node {
            path.extend(n.index());
            node = n.parent();
        }
        path.reverse();
        path
    }
    pub fn is_ancestor_of(&self, node: &Obj) -> bool {
        let mut above = node.parent();
        while let Some(n) = above {
            if n.is(self) {
                return true;
            }
            above = n.parent();
        }
        false
    }

    fn responds_to(&self, method: &str) -> bool {
        self.script_function(method)
            || vm::native_member(&self.native, |c| c.has_method(method).then_some(())).is_some()
    }

    fn call_virtual(&self, name: &str, args: Vec<Value>) -> Result<()> {
        if name == "_ready" {
            vm::make_ready(self)?;
        }
        if self.script_function(name) {
            vm::call_method(&Value::Object(self.clone()), name, args)?;
        } else {
            self.extension_virtual(name, &args)?;
        }
        Ok(())
    }
    /// Whether the script or an extension defines this virtual method.
    fn overrides(&self, method: &str) -> bool {
        self.script_function(method) || self.extension_has(method)
    }

    fn blocking<R>(&self, f: impl FnOnce() -> Result<R>) -> Result<R> {
        let blocked = &self.data().blocked;
        blocked.set(blocked.get() + 1);
        let result = f();
        blocked.set(blocked.get() - 1);
        result
    }

    // ---- Notifications ----

    /// The engine's part, then the script's.
    pub fn notification(&self, what: i64) -> Result<()> {
        if self.is_node() {
            self.native_notification(what)?;
        }
        self.notify(what, false)
    }
    /// The script's part, then the engine's.
    fn notification_reversed(&self, what: i64) -> Result<()> {
        self.notify(what, true)?;
        self.native_notification(what)
    }

    /// `notification()` from a script: only the script's part can run again.
    pub fn user_notification(&self, what: i64) -> Result<()> {
        ensure!(
            !self.is_node()
                || !matches!(
                    what,
                    PREDELETE
                        | ENTER_TREE
                        | EXIT_TREE
                        | READY
                        | PHYSICS_PROCESS
                        | PROCESS
                        | PARENTED
                        | POST_ENTER_TREE
                        | VISIBILITY_CHANGED
                        | VISIBILITY_CHANGED_3D
                        | ENTER_WORLD
                        | EXIT_WORLD
                ),
            "sending the notification {what} by hand is unsupported"
        );
        if let Native::Tree(tree) = &self.native_data {
            tree.system_notification(what)?;
        }
        self.notify(what, false)
    }

    fn native_notification(&self, what: i64) -> Result<()> {
        let data = self.data();
        match what {
            ENTER_TREE => {
                let owner = match data.mode.get() {
                    INHERIT => self
                        .parent()
                        .and_then(|p| p.data().process_owner.borrow().as_ref()?.upgrade()),
                    _ => Some(self.clone()),
                };
                *data.process_owner.borrow_mut() = owner.map(|o| o.downgrade());
                self.join_processing()?;
                if data.canvas {
                    let parent = self.parent().context("a CanvasItem needs a parent")?;
                    data.parent_visible
                        .set(!parent.is_canvas() || parent.is_visible_in_tree());
                    data.global.set(None);
                    self.queue_redraw();
                    self.notification(ENTER_CANVAS)?;
                    if self.is_visible_in_tree() {
                        self.notification(VISIBILITY_CHANGED)?;
                    }
                    data.moved.set(true);
                    let tree = vm::tree()?;
                    tree.scene_tree().moved.borrow_mut().push(self.clone());
                }
                if data.space3.is_some() {
                    self.notification(ENTER_WORLD)?;
                }
            }
            EXIT_TREE => {
                if data.space3.is_some() {
                    self.notification_reversed(EXIT_WORLD)?;
                }
                if data.canvas {
                    data.moved.set(false);
                    let tree = vm::tree()?;
                    let mut moved = tree.scene_tree().moved.borrow_mut();
                    moved.retain(|n| !n.is(self));
                    drop(moved);
                    self.notification_reversed(EXIT_CANVAS)?;
                    data.global.set(None);
                    data.parent_visible.set(false);
                }
                self.leave_processing()?;
                *data.process_owner.borrow_mut() = None;
            }
            PARENTED if data.canvas => self.moved(),
            POST_ENTER_TREE => self.notification(TRANSLATION_CHANGED)?,
            VISIBILITY_CHANGED if data.canvas => self.emit("visibility_changed", vec![])?,
            PROCESS => {
                let delta = vm::tree()?.scene_tree().delta.get();
                self.call_virtual("_process", vec![Value::Float(delta)])?;
            }
            PHYSICS_PROCESS => {
                let delta = vm::tree()?.scene_tree().physics_delta.get();
                self.call_virtual("_physics_process", vec![Value::Float(delta)])?;
            }
            READY => {
                for (input, method) in data.inputs.iter().zip(INPUTS) {
                    if self.overrides(method) {
                        input.set(true);
                    }
                }
                if self.overrides("_process") {
                    self.set_processing(false, true)?;
                }
                if self.overrides("_physics_process") {
                    self.set_processing(true, true)?;
                }
                self.call_virtual("_ready", vec![])?;
            }
            PREDELETE => {
                self.set_owner(None)?;
                let mut below = vec![];
                collect(self, &mut below);
                for node in below {
                    if node.owner().is_some_and(|o| o.is(self)) {
                        *node.data().owner.borrow_mut() = None;
                    }
                }
                if let Some(parent) = self.parent() {
                    parent.remove_child(self)?;
                }
                while let Some(child) = self.by_addition().pop() {
                    child.free()?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn free(&self) -> Result<()> {
        ensure!(!self.freed.get(), "object was already freed");
        ensure!(
            !self.dying.replace(true),
            "the object is already being freed"
        );
        self.notify(PREDELETE, true)?;
        if self.is_node() {
            self.native_notification(PREDELETE)?;
        }
        self.notify(PREDELETE_CLEANUP, true)?;
        self.freed.set(true);
        if self.is_node() {
            ALIVE.set(ALIVE.get() - 1);
        }
        self.release();
        Ok(())
    }

    // ---- Entering and leaving ----

    pub fn set_inside(&self, inside: bool) -> Result<()> {
        let was = self.is_inside();
        if was {
            self.propagate_exit()?;
        }
        if inside {
            self.propagate_enter()?;
            if self.parent().is_none_or(|p| p.data().ready_notified.get()) {
                self.propagate_ready()?;
            }
        }
        if was || inside {
            vm::tree()?.emit("tree_changed", vec![])?;
        }
        Ok(())
    }

    fn propagate_enter(&self) -> Result<()> {
        let data = self.data();
        ensure!(
            is_supported(&self.native) || self.parent().is_none(),
            "the node class {} is unsupported",
            self.native
        );
        data.inside.set(true);
        let tree = vm::tree()?;
        for group in data.groups.borrow().keys() {
            tree.scene_tree().join(group, self);
        }
        self.notification(ENTER_TREE)?;
        self.call_virtual("_enter_tree", vec![])?;
        self.emit("tree_entered", vec![])?;
        let this = || vec![Value::Object(self.clone())];
        tree.emit("node_added", this())?;
        if let Some(parent) = self.parent() {
            parent.emit("child_entered_tree", this())?;
        }
        self.blocking(|| {
            for child in self.by_addition() {
                // One could have been added in _enter_tree.
                if !child.is_inside() {
                    child.propagate_enter()?;
                }
            }
            Ok(())
        })
    }

    fn propagate_ready(&self) -> Result<()> {
        let data = self.data();
        data.ready_notified.set(true);
        self.blocking(|| {
            self.by_addition()
                .iter()
                .try_for_each(Self::propagate_ready)
        })?;
        self.notification(POST_ENTER_TREE)?;
        if !data.was_ready.replace(true) {
            self.notification(READY)?;
            self.emit("ready", vec![])?;
        }
        Ok(())
    }

    fn propagate_exit(&self) -> Result<()> {
        let data = self.data();
        self.blocking(|| {
            self.by_addition()
                .iter()
                .rev()
                .try_for_each(Self::propagate_exit)
        })?;
        self.call_virtual("_exit_tree", vec![])?;
        self.emit("tree_exiting", vec![])?;
        self.notification_reversed(EXIT_TREE)?;
        let object = vm::tree()?;
        let tree = object.scene_tree();
        let this = || vec![Value::Object(self.clone())];
        object.emit("node_removed", this())?;
        if tree.calling.get() > 0 {
            tree.removed.borrow_mut().insert(self.id);
        }
        if let Some(parent) = self.parent() {
            parent.emit("child_exiting_tree", this())?;
        }
        for group in data.groups.borrow().keys() {
            tree.leave(group, self);
        }
        object.emit("tree_changed", vec![])?;
        data.ready_notified.set(false);
        data.inside.set(false);
        Ok(())
    }

    fn after_exit(&self) -> Result<()> {
        if self.owner().is_some_and(|o| !o.is_ancestor_of(self)) {
            *self.data().owner.borrow_mut() = None;
        }
        self.blocking(|| {
            self.by_addition()
                .iter()
                .rev()
                .try_for_each(Self::after_exit)
        })?;
        self.emit("tree_exited", vec![])
    }

    fn named_child(&self, name: &str) -> Option<Obj> {
        let children = self.data().children.borrow();
        children.iter().find(|c| *c.node_name() == *name).cloned()
    }

    /// `_validate_child_name`: a name no other child has.
    fn unique_child_name(&self, child: &Obj, readable: bool) -> Rc<str> {
        let name = child.node_name();
        let taken = |name: &str| self.named_child(name).is_some_and(|c| !c.is(child));
        if !readable {
            if !name.is_empty() && !taken(&name) {
                return name;
            }
            return format!("@{}@{}", child.native, vm::next_name()).into();
        }
        let name = if name.is_empty() {
            child.native.to_string()
        } else {
            name.to_string()
        };
        if !taken(&name) {
            return name.into();
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
        let mut digits = name[base.len()..].to_string();
        if digits.is_empty() {
            digits = "2".into();
        }
        loop {
            let attempt = format!("{base}{digits}");
            if !taken(&attempt) {
                return attempt.into();
            }
            digits = increase(&digits);
        }
    }

    pub fn add_child(&self, child: &Obj, readable: bool) -> Result<()> {
        let (name, here) = (child.node_name(), self.node_name());
        if child.is(self) {
            let why = format!("Can't add child '{name}' to itself.");
            return failed("child == this", &why);
        }
        if let Some(parent) = child.parent() {
            let why = format!(
                "Can't add child '{name}' to '{here}', already has a parent '{}'.",
                parent.node_name()
            );
            return failed("child->data.parent", &why);
        }
        if child.is_ancestor_of(self) {
            let why = format!(
                "Can't add child '{name}' to '{here}' as it would result in a cyclic dependency \
                 since '{name}' is already a parent of '{here}'."
            );
            return failed("child->is_ancestor_of(this)", &why);
        }
        if self.data().blocked.get() > 0 {
            return failed(
                "data.blocked > 0",
                "Parent node is busy setting up children, `add_child()` failed. Consider using \
                 `add_child.call_deferred(child)` instead.",
            );
        }
        let name = self.unique_child_name(child, readable);
        child.name_node(&name);
        self.attach(child)
    }

    /// `_add_child_nocheck`.
    pub fn attach(&self, child: &Obj) -> Result<()> {
        child.data().added.set(vm::next_id());
        *child.data().parent.borrow_mut() = Some(self.downgrade());
        self.data().children.borrow_mut().push(child.clone());
        child.notification(PARENTED)?;
        if self.is_inside() {
            child.set_inside(true)?;
        }
        self.children_changed()
    }

    fn children_changed(&self) -> Result<()> {
        self.notification(CHILD_ORDER_CHANGED)?;
        self.emit("child_order_changed", vec![])
    }

    pub fn remove_child(&self, child: &Obj) -> Result<()> {
        if self.data().blocked.get() > 0 {
            return failed(
                "data.blocked > 0",
                "Parent node is busy adding/removing children, `remove_child()` can't be called at \
                 this time. Consider using `remove_child.call_deferred(child)` instead.",
            );
        }
        if child.parent().is_none_or(|p| !p.is(self)) {
            return failed("child->data.parent != this", "");
        }
        self.blocking(|| {
            if child.is_inside() {
                child.set_inside(false)?;
            }
            child.notification(UNPARENTED)
        })?;
        self.data().children.borrow_mut().retain(|c| !c.is(child));
        *child.data().parent.borrow_mut() = None;
        self.children_changed()?;
        if self.is_inside() {
            child.after_exit()?;
        }
        Ok(())
    }

    pub fn move_child(&self, child: &Obj, index: i64) -> Result<()> {
        let data = self.data();
        if child.parent().is_none_or(|p| !p.is(self)) {
            return failed(
                "child->data.parent != this",
                "Child is not a child of this node.",
            );
        }
        let count = data.children.borrow().len() as i64;
        let to = if index < 0 { index + count } else { index };
        if !(0..=count).contains(&to) {
            return refused(
                (),
                &format!(
                    "Index p_index = {to} is out of bounds ((int)data.children_cache.size() + 1 - \
                     data.internal_children_front_count_cache - \
                     data.internal_children_back_count_cache = {}).",
                    count + 1
                ),
                &format!("Invalid new child index: {to}."),
            );
        }
        if data.blocked.get() > 0 {
            return failed(
                "data.blocked > 0",
                "Parent node is busy setting up children, `move_child()` failed. Consider using \
                 `move_child.call_deferred(child, index)` instead (or `popup.call_deferred()` if \
                 this is from a popup).",
            );
        }
        let to = to.min(count - 1) as usize;
        let from = child.index().context("missing child")?;
        if from == to {
            return Ok(());
        }
        let moved = data.children.borrow_mut().remove(from);
        data.children.borrow_mut().insert(to, moved);
        if self.is_inside() {
            vm::tree()?.emit("tree_changed", vec![])?;
        }
        self.blocking(|| self.children_changed())
    }

    fn reparent(&self, parent: &Obj, keep: bool) -> Result<()> {
        let Some(old) = self.parent() else {
            return refused(
                (),
                "Parameter \"data.parent\" is null.",
                "Node needs a parent to be reparented.",
            );
        };
        let global = match keep {
            true if self.data().space2.is_some() || self.data().space3.is_some() => {
                self.native_property("global_transform")?
            }
            _ => None,
        };
        if !parent.is(&old) {
            if parent.is(self) {
                let why = format!("Can't reparent '{}' to itself.", self.node_name());
                return failed("parent == this", &why);
            }
            let owner = self
                .owner()
                .filter(|o| o.is(parent) || o.is_ancestor_of(parent));
            let mut kept = vec![];
            if let Some(owner) = &owner {
                collect(self, &mut kept);
                kept.retain(|n| n.owner().is_some_and(|o| o.is(owner)));
            }
            old.remove_child(self)?;
            parent.add_child(self, false)?;
            for node in kept {
                node.set_owner(owner.clone())?;
            }
        }
        if let Some(global) = global {
            self.set_native_property("global_transform", global)?;
        }
        Ok(())
    }

    /// Unlike `set_owner`, accepts an owner the node is not under yet.
    pub fn own(&self, owner: &Obj) {
        *self.data().owner.borrow_mut() = Some(owner.downgrade());
    }
    fn set_owner(&self, owner: Option<Obj>) -> Result<()> {
        *self.data().owner.borrow_mut() = None;
        if let Some(owner) = owner {
            if owner.is(self) {
                return failed("p_owner == this", "");
            }
            if !owner.is_ancestor_of(self) {
                return failed(
                    "!owner_valid",
                    "Invalid owner. Owner must be an ancestor in the tree.",
                );
            }
            self.own(&owner);
        }
        Ok(())
    }

    fn rename(&self, name: &str) -> Result<()> {
        if name.is_empty() {
            return failed("p_name.is_empty()", "");
        }
        self.name_node(&name.replace(['.', ':', '@', '/', '"', '%'], "_"));
        if let Some(parent) = self.parent() {
            let name = parent.unique_child_name(self, true);
            self.name_node(&name);
        }
        self.propagate(PATH_RENAMED)?;
        if self.is_inside() {
            self.emit("renamed", vec![])?;
            let tree = vm::tree()?;
            tree.emit("node_renamed", vec![Value::Object(self.clone())])?;
            tree.emit("tree_changed", vec![])?;
        }
        Ok(())
    }

    /// `propagate_notification`.
    fn propagate(&self, what: i64) -> Result<()> {
        self.blocking(|| {
            self.notification(what)?;
            self.by_addition()
                .iter()
                .try_for_each(|c| c.propagate(what))
        })
    }

    // ---- Paths ----

    pub fn node(&self, path: &str) -> Result<Option<Obj>> {
        if path.is_empty() {
            return Ok(None);
        }
        ensure!(
            !path.contains(':'),
            "node paths with properties are unsupported"
        );
        let mut parts = path.split('/').filter(|p| !p.is_empty());
        let mut node = self.clone();
        if path.starts_with('/') {
            if !self.is_inside() {
                return refused(
                    None,
                    "Condition \"!data.tree && p_path.is_absolute()\" is true. Returning: nullptr",
                    "Can't use get_node() with absolute paths from outside the active scene tree.",
                );
            }
            node = vm::tree()?.scene_tree().root.clone();
            if parts.next() != Some(&*node.node_name()) {
                return Ok(None);
            }
        }
        for part in parts {
            let next = match part {
                "." => Some(node.clone()),
                ".." => node.parent(),
                part => match part.strip_prefix('%') {
                    Some(name) => node.unique(name),
                    None => node.named_child(part),
                },
            };
            match next {
                Some(next) => node = next,
                None => return Ok(None),
            }
        }
        Ok(Some(node))
    }

    /// `%Name`: among the nodes this one owns, then among its owner's.
    fn unique(&self, name: &str) -> Option<Obj> {
        [Some(self.clone()), self.owner()]
            .into_iter()
            .flatten()
            .find_map(|owner| {
                let mut below = vec![];
                collect(&owner, &mut below);
                below.into_iter().find(|n| {
                    *n.node_name() == *name
                        && n.data().unique.get()
                        && n.owner().is_some_and(|o| o.is(&owner))
                })
            })
    }

    fn path(&self) -> String {
        let mut path = String::new();
        let mut node = Some(self.clone());
        while let Some(n) = node {
            path = format!("/{}{path}", n.node_name());
            node = n.parent();
        }
        path
    }

    /// `Node.is_editable_instance`.
    pub fn is_editable(&self, child: &Obj) -> bool {
        if !self.is_ancestor_of(child) {
            let code = "Condition \"!is_ancestor_of(p_node)\" is true. Returning: false";
            report(code, "");
            return false;
        }
        child.data().editable.get()
    }

    pub fn path_to(&self, node: &Obj) -> Result<String> {
        if self.is(node) {
            return Ok(".".into());
        }
        let mut up = String::new();
        let mut common = self.clone();
        while !common.is(node) && !common.is_ancestor_of(node) {
            up.push_str("../");
            let Some(parent) = common.parent() else {
                let describe = |n: &Obj| {
                    let outside = if n.is_inside() {
                        ""
                    } else {
                        " (not inside tree)"
                    };
                    n.description() + outside
                };
                let why = format!(
                    "No path can be resolved between the nodes {} and {} as they share no common \
                     ancestor.",
                    describe(self),
                    describe(node)
                );
                return refused(String::new(), "Parameter \"common_parent\" is null.", &why);
            };
            common = parent;
        }
        let mut names = vec![];
        let mut n = node.clone();
        while !n.is(&common) {
            names.push(n.node_name());
            n = n.parent().context("missing parent")?;
        }
        names.reverse();
        let path = up + &names.join("/");
        Ok(path.trim_end_matches('/').into())
    }

    fn find(&self, pattern: &str, recursive: bool, owned: bool, found: &mut Vec<Obj>) {
        for child in self.data().children.borrow().iter() {
            if (!owned || child.owner().is_some())
                && super::strings::matches(&child.node_name(), pattern, false)
            {
                found.push(child.clone());
            }
            if recursive {
                child.find(pattern, recursive, owned, found);
            }
        }
    }

    // ---- Processing ----

    fn can_process_when(&self, paused: bool) -> bool {
        let data = self.data();
        let mode = match data.mode.get() {
            INHERIT => data
                .process_owner
                .borrow()
                .as_ref()
                .and_then(WeakObj::upgrade)
                .map_or(PAUSABLE, |o| o.data().mode.get()),
            mode => mode,
        };
        match mode {
            MODE_DISABLED => false,
            ALWAYS => true,
            WHEN_PAUSED => paused,
            _ => !paused,
        }
    }
    fn can_process(&self) -> bool {
        self.is_inside()
            && vm::tree().is_ok_and(|t| self.can_process_when(t.scene_tree().paused.get()))
    }

    fn leave_processing(&self) -> Result<()> {
        let object = vm::tree()?;
        for list in [&object.scene_tree().process, &object.scene_tree().physics] {
            list.nodes.borrow_mut().retain(|n| !n.is(self));
        }
        Ok(())
    }
    fn join_processing(&self) -> Result<()> {
        let object = vm::tree()?;
        for (on, physics) in [(&self.data().process, false), (&self.data().physics, true)] {
            if on.get() {
                let list = object.scene_tree().list(physics);
                list.nodes.borrow_mut().push(self.clone());
                list.unsorted.set(true);
            }
        }
        Ok(())
    }
    /// Writes what the process lists depend on.
    fn change_processing<V: PartialEq + Copy>(&self, cell: &Cell<V>, value: V) -> Result<()> {
        if cell.get() != value {
            if self.is_inside() {
                self.leave_processing()?;
            }
            cell.set(value);
            if self.is_inside() {
                self.join_processing()?;
            }
        }
        Ok(())
    }
    fn set_processing(&self, physics: bool, on: bool) -> Result<()> {
        let data = self.data();
        self.change_processing(
            if physics {
                &data.physics
            } else {
                &data.process
            },
            on,
        )
    }

    fn set_process_mode(&self, mode: i64) -> Result<()> {
        let data = self.data();
        ensure!(
            (INHERIT..=MODE_DISABLED).contains(&mode),
            "invalid process mode {mode}"
        );
        if data.mode.get() == mode {
            return Ok(());
        }
        if !self.is_inside() {
            data.mode.set(mode);
            return Ok(());
        }
        let enabled = || self.effective_mode() != MODE_DISABLED;
        let (could, was_enabled) = (self.can_process(), enabled());
        let owner = match (mode, self.parent()) {
            (INHERIT, None) => {
                return refused(
                    (),
                    "Method/function failed.",
                    "The root node can't be set to Inherit process mode.",
                );
            }
            (INHERIT, Some(parent)) => {
                let owner = parent.data().process_owner.borrow();
                owner.as_ref().and_then(WeakObj::upgrade)
            }
            _ => Some(self.clone()),
        };
        *data.process_owner.borrow_mut() = owner.as_ref().map(Obj::downgrade);
        data.mode.set(mode);
        let change = |before, after, on, off| match (before, after) {
            (true, false) => Some(off),
            (false, true) => Some(on),
            _ => None,
        };
        let pause = change(could, self.can_process(), UNPAUSED, PAUSED);
        let enable = change(was_enabled, enabled(), ENABLED, DISABLED);
        self.propagate_process_owner(owner.as_ref(), [pause, enable])
    }
    fn effective_mode(&self) -> i64 {
        match self.data().mode.get() {
            INHERIT => self
                .data()
                .process_owner
                .borrow()
                .as_ref()
                .and_then(WeakObj::upgrade)
                .map_or(PAUSABLE, |o| o.data().mode.get()),
            mode => mode,
        }
    }
    fn propagate_process_owner(&self, owner: Option<&Obj>, notes: [Option<i64>; 2]) -> Result<()> {
        *self.data().process_owner.borrow_mut() = owner.map(Obj::downgrade);
        for what in notes.into_iter().flatten() {
            self.notification(what)?;
        }
        self.blocking(|| {
            for child in self.by_addition() {
                if child.data().mode.get() == INHERIT {
                    child.propagate_process_owner(owner, notes)?;
                }
            }
            Ok(())
        })
    }

    fn propagate_pause(&self, paused: bool) -> Result<()> {
        match (
            self.can_process_when(!paused),
            self.can_process_when(paused),
        ) {
            (true, false) => self.notification(PAUSED)?,
            (false, true) => self.notification(UNPAUSED)?,
            _ => {}
        }
        self.blocking(|| {
            self.by_addition()
                .iter()
                .try_for_each(|c| c.propagate_pause(paused))
        })
    }

    // ---- Space ----

    fn parent_canvas(&self) -> Option<Obj> {
        self.parent().filter(Obj::is_canvas)
    }

    /// A CanvasItem moved: what it and those under it cached is wrong.
    fn moved(&self) {
        if self.data().global.take().is_some() {
            for child in self.data().children.borrow().iter() {
                if child.is_canvas() && child.is_inside() {
                    child.moved();
                }
            }
        }
    }

    pub fn global2(&self) -> Transform2 {
        let data = self.data();
        if let Some(known) = data.global.get() {
            return known;
        }
        let local = data
            .space2
            .as_ref()
            .map_or(Transform2::IDENTITY, |s| s.borrow().transform);
        let global = match self.parent_canvas() {
            Some(parent) => parent.global2().times(&local),
            None => local,
        };
        data.global.set(Some(global));
        global
    }

    fn global3(&self) -> Result<Transform3> {
        if !self.is_inside() {
            return refused(
                Transform3::IDENTITY,
                "Condition \"!is_inside_tree()\" is true. Returning: Transform3D()",
                "",
            );
        }
        let local = self
            .data()
            .space3
            .as_ref()
            .context("expected a Node3D")?
            .borrow_mut()
            .local()?;
        Ok(match self.parent_global3()? {
            Some(parent) => parent.times(&local),
            None => local,
        })
    }
    fn parent_global3(&self) -> Result<Option<Transform3>> {
        ensure!(
            self.is_inside(),
            "the parent's transform outside of the tree is unsupported"
        );
        self.parent()
            .filter(|p| p.data().space3.is_some())
            .map(|p| p.global3())
            .transpose()
    }

    // ---- Canvas ----

    pub fn is_visible_in_tree(&self) -> bool {
        !self.data().hidden.get() && self.data().parent_visible.get()
    }
    fn set_visible(&self, visible: bool) -> Result<()> {
        let data = self.data();
        if data.hidden.replace(!visible) != visible {
            return Ok(());
        }
        if !data.parent_visible.get() {
            return self.notification(VISIBILITY_CHANGED);
        }
        self.visibility_changed(visible)
    }
    fn visibility_changed(&self, visible: bool) -> Result<()> {
        self.notification(VISIBILITY_CHANGED)?;
        if visible {
            self.queue_redraw();
        } else {
            self.emit("hidden", vec![])?;
        }
        self.blocking(|| {
            let children = self.data().children.borrow().clone();
            for child in children.iter().filter(|c| c.is_canvas()) {
                child.data().parent_visible.set(visible);
                if !child.data().hidden.get() {
                    child.visibility_changed(visible)?;
                }
            }
            Ok(())
        })
    }

    fn queue_redraw(&self) {
        if self.is_inside() && !self.data().redraw.replace(true) {
            vm::defer(
                Value::Callable(Callable::Redraw(self.clone()).into()),
                vec![],
            );
        }
    }
    pub fn redraw(&self) -> Result<()> {
        let data = self.data();
        if self.is_inside() {
            data.drawn.take();
            if self.is_visible_in_tree() {
                data.drawing.set(true);
                let result = self
                    .notification(DRAW)
                    .and_then(|()| self.emit("draw", vec![]))
                    .and_then(|()| self.call_virtual("_draw", vec![]));
                data.drawing.set(false);
                result?;
            }
        }
        data.redraw.set(false);
        Ok(())
    }

    fn draw_rect(&self, rect: &Value, color: &Value) -> Result<()> {
        if !self.data().drawing.get() {
            return failed(
                "!drawing",
                "Drawing is only allowed inside this node's `_draw()`, functions connected to its \
                 `draw` signal, or when it receives NOTIFICATION_DRAW.",
            );
        }
        let (Value::Math(T::Rect2, r), Value::Math(T::Color, c)) =
            (rect.clone().cast(T::Rect2)?, color.clone().cast(T::Color)?)
        else {
            bail!("expected a Rect2 and a Color")
        };
        // The framebuffer has whole pixels and no blending.
        let whole = |f: f64| {
            ensure!(f.fract() == 0., "draw_rect() needs whole coordinates");
            Ok(f as i64)
        };
        ensure!(
            r[2] >= 0. && r[3] >= 0.,
            "draw_rect() needs a positive size"
        );
        ensure!(c[3] == 1., "draw_rect() needs an opaque color");
        let color = c[..3].iter().fold(0, |rgb, part| {
            (rgb << 8) | (part * 255.).round().clamp(0., 255.) as u32
        });
        self.data().drawn.borrow_mut().push(Rect {
            at: [whole(r[0])?, whole(r[1])?],
            size: [whole(r[2])?, whole(r[3])?],
            color,
        });
        Ok(())
    }

    // ---- What scripts use ----

    /// An engine property of a node. `None` when it isn't handled here.
    pub fn node_property(&self, name: &str) -> Result<Option<Value>> {
        let data = self.data();
        if let Some(space) = &data.space2 {
            let global = name.starts_with("global_").then(|| self.global2());
            if let Some(v) = space.borrow_mut().get(name, global) {
                return Ok(Some(v));
            }
        }
        if let Some(space) = &data.space3 {
            let global = name.starts_with("global_").then(|| self.global3());
            if let Some(v) = space.borrow_mut().get(name, global.transpose()?)? {
                return Ok(Some(v));
            }
        }
        Ok(Some(match name {
            "name" => Value::Name(self.node_name()),
            "owner" => object(self.owner().as_ref()),
            "unique_name_in_owner" => Value::Bool(data.unique.get()),
            "process_mode" => Value::Int(data.mode.get()),
            "process_priority" => Value::Int(data.priority.get()),
            "process_physics_priority" => Value::Int(data.physics_priority.get()),
            "scene_file_path" => text(&*data.scene_path.borrow()),
            "visible" if data.canvas => Value::Bool(!data.hidden.get()),
            "stream" => data.stream.borrow().clone(),
            _ => {
                let tree = self.as_root();
                return Ok(tree.and_then(|tree| tree.scene_tree().window.property(name)));
            }
        }))
    }

    pub fn set_node_property(&self, name: &str, value: &Value) -> Result<bool> {
        let data = self.data();
        if let Some(space) = &data.space2 {
            let parent = self.parent_canvas().map(|p| p.global2());
            if space.borrow_mut().set(name, value, parent)? {
                self.moved();
                return Ok(true);
            }
        }
        if let Some(space) = &data.space3
            && let parent = name.starts_with("global_").then(|| self.parent_global3())
            && space
                .borrow_mut()
                .set(name, value, parent.transpose()?.flatten())?
        {
            return Ok(true);
        }
        match name {
            "name" => self.rename(&value.to_text()?)?,
            "owner" => self.set_owner(match value {
                Value::Object(o) if o.is_node() => Some(o.clone()),
                _ => None,
            })?,
            "unique_name_in_owner" => data.unique.set(value.truthy()),
            "process_mode" => self.set_process_mode(value.to_int()?)?,
            "process_priority" => self.change_processing(&data.priority, value.to_int()?)?,
            "process_physics_priority" => {
                self.change_processing(&data.physics_priority, value.to_int()?)?;
            }
            "scene_file_path" => *data.scene_path.borrow_mut() = value.to_text()?,
            "visible" if data.canvas => self.set_visible(value.truthy())?,
            "stream" => *data.stream.borrow_mut() = value.clone(),
            _ => {
                let tree = self.as_root();
                return Ok(
                    tree.is_some_and(|tree| tree.scene_tree().window.set_property(name, value))
                );
            }
        }
        Ok(true)
    }

    pub fn add_to_group(&self, name: &Value, persistent: bool) -> Result<()> {
        let name = name.to_text()?;
        if name.is_empty() {
            let why = format!(
                "Cannot add node '{}' to a group with an empty name.",
                self.node_name()
            );
            return failed("p_identifier.is_empty()", &why);
        }
        let known = self.data().groups.borrow().contains_key(&name);
        if !known {
            let groups = &self.data().groups;
            groups.borrow_mut().insert(name.clone(), persistent);
            if self.is_inside() {
                vm::tree()?.scene_tree().join(&name, self);
            }
        }
        Ok(())
    }

    /// The methods of nodes. `None` when it isn't one of these.
    pub fn call_node(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let data = self.data();
        let node = |v: &Value| -> Result<Obj> {
            match v {
                Value::Object(o) if o.is_node() => Ok(o.clone()),
                _ => bail!("expected a Node"),
            }
        };
        let needed = match name {
            "add_child" | "remove_child" | "move_child" => "p_child",
            "add_sibling" => "p_sibling",
            "reparent" => "p_parent",
            "is_ancestor_of" | "get_path_to" => "p_node",
            _ => "",
        };
        if !needed.is_empty() && args.first().is_some_and(|v| !v.truthy()) {
            let value = match name {
                "is_ancestor_of" => Value::Bool(false),
                "get_path_to" => Value::Path("".into()),
                _ => Value::Nil,
            };
            let code = format!("Required object \"{needed}\" is null.");
            return refused(Some(value), &code, "");
        }
        let flag = |i: usize, default: bool| args.get(i).map_or(default, Value::truthy);
        let objects = |found: Vec<Obj>| array(found.into_iter().map(Value::Object).collect());
        Ok(Some(match (name, args) {
            ("add_child", [child]) => {
                self.add_child(&node(child)?, false)?;
                Value::Nil
            }
            ("add_child", [child, readable]) => {
                self.add_child(&node(child)?, readable.truthy())?;
                Value::Nil
            }
            ("add_sibling", [sibling, rest @ ..]) if rest.len() <= 1 => {
                let sibling = node(sibling)?;
                if sibling.is(self) {
                    let why = format!("Can't add sibling '{}' to itself.", sibling.node_name());
                    return failed("sibling == this", &why).map(|()| Some(Value::Nil));
                }
                let Some(parent) = self.parent() else {
                    return refused(Some(Value::Nil), "Parameter \"data.parent\" is null.", "");
                };
                if parent.data().blocked.get() > 0 {
                    return failed(
                        "data.parent->data.blocked > 0",
                        "Parent node is busy setting up children, `add_sibling()` failed. Consider \
                         using `add_sibling.call_deferred(sibling)` instead.",
                    )
                    .map(|()| Some(Value::Nil));
                }
                parent.add_child(&sibling, flag(1, false))?;
                // It fails as adding does.
                if sibling.parent().is_some_and(|p| p.is(&parent)) {
                    let index = self.index().context("missing child")?;
                    parent.move_child(&sibling, index as i64 + 1)?;
                }
                Value::Nil
            }
            ("remove_child", [child]) => {
                self.remove_child(&node(child)?)?;
                Value::Nil
            }
            ("move_child", [child, index]) => {
                self.move_child(&node(child)?, index.to_int()?)?;
                Value::Nil
            }
            ("reparent", [parent, ..]) if args.len() <= 2 => {
                self.reparent(&node(parent)?, flag(1, true))?;
                Value::Nil
            }
            ("queue_free", []) => {
                vm::tree()
                    .context("Can't queue free a node when no SceneTree is available.")?
                    .scene_tree()
                    .queue_delete(self);
                Value::Nil
            }
            ("get_parent", []) => object(self.parent().as_ref()),
            ("get_index", []) => Value::Int(self.index().map_or(-1, |i| i as i64)),
            ("get_child_count", []) => Value::Int(data.children.borrow().len() as i64),
            ("get_child", [index]) => {
                let children = data.children.borrow();
                let index = index.to_int()?;
                let at = if index < 0 {
                    index + children.len() as i64
                } else {
                    index
                };
                let child = usize::try_from(at).ok().and_then(|i| children.get(i));
                if child.is_none() {
                    report(
                        &format!(
                            "Index p_index = {at} is out of bounds \
                             ((int)data.children_cache.size() - \
                             data.internal_children_front_count_cache - \
                             data.internal_children_back_count_cache = {}).",
                            children.len()
                        ),
                        "",
                    );
                }
                object(child)
            }
            ("get_children", []) => objects(data.children.borrow().clone()),
            ("get_node", [path]) => {
                let path = path.to_text()?;
                let found = self.node(&path)?;
                if found.is_none() {
                    let from = match path.starts_with('/') {
                        true => "absolute path attempted from",
                        false => "relative to",
                    };
                    report(
                        "Method/function failed. Returning: nullptr",
                        &format!(
                            "Node not found: \"{path}\" ({from} \"{}\").",
                            self.description()
                        ),
                    );
                }
                object(found.as_ref())
            }
            ("get_node_or_null", [path]) => object(self.node(&path.to_text()?)?.as_ref()),
            ("has_node", [path]) => Value::Bool(self.node(&path.to_text()?)?.is_some()),
            ("get_path", []) if !self.is_inside() => refused(
                Value::Path("".into()),
                "Condition \"!is_inside_tree()\" is true. Returning: NodePath()",
                "Cannot get path of node as it is not in a scene tree.",
            )?,
            ("get_path", []) => Value::Path(self.path().into()),
            ("get_path_to", [other]) => Value::Path(self.path_to(&node(other)?)?.into()),
            ("find_child" | "find_children", [pattern, ..])
                if name == "find_child" || args.len() == 1 =>
            {
                let mut found = vec![];
                let pattern = pattern.to_text()?;
                self.find(&pattern, flag(1, true), flag(2, true), &mut found);
                if name == "find_child" {
                    object(found.first())
                } else {
                    objects(found)
                }
            }
            ("is_ancestor_of", [other]) => Value::Bool(self.is_ancestor_of(&node(other)?)),
            ("is_inside_tree", []) => Value::Bool(self.is_inside()),
            ("is_node_ready", []) => Value::Bool(data.was_ready.get()),
            ("request_ready", []) => {
                data.was_ready.set(false);
                Value::Nil
            }
            ("get_tree", []) if !self.is_inside() => {
                refused(object(None), "Parameter \"data.tree\" is null.", "")?
            }
            ("get_tree", []) => Value::Object(vm::tree()?),
            ("propagate_notification", [what]) => {
                let what = what.to_int()?;
                let mut below = vec![];
                collect(self, &mut below);
                for node in below {
                    node.user_notification(what)?;
                }
                Value::Nil
            }
            ("add_to_group", [group, ..]) if args.len() <= 2 => {
                self.add_to_group(group, flag(1, false))?;
                Value::Nil
            }
            ("remove_from_group", [group]) => {
                let group = group.to_text()?;
                if data.groups.borrow_mut().shift_remove(&group).is_some() && self.is_inside() {
                    vm::tree()?.scene_tree().leave(&group, self);
                }
                Value::Nil
            }
            ("is_in_group", [group]) => {
                Value::Bool(data.groups.borrow().contains_key(&*group.to_text()?))
            }
            ("set_editable_instance", [child, on]) => {
                let child = node(child)?;
                if !self.is_ancestor_of(&child) {
                    return failed("!is_ancestor_of(p_node)", "").map(|()| Some(Value::Nil));
                }
                child.data().editable.set(on.truthy());
                Value::Nil
            }
            ("is_editable_instance", [child]) => Value::Bool(match child.truthy() {
                true => self.is_editable(&node(child)?),
                false => false,
            }),
            ("set_process", [on]) => {
                self.set_processing(false, on.truthy())?;
                Value::Nil
            }
            ("set_physics_process", [on]) => {
                self.set_processing(true, on.truthy())?;
                Value::Nil
            }
            ("is_processing", []) => Value::Bool(data.process.get()),
            ("is_physics_processing", []) => Value::Bool(data.physics.get()),
            (_, [on]) if let Some(kind) = input_kind(name, "set_process") => {
                data.inputs[kind].set(on.truthy());
                Value::Nil
            }
            (_, []) if let Some(kind) = input_kind(name, "is_processing") => {
                Value::Bool(data.inputs[kind].get())
            }
            ("can_process", []) => Value::Bool(self.can_process()),
            ("get_process_delta_time" | "get_physics_process_delta_time", [])
                if !self.is_inside() =>
            {
                Value::Float(0.)
            }
            ("get_process_delta_time", []) => Value::Float(vm::tree()?.scene_tree().delta.get()),
            ("get_physics_process_delta_time", []) => {
                Value::Float(vm::tree()?.scene_tree().physics_delta.get())
            }
            ("queue_redraw", []) if data.canvas => {
                self.queue_redraw();
                Value::Nil
            }
            ("show" | "hide", []) if data.canvas => {
                self.set_visible(name == "show")?;
                Value::Nil
            }
            ("is_visible_in_tree", []) if data.canvas => Value::Bool(self.is_visible_in_tree()),
            ("draw_rect", [rect, color]) if data.canvas => {
                self.draw_rect(rect, color)?;
                Value::Nil
            }
            ("translate" | "rotate" | "apply_scale" | "global_translate", [by])
                if data.space2.is_some() =>
            {
                let property = match name {
                    "translate" => "position",
                    "rotate" => "rotation",
                    "apply_scale" => "scale",
                    _ => "global_position",
                };
                let op = if name == "apply_scale" {
                    gdanalyzer::ast::BinaryOp::Multiplication
                } else {
                    gdanalyzer::ast::BinaryOp::Addition
                };
                let old = self.node_property(property)?.context("no property")?;
                self.set_node_property(property, &super::ops::binary(op, &old, by)?)?;
                Value::Nil
            }
            ("to_global", [p]) if data.space2.is_some() => {
                space::vector2(self.global2().apply(space::to_vector2(p)?))
            }
            ("to_local", [p]) if data.space2.is_some() => {
                space::vector2(self.global2().inverse()?.apply(space::to_vector2(p)?))
            }
            ("to_global", [p]) if data.space3.is_some() => {
                space::vector3(self.global3()?.apply(space::to_vector3(p)?))
            }
            ("to_local", [p]) if data.space3.is_some() => {
                space::vector3(self.global3()?.inverse()?.apply(space::to_vector3(p)?))
            }
            ("play", []) if data.stream.borrow().truthy() => {
                system::play_sound(self)?;
                Value::Nil
            }
            _ => {
                if let Some(value) = self.call_in_window(name, args)? {
                    return Ok(Some(value));
                }
                if let Some(tree) = self.as_root()
                    && let Some(value) = tree.scene_tree().window.call(self, name, args)?
                {
                    return Ok(Some(value));
                }
                return property_method(self, name, args);
            }
        }))
    }
    /// The tree that this window is the root of.
    fn as_root(&self) -> Option<Obj> {
        let tree = vm::tree().ok()?;
        tree.scene_tree().root.is(self).then_some(tree)
    }

    pub fn scene_tree(&self) -> &Tree {
        match &self.native_data {
            Native::Tree(tree) => tree,
            _ => unreachable!("{} is not a SceneTree", self.native),
        }
    }

    pub fn tree_property(&self, name: &str) -> Option<Value> {
        let tree = self.scene_tree();
        Some(match name {
            "root" => Value::Object(tree.root.clone()),
            "current_scene" => {
                let current = tree.current.borrow();
                object(current.as_ref().filter(|scene| !scene.freed.get()))
            }
            "paused" => Value::Bool(tree.paused.get()),
            "auto_accept_quit" => Value::Bool(tree.accepts[0].get()),
            "quit_on_go_back" => Value::Bool(tree.accepts[1].get()),
            _ => return None,
        })
    }
    pub fn set_tree_property(&self, name: &str, value: &Value) -> Result<bool> {
        let tree = self.scene_tree();
        match name {
            "paused" => {
                let paused = value.truthy();
                if tree.paused.replace(paused) != paused {
                    tree.root.propagate_pause(paused)?;
                }
            }
            "auto_accept_quit" => tree.accepts[0].set(value.truthy()),
            "quit_on_go_back" => tree.accepts[1].set(value.truthy()),
            "current_scene" => {
                *tree.current.borrow_mut() = match value {
                    Value::Object(o) if o.is_node() => Some(o.clone()),
                    _ => None,
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub fn call_tree(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        self.scene_tree().call(self, name, args)
    }
    pub fn scene_ready(&self) -> Result<()> {
        self.notification(SCENE_INSTANTIATED)
    }
}

impl Tree {
    fn join(&self, group: &Rc<str>, node: &Obj) {
        let mut groups = self.groups.borrow_mut();
        groups.entry(group.clone()).or_default().push(node.clone());
    }
    fn leave(&self, group: &Rc<str>, node: &Obj) {
        if let Some(nodes) = self.groups.borrow_mut().get_mut(group) {
            nodes.retain(|n| !n.is(node));
        }
    }
}

//! The nodes of the running game, as Godot's remote scene tree, and the
//! properties of the chosen one, which can be changed while the game runs.

use super::variant::{self, Value};
use super::{Debugger, Object, Row};
use crate::Workbench;
use crate::inspector::{InputTarget, NumberInput};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How often the tree and the chosen node are read again, as in Godot's settings.
const TREE: Duration = Duration::from_secs(1);
const NODE: Duration = Duration::from_millis(250);
/// The nodes open at first: the root and what it holds.
const OPEN_DEPTH: usize = 2;

const TITLES: i64 = 64 | 128 | 256;
const READ_ONLY: i64 = 1 << 28;
const ENUM: i64 = 2;

/// What is typed in the Débogueur panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    /// A property of an object of the game.
    Property,
    /// An expression to evaluate where the game stopped.
    Expression,
}

/// A property of an object of the game.
#[derive(Clone, Debug)]
pub(super) struct Property {
    /// Godot's whole name, such as `Members/health`.
    pub key: String,
    pub name: String,
    pub value: Value,
    pub class: String,
    /// A heading of the inspector, such as the class that has the next ones.
    pub title: bool,
    editable: bool,
    degrees: bool,
    options: Vec<(i64, String)>,
}

/// The choices of an enum hint: `Off,On,Double:5`.
fn options(hint: &str) -> Vec<(i64, String)> {
    let mut next = 0;
    hint.split(',')
        .map(|option| {
            let (label, value) = match option.rsplit_once(':') {
                Some((label, value)) if value.trim().parse::<i64>().is_ok() => (label, value.trim().parse().unwrap_or(next)),
                _ => (option, next),
            };
            next = value + 1;
            (value, label.trim().to_owned())
        })
        .collect()
}

impl Property {
    /// From `scene:inspect_objects`: the name, type, hint, its text, usage and value.
    pub fn read(sent: &Value) -> Option<Self> {
        let [key, kind, hint, text, usage, value] = sent.items()? else { return None };
        let (key, usage, hint_text) = (key.text()?, usage.int()?, text.text().unwrap_or_default());
        let short = ["Members/", "Constants/", "Node/"].iter().find_map(|group| key.strip_prefix(group)).unwrap_or(key);
        let object = kind.int() == Some(i64::from(variant::OBJECT));
        let class = match value {
            Value::Object(_) => Some(hint_text).filter(|hint| !hint.contains([',', '/'])).unwrap_or_default(),
            Value::Text(..) if object => "Resource",
            _ => "",
        };
        let fixed = object || key == "script" || key.starts_with("Constants/") || key.starts_with("Node/");
        let whole = matches!(value, Value::Int(_));
        Some(Self {
            key: key.into(),
            name: short.into(),
            class: class.into(),
            title: usage & TITLES != 0,
            editable: !fixed && usage & READ_ONLY == 0 && usage & 6 != 0 && editable(value),
            degrees: hint_text.split(',').any(|part| part == "radians_as_degrees" || part == "radians"),
            options: if whole && hint.int() == Some(ENUM) { options(hint_text) } else { Vec::new() },
            value: value.clone(),
        })
    }

    fn turned(&self, turn: fn(f64) -> f64) -> Value {
        match &self.value {
            Value::Float(value) => Value::Float(turn(*value)),
            Value::Numbers(kind, values) => Value::Numbers(*kind, values.iter().map(|value| turn(*value)).collect()),
            value => value.clone(),
        }
    }

    /// The value as its row shows it, when it is not the plain one.
    pub fn shown(&self) -> Option<String> {
        if self.degrees {
            // Without the noise of the conversion: 45, not 45.00000250447816.
            return Some(format!("{}°", self.turned(|value| (value.to_degrees() * 1e3).round() / 1e3)));
        }
        let Value::Int(value) = self.value else { return None };
        self.options.iter().find(|option| option.0 == value).map(|(_, label)| format!("{label} ({value})"))
    }

    pub fn editable(&self) -> bool {
        self.editable
    }

    /// The text its field opens with.
    fn text(&self) -> String {
        match &self.value {
            Value::Text(_, text) => text.clone(),
            value => self.shown().filter(|_| self.degrees).unwrap_or_else(|| value.to_string()),
        }
    }

    fn typed(&self, text: &str) -> Option<Value> {
        if let Some((value, _)) = self.options.iter().find(|(_, label)| label.eq_ignore_ascii_case(text.trim())) {
            return Some(Value::Int(*value));
        }
        let typed = typed(&self.value, text)?;
        Some(if self.degrees { Self { value: typed, ..self.clone() }.turned(f64::to_radians) } else { typed })
    }
}

/// Whether a value is typed on one line. Not a transform, whose text names its axes.
fn editable(value: &Value) -> bool {
    match value {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::Text(..) => true,
        Value::Numbers(kind, _) => matches!(kind, 5..=10 | 12..=16 | 20),
        _ => false,
    }
}

/// The text as a value of the same type: `(1, 2*3)` for a vector, `#ff0000` for a color.
fn typed(like: &Value, text: &str) -> Option<Value> {
    let number = crate::numbers::evaluate;
    match like {
        Value::Bool(_) => match text.trim().to_lowercase().as_str() {
            "true" | "oui" | "1" => Some(Value::Bool(true)),
            "false" | "non" | "0" => Some(Value::Bool(false)),
            _ => None,
        },
        Value::Int(_) => number(text).map(|value| Value::Int(value.round() as i64)),
        Value::Float(_) => number(text).map(Value::Float),
        Value::Text(kind, _) => Some(Value::Text(*kind, text.to_owned())),
        Value::Numbers(20, before) if text.trim().starts_with('#') => {
            let digits = text.trim().trim_start_matches('#');
            if !matches!(digits.len(), 6 | 8) {
                return None;
            }
            let color = u32::from_str_radix(digits.get(..6)?, 16).ok()?;
            let alpha = match digits.get(6..)? {
                "" => *before.get(3)?,
                alpha => f64::from(u8::from_str_radix(alpha, 16).ok()?) / 255.,
            };
            let channel = |shift: u32| f64::from((color >> shift) & 255) / 255.;
            Some(Value::Numbers(20, vec![channel(16), channel(8), channel(0), alpha]))
        }
        Value::Numbers(kind, before) if editable(like) => {
            let text = text.trim().trim_end_matches('°').trim();
            let text = text.strip_prefix('(').and_then(|inside| inside.strip_suffix(')')).unwrap_or(text);
            // A semicolon leaves the comma to the decimals.
            let values: Vec<f64> = text.split(if text.contains(';') { ';' } else { ',' }).map(number).collect::<Option<_>>()?;
            (values.len() == before.len()).then_some(Value::Numbers(*kind, values))
        }
        _ => None,
    }
}

/// A node of the game.
pub(super) struct Node {
    pub id: u64,
    pub name: String,
    /// Its class, or its script when that one has no name.
    pub class: String,
    /// The scene file it is the root of.
    pub scene: String,
    pub depth: usize,
    pub children: usize,
    /// Its own `visible`, for the nodes that have one.
    pub visible: Option<bool>,
}

/// The nodes of `scene:scene_tree`, a flat list in the order of the tree.
fn nodes(data: &[Value]) -> Vec<Node> {
    let mut nodes = Vec::new();
    // The nodes still to come at each depth.
    let mut left: Vec<i64> = Vec::new();
    for [children, name, class, id, scene, flags] in data.as_chunks::<6>().0 {
        let (Some(children), Some(id)) = (children.int(), id.int()) else { return nodes };
        while left.last() == Some(&0) {
            left.pop();
        }
        if let Some(left) = left.last_mut() {
            *left -= 1;
        }
        let text = |value: &Value| value.text().unwrap_or_default().to_owned();
        let flags = flags.int().unwrap_or_default();
        nodes.push(Node {
            id: id as u64,
            name: text(name),
            class: text(class),
            scene: text(scene),
            depth: left.len(),
            children: children.max(0) as usize,
            visible: (flags & 2 != 0).then_some(flags & 4 != 0),
        });
        left.push(children);
    }
    nodes
}

#[derive(Default)]
pub(super) struct Game {
    pub nodes: Vec<Node>,
    /// The nodes the user opened or closed, over what is open at first.
    pub folds: HashMap<u64, bool>,
    pub chosen: Option<u64>,
    tree_asked: Option<Instant>,
    node_asked: Option<Instant>,
    /// The property being typed: its object and its whole name.
    pub editing: Option<(u64, String)>,
    pub scroll: gpui::UniformListScrollHandle,
    pub properties: gpui::UniformListScrollHandle,
}

impl Game {
    pub fn receive(&mut self, data: &[Value]) {
        self.nodes = nodes(data);
        self.tree_asked = Some(Instant::now());
    }

    pub fn opened(&self, node: &Node) -> bool {
        node.children > 0 && self.folds.get(&node.id).copied().unwrap_or(node.depth < OPEN_DEPTH)
    }

    /// The nodes to show, without those of a closed one.
    pub fn shown(&self) -> Vec<&Node> {
        let mut closed = usize::MAX;
        self.nodes
            .iter()
            .filter(|node| {
                if node.depth > closed {
                    return false;
                }
                closed = if self.opened(node) { usize::MAX } else { node.depth };
                true
            })
            .collect()
    }

    pub fn chosen(&self) -> Option<&Node> {
        self.chosen.and_then(|id| self.nodes.iter().find(|node| node.id == id))
    }

    /// The path of a node from the root of the game.
    pub fn path(&self, id: u64) -> String {
        let Some(at) = self.nodes.iter().position(|node| node.id == id) else { return String::new() };
        let mut names = vec![self.nodes[at].name.as_str()];
        let mut depth = self.nodes[at].depth;
        for node in self.nodes[..at].iter().rev() {
            if node.depth < depth {
                depth = node.depth;
                names.push(&node.name);
            }
        }
        names.reverse();
        format!("/{}", names.join("/"))
    }
}

/// Whether enough time passed to ask again.
fn due(asked: &mut Option<Instant>, every: Duration) -> bool {
    let due = asked.is_none_or(|asked| asked.elapsed() >= every);
    if due {
        *asked = Some(Instant::now());
    }
    due
}

impl Debugger {
    /// The properties of the chosen node, and the open objects still to ask for.
    pub(super) fn remote_rows(&self) -> (Vec<Row>, Vec<u64>) {
        let (mut rows, mut missing) = (Vec::new(), Vec::new());
        let Some(id) = self.game.chosen else { return (rows, missing) };
        match self.objects.get(&id) {
            Some(Object::Known { properties, .. }) => {
                for property in properties {
                    if property.title {
                        // The inspector's groups have no property of their own to show here.
                        if !property.name.is_empty() {
                            rows.push(Row { name: property.name.clone(), path: format!("node/#{}", property.name), ..Row::default() });
                        }
                        continue;
                    }
                    self.property_row(&mut rows, &mut missing, 1, format!("node/{}", property.key), id, property);
                }
            }
            Some(Object::Gone) => rows.push(Row { depth: 1, text: "Ce nœud n’existe plus.".into(), ..Row::default() }),
            _ => missing.push(id),
        }
        (rows, missing)
    }

    /// Reads the tree and the chosen node again while they are shown.
    pub(super) fn refresh_game(&mut self) {
        if due(&mut self.game.tree_asked, TREE) {
            self.send("scene:request_scene_tree", Vec::new());
        }
        if self.game.chosen.is_some() && due(&mut self.game.node_asked, NODE) {
            // An open object of the node too: its values change as well.
            let open = self.remote_rows().0.into_iter().filter(|row| row.open).filter_map(|row| row.object);
            for id in open.chain(self.game.chosen).collect::<Vec<_>>() {
                if !matches!(self.objects.get(&id), Some(Object::Gone)) {
                    self.inspect(id);
                }
            }
        }
    }

    pub(super) fn choose_node(&mut self, id: u64) {
        self.game.chosen = Some(id);
        self.game.editing = None;
        self.game.node_asked = None;
        self.refresh_game();
    }

    pub(super) fn property(&self, id: u64, key: &str) -> Option<&Property> {
        match self.objects.get(&id)? {
            Object::Known { properties, .. } => properties.iter().find(|property| property.key == key && !property.title),
            _ => None,
        }
    }

    fn set_property(&mut self, id: u64, key: &str, value: Value) -> bool {
        let sent = self.send("scene:set_object_property", vec![Value::Int(id as i64), key.into(), value]);
        self.inspect(id);
        sent
    }

    /// Shows or hides a node of the game.
    pub(super) fn toggle_node(&mut self, id: u64) {
        if let Some(node) = self.game.nodes.iter_mut().find(|node| node.id == id)
            && let Some(visible) = node.visible
        {
            node.visible = Some(!visible);
            self.set_property(id, "visible", Value::Bool(!visible));
        }
    }
}

impl Workbench {
    /// Opens the field of a property of the game. A boolean changes at once.
    pub(super) fn edit_game_property(&mut self, id: u64, key: &str) {
        let Some(property) = self.debugger.property(id, key).filter(|property| property.editable).cloned() else { return };
        if let Value::Bool(value) = property.value {
            self.number_input = None;
            self.debugger.set_property(id, key, Value::Bool(!value));
            return;
        }
        self.debugger.game.editing = Some((id, key.to_owned()));
        self.number_input = Some(NumberInput { target: InputTarget::Debugger(Field::Property), text: property.text(), select_all: true });
        self.status = "Entrée pour valider · Échap pour annuler".into();
    }

    pub(crate) fn finish_debugger_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        match field {
            Field::Expression => self.debugger.evaluate(text),
            Field::Property => {
                let (id, key) = self.debugger.game.editing.clone().ok_or("Choisissez une propriété.")?;
                let property = self.debugger.property(id, &key).ok_or("Cette propriété n’existe plus.")?;
                if text != property.text() {
                    let value = property.typed(text).ok_or_else(|| format!("Entrez une valeur comme {}.", property.text()))?;
                    if !self.debugger.set_property(id, &key, value) {
                        return Err("Le jeu ne répond plus.".into());
                    }
                }
                self.debugger.game.editing = None;
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Vec<Value> {
        let node = |children: i64, name: &str, id: i64, flags: i64| {
            [Value::Int(children), name.into(), "Node3D".into(), Value::Int(id), "".into(), Value::Int(flags)]
        };
        [node(2, "root", 1, 0), node(0, "Game", 2, 0), node(2, "Main", 3, 14), node(1, "Player", 4, 10), node(0, "Arm", 5, 14), node(0, "Coin", 6, 14)].concat()
    }

    #[test]
    fn reads_the_tree_and_hides_what_is_closed() {
        let mut game = Game::default();
        game.receive(&tree());
        let shown = |game: &Game| game.shown().iter().map(|node| format!("{}{}", "·".repeat(node.depth), node.name)).collect::<Vec<_>>();
        assert_eq!(shown(&game), ["root", "·Game", "·Main", "··Player", "··Coin"], "the third level is closed at first");
        assert_eq!((game.nodes[0].visible, game.nodes[2].visible, game.nodes[3].visible), (None, Some(true), Some(false)));
        game.folds.insert(4, true);
        assert_eq!(shown(&game)[3..], ["··Player", "···Arm", "··Coin"]);
        assert_eq!(game.path(5), "/root/Main/Player/Arm");
        game.folds.insert(3, false);
        assert_eq!(shown(&game), ["root", "·Game", "·Main"]);
        // A message cut short keeps what it could read.
        game.receive(&tree()[..15]);
        assert_eq!(game.nodes.len(), 2);
    }

    fn property(key: &str, hint: i64, text: &str, usage: i64, value: Value) -> Property {
        Property::read(&vec![key.into(), Value::Int(3), Value::Int(hint), text.into(), Value::Int(usage), value].into()).unwrap()
    }

    #[test]
    fn types_a_value_of_the_same_type() {
        let vector = property("position", 0, "", 6, Value::Numbers(9, vec![1., 2., 3.]));
        assert_eq!(vector.text(), "(1.0, 2.0, 3.0)");
        assert_eq!(vector.typed("(1, 2*3, -.5)"), Some(Value::Numbers(9, vec![1., 6., -0.5])));
        assert_eq!(vector.typed("1,5; 2; 3"), Some(Value::Numbers(9, vec![1.5, 2., 3.])));
        assert_eq!(vector.typed("1, 2"), None);
        let angle = property("rotation", 1, "-360,360,0.1,or_less,or_greater,radians_as_degrees", 6, Value::Numbers(9, vec![0., std::f64::consts::FRAC_PI_2, 0.]));
        assert_eq!(angle.shown().unwrap(), "(0.0, 90.0, 0.0)°");
        assert_eq!(angle.typed("(0, 180, 0)°"), Some(Value::Numbers(9, vec![0., std::f64::consts::PI, 0.])));
        let mode = property("process_mode", 2, "Inherit,Pausable,Always:3", 6, Value::Int(3));
        assert_eq!(mode.shown().unwrap(), "Always (3)");
        assert_eq!((mode.typed("pausable"), mode.typed("0")), (Some(Value::Int(1)), Some(Value::Int(0))));
        let color = property("modulate", 0, "", 6, Value::Numbers(20, vec![1., 1., 1., 0.5]));
        assert_eq!(color.typed("#ff0000"), Some(Value::Numbers(20, vec![1., 0., 0., 0.5])));
        assert_eq!(color.typed("#éé"), None);
        assert!(!property("Constants/SPEED", 0, "", 6, Value::Int(1)).editable && !property("a", 0, "", 6 | READ_ONLY, Value::Int(1)).editable);
        assert!(property("Members/health", 0, "", 4098, Value::Int(1)).editable, "a variable that is not exported");
    }
}

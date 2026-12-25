//! The debugger of a launched game: breakpoints, steps, the call stack and the
//! variables, by Godot's own protocol. The game stops, not the editor.

mod breakpoints;
mod link;
mod panel;
mod profiler;
mod remote;
mod variant;
mod views;

pub use breakpoints::{Lines, marks};
pub(crate) use remote::Field;

use crate::commands::Command;
use crate::layout::Panel;
use crate::script::buffer::Pos;
use crate::{Workbench, tabs};
use breakpoints::Breakpoints;
use gpui::{Context, Window};
use link::{Event, Link};
use profiler::Profiler;
use remote::{Game, Property};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};
use variant::Value;

/// The thread that listens while the game runs (`Thread::MAIN_ID`).
const MAIN: i64 = 1;
/// A step usually stops again at once: the panel waits this long before it
/// shows a running game, so that it does not blink.
const STEP: Duration = Duration::from_millis(150);

/// A thread of the game that stopped.
struct Stop {
    thread: i64,
    reason: String,
    /// Whether the game can go on line by line. Not after some errors.
    steps: bool,
}

pub(crate) struct Frame {
    pub file: String,
    /// From 1, as Godot sends it.
    pub line: usize,
    pub function: String,
}

struct Variable {
    name: String,
    /// 0 for locals, 1 for members, 2 for globals.
    scope: i64,
    value: Value,
    /// Godot's name for the type, such as the class of an object.
    class: String,
}

enum Object {
    Asked,
    Gone,
    Known { class: String, properties: Vec<Property> },
}

/// What the panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum View {
    /// Where the game stopped, and its variables.
    #[default]
    Stop,
    /// The nodes of the game.
    Game,
    Profiler,
}

pub(crate) struct Debugger {
    pub(crate) breakpoints: Breakpoints,
    link: Option<Link>,
    connected: bool,
    stops: Vec<Stop>,
    stepping: Option<Instant>,
    frames: Vec<Frame>,
    frame: usize,
    variables: Vec<Variable>,
    objects: HashMap<u64, Object>,
    /// The open rows of the variables, by their path. They stay from step to step.
    open: HashSet<String>,
    skip: bool,
    scroll: gpui::UniformListScrollHandle,
    pub(crate) view: View,
    game: Game,
    profiler: Profiler,
    /// The expressions evaluated in this game, the last one first.
    evaluated: Vec<Variable>,
}

impl Default for Debugger {
    fn default() -> Self {
        Self {
            breakpoints: Breakpoints::default(),
            link: None,
            connected: false,
            stops: Vec::new(),
            stepping: None,
            frames: Vec::new(),
            frame: 0,
            variables: Vec::new(),
            objects: HashMap::new(),
            open: ["0", "1", "3"].map(String::from).into(),
            skip: false,
            scroll: Default::default(),
            view: View::Stop,
            game: Game::default(),
            profiler: Profiler::default(),
            evaluated: Vec::new(),
        }
    }
}

/// A line of the variables.
#[derive(Default)]
struct Row {
    depth: usize,
    /// Its path in the tree, which tells what is open.
    path: String,
    name: String,
    text: String,
    opens: bool,
    open: bool,
    /// The object its value is.
    object: Option<u64>,
    /// The property of an object that a click changes.
    field: Option<(u64, String)>,
}

impl Debugger {
    pub fn new(lines: Lines) -> Self {
        let mut debugger = Self::default();
        debugger.breakpoints.lines = lines;
        debugger
    }

    /// Listens for the game that starts now, and gives its arguments.
    pub fn arguments(&mut self) -> std::io::Result<Vec<String>> {
        self.end();
        let link = Link::open()?;
        let mut arguments = vec!["--remote-debug".into(), format!("tcp://127.0.0.1:{}", link.port)];
        if let Some(list) = self.breakpoints.argument() {
            arguments.extend(["--breakpoints".into(), list]);
        }
        if self.skip {
            arguments.push("--skip-breakpoints".into());
        }
        self.link = Some(link);
        Ok(arguments)
    }

    /// The game ended.
    pub fn end(&mut self) {
        self.link = None;
        self.connected = false;
        self.stops.clear();
        self.stepping = None;
        self.forget();
        self.game = Game::default();
        self.profiler.stop();
        self.evaluated.clear();
    }

    fn forget(&mut self) {
        self.frames.clear();
        self.variables.clear();
        self.objects.clear();
        self.frame = 0;
    }

    pub fn stopped(&self) -> bool {
        !self.stops.is_empty()
    }

    /// Whether the game is stopped in this function, on a line from 1.
    pub(crate) fn stopped_in(&self, function: &str, line: usize) -> bool {
        self.stopped() && self.stepping.is_none() && self.frames.first().is_some_and(|frame| frame.function == function && frame.line == line)
    }

    /// Brings a variable's row into view, for the tests.
    pub(crate) fn scroll_to(&self, path: &str) {
        let (rows, scroll) = self.shown_rows();
        if let Some(index) = rows.iter().position(|row| row.path == path) {
            scroll.scroll_to_item(index, gpui::ScrollStrategy::Center);
        }
    }

    /// The text of a row of the variables, for the tests.
    pub(crate) fn shown(&self, path: &str) -> Option<String> {
        self.shown_rows().0.into_iter().find(|row| row.path == path).map(|row| row.text)
    }

    /// The rows of the view, and what scrolls them.
    fn shown_rows(&self) -> (Vec<Row>, &gpui::UniformListScrollHandle) {
        if self.view == View::Game { (self.remote_rows().0, &self.game.properties) } else { (self.rows().0, &self.scroll) }
    }

    /// The number of frames measured, and the calls by frame of a function, for the tests.
    pub(crate) fn measured(&self, function: &str) -> (usize, Option<f64>) {
        (self.profiler.frames.len(), self.profiler.lines().into_iter().find(|line| line.name == function).and_then(|line| line.calls))
    }

    pub(crate) fn picked_frame(&self) -> Option<i64> {
        self.profiler.picked
    }

    /// Whether the tree of the game shows this node, for the tests.
    pub(crate) fn has_node(&self, name: &str) -> bool {
        self.game.shown().iter().any(|node| node.name == name)
    }

    fn send(&self, name: &str, data: Vec<Value>) -> bool {
        let thread = self.stops.last().map_or(MAIN, |stop| stop.thread);
        self.link.as_ref().is_some_and(|link| link.send(name, thread, data))
    }

    fn send_breakpoints(&mut self) {
        if self.connected {
            for change in self.breakpoints.changes() {
                self.send("breakpoint", change);
            }
        }
    }

    pub fn can_run(&self, command: Command) -> bool {
        match command {
            Command::DebugPause => self.connected && !self.stopped(),
            Command::DebugContinue => self.stopped(),
            Command::DebugStepOver | Command::DebugStepInto | Command::DebugStepOut => self.stops.last().is_some_and(|stop| stop.steps),
            _ => true,
        }
    }

    /// The line where the open script is stopped, from 0, in the chosen frame.
    pub fn line_in(&self, script: &str) -> Option<usize> {
        self.frames.get(self.frame).filter(|frame| frame.file == script).map(|frame| frame.line.saturating_sub(1))
    }

    fn choose_frame(&mut self, index: usize) {
        self.frame = index;
        self.send("get_stack_frame_vars", vec![Value::Int(index as i64)]);
    }

    /// Takes a message of the game. True when the script must follow the stack.
    fn receive(&mut self, name: &str, thread: i64, data: Vec<Value>) -> bool {
        match name {
            "debug_enter" => {
                let reason = data.get(1).and_then(Value::text).unwrap_or_default().to_owned();
                let steps = data.first() == Some(&Value::Bool(true));
                self.stops.retain(|stop| stop.thread != thread);
                self.stops.push(Stop { thread, reason, steps });
                self.ask_stack(data.get(2) == Some(&Value::Bool(true)));
            }
            "debug_exit" => {
                let current = self.stops.last().is_some_and(|stop| stop.thread == thread);
                self.stops.retain(|stop| stop.thread != thread);
                if current && self.stopped() {
                    self.ask_stack(true);
                } else if current && self.stepping.is_none() {
                    self.forget();
                }
            }
            "stack_dump" => {
                self.frames = data
                    .get(1..)
                    .unwrap_or_default()
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|[file, line, function]| Frame {
                        file: file.text().unwrap_or_default().into(),
                        line: line.int().and_then(|line| line.try_into().ok()).unwrap_or_default(),
                        function: function.text().unwrap_or_default().into(),
                    })
                    .collect();
                self.frame = 0;
                if !self.frames.is_empty() {
                    self.choose_frame(0);
                    return true;
                }
            }
            "stack_frame_vars" => {
                self.variables.clear();
                let chosen = self.game.chosen;
                self.objects.retain(|id, _| Some(*id) == chosen);
            }
            "stack_frame_var" => self.variables.extend(variable(data)),
            "evaluation_return" => {
                if let Some(found) = variable(data) {
                    self.evaluated.retain(|old| old.name != found.name);
                    self.evaluated.insert(0, found);
                }
            }
            "scene:scene_tree" => self.game.receive(&data),
            "servers:function_signature" | "servers:profile_frame" | "performance:profile_frame" => self.profiler.receive(name, &data),
            "scene:inspect_objects" => {
                for object in data {
                    let Some([Value::Int(id), class, properties]) = object.items() else { continue };
                    let properties = properties.items().unwrap_or_default().iter().filter_map(Property::read).collect();
                    let class = class.text().unwrap_or_default().to_owned();
                    self.objects.insert(*id as u64, Object::Known { class, properties });
                }
            }
            "remote_selection_invalidated" => {
                for id in data.first().and_then(Value::items).unwrap_or_default().iter().filter_map(Value::int) {
                    self.objects.insert(id as u64, Object::Gone);
                }
            }
            _ => {}
        }
        false
    }

    fn ask_stack(&mut self, stack: bool) {
        self.stepping = None;
        if stack {
            self.send("get_stack_dump", Vec::new());
        } else {
            self.forget();
        }
    }

    /// The variables as lines, and the open objects that Godot did not send yet.
    fn rows(&self) -> (Vec<Row>, Vec<u64>) {
        let (mut rows, mut missing) = (Vec::new(), Vec::new());
        if self.frames.is_empty() {
            return (rows, missing);
        }
        let scopes = [(3, "Expressions"), (0, "Locales"), (1, "Membres"), (2, "Globales")];
        for (scope, name) in scopes.into_iter().filter(|(scope, _)| *scope != 3 || !self.evaluated.is_empty()) {
            let found: Vec<_> = if scope == 3 { &self.evaluated } else { &self.variables }.iter().filter(|variable| variable.scope == scope).collect();
            let path = scope.to_string();
            let open = self.open.contains(&path);
            rows.push(Row { depth: 0, path: path.clone(), name: name.into(), text: String::new(), opens: !found.is_empty(), open, ..Row::default() });
            if open {
                for variable in found {
                    self.row(&mut rows, &mut missing, 1, format!("{path}/{}", variable.name), &variable.name, &variable.value, &variable.class);
                }
            }
        }
        (rows, missing)
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&self, rows: &mut Vec<Row>, missing: &mut Vec<u64>, depth: usize, path: String, name: &str, value: &Value, class: &str) {
        let opens = match value {
            Value::Object(_) => true,
            Value::Array { count, .. } | Value::Dictionary { count, .. } => *count > 0,
            _ => false,
        };
        let open = opens && self.open.contains(&path);
        let object = match value {
            Value::Object(id) => self.objects.get(id),
            _ => None,
        };
        let text = match (value, object) {
            (Value::Object(_), Some(Object::Known { class: known, .. })) if class.is_empty() => known.clone(),
            (Value::Object(_), _) if !class.is_empty() => class.to_owned(),
            // The path of a resource, sent in place of the object.
            (Value::Text(4, path), _) if class == "Resource" => path.clone(),
            (value, _) => value.to_string(),
        };
        let id = if let Value::Object(id) = value { Some(*id) } else { None };
        rows.push(Row { depth, path: path.clone(), name: name.into(), text, opens, open, object: id, field: None });
        if !open {
            return;
        }
        let depth = depth + 1;
        let note = |rows: &mut Vec<Row>, text: String| rows.push(Row { depth, path: format!("{path}/…"), name: String::new(), text, ..Row::default() });
        let rest = |rows: &mut Vec<Row>, count: usize, shown: usize| {
            if count > shown {
                note(rows, format!("… et {} de plus", count - shown));
            }
        };
        match value {
            Value::Object(id) => match object {
                Some(Object::Known { properties, .. }) => {
                    for property in properties.iter().filter(|property| !property.title) {
                        self.property_row(rows, missing, depth, format!("{path}/{}", property.name), *id, property);
                    }
                }
                Some(Object::Gone) => note(rows, "Cet objet n’existe plus.".into()),
                Some(Object::Asked) => note(rows, "…".into()),
                None => {
                    missing.push(*id);
                    note(rows, "…".into());
                }
            },
            Value::Array { count, items, .. } => {
                for (index, value) in items.iter().enumerate() {
                    self.row(rows, missing, depth, format!("{path}/{index}"), &index.to_string(), value, "");
                }
                rest(rows, *count, items.len());
            }
            Value::Dictionary { count, entries } => {
                for (index, (key, value)) in entries.iter().enumerate() {
                    self.row(rows, missing, depth, format!("{path}/{index}"), &key.to_string(), value, "");
                }
                rest(rows, *count, entries.len());
            }
            _ => {}
        }
    }

    fn property_row(&self, rows: &mut Vec<Row>, missing: &mut Vec<u64>, depth: usize, path: String, id: u64, property: &Property) {
        let at = rows.len();
        self.row(rows, missing, depth, path, &property.name, &property.value, &property.class);
        if let Some(text) = property.shown() {
            rows[at].text = text;
        }
        rows[at].field = property.editable().then(|| (id, property.key.clone()));
    }

    /// Asks Godot for what the open rows need.
    fn ask_objects(&mut self) {
        let missing = if self.view == View::Game { self.remote_rows().1 } else { self.rows().1 };
        for id in missing {
            if self.objects.insert(id, Object::Asked).is_none() {
                self.inspect(id);
            }
        }
    }

    /// Asks for the properties of an object. The game keeps its own selection.
    fn inspect(&self, id: u64) {
        self.send("scene:inspect_objects", vec![vec![Value::Int(id as i64)].into(), Value::Bool(false)]);
    }

    /// The value of an expression, where the game is stopped.
    fn evaluate(&mut self, expression: &str) -> Result<(), String> {
        let expression = expression.trim();
        if expression.is_empty() {
            return Ok(());
        }
        if !self.stopped() {
            return Err("Une expression s’évalue quand le jeu est arrêté.".into());
        }
        let frame = if self.frames.is_empty() { -1 } else { self.frame as i64 };
        self.open.insert("3".into());
        self.send("evaluate", vec![expression.into(), Value::Int(frame)]);
        Ok(())
    }
}

/// From `stack_frame_var` and `evaluation_return`: a name, a scope, a type, a value and its class.
fn variable(data: Vec<Value>) -> Option<Variable> {
    let [name, scope, _, value, class] = <[Value; 5]>::try_from(data).ok()?;
    let text = |value: Value| value.text().unwrap_or_default().to_owned();
    Some(Variable { name: text(name), scope: scope.int().unwrap_or_default(), value, class: text(class) })
}

impl Workbench {
    /// Takes what the game sent since the last call.
    pub(crate) fn poll_debugger(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Some(event) = self.debugger.link.as_ref().and_then(|link| link.events.try_recv().ok()) {
            changed = true;
            match event {
                Event::Connected => {
                    self.debugger.connected = true;
                    self.debugger.send_breakpoints();
                }
                Event::Closed => {
                    self.debugger.end();
                    break;
                }
                Event::Message { name, thread, data } => {
                    let follow = self.debugger.receive(&name, thread, data);
                    if name == "debug_enter" {
                        self.game_stopped(window, cx);
                    }
                    if follow {
                        self.show_frame(cx);
                    }
                }
            }
        }
        if self.debugger.stepping.is_some_and(|since| since.elapsed() > STEP) {
            self.debugger.stepping = None;
            if !self.debugger.stopped() {
                self.debugger.forget();
            }
            changed = true;
        }
        if self.debugger.connected && self.debugger.view == View::Game && self.panel_shown(Panel::Debugger) {
            self.debugger.refresh_game();
        }
        if changed {
            self.debugger.ask_objects();
            cx.notify();
        }
    }

    fn game_stopped(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.reveal_panel(Panel::Debugger, cx);
        self.debugger.view = View::Stop;
        // As in Godot, the editor comes in front of the game.
        if self.verify.is_none() && !window.is_window_active() {
            cx.activate(true);
            window.activate_window();
        }
        self.status = self.debugger.reason().unwrap_or_default();
    }

    /// Opens the script of the chosen frame at its line.
    fn show_frame(&mut self, cx: &mut Context<Self>) {
        let Some(frame) = self.debugger.frames.get(self.debugger.frame) else { return };
        let (file, line) = (frame.file.clone(), frame.line.saturating_sub(1));
        self.show_script_line(&file, line, cx);
    }

    fn show_script_line(&mut self, file: &str, line: usize, cx: &mut Context<Self>) {
        if self.script.open.as_ref().is_none_or(|open| open.resource != file) {
            if file.contains("::") {
                self.status = format!("{file}, ligne {} : ce script est dans une scène, il ne s’ouvre pas encore ici.", line + 1);
                return;
            }
            self.open_resource_script(file, cx);
        }
        if self.script.open.as_ref().is_some_and(|open| open.resource == file) {
            self.reveal_panel(Panel::Script, cx);
            self.place_cursor(Pos::new(line, 0));
        }
    }

    pub(crate) fn debug(&mut self, command: Command) {
        if !self.debugger.can_run(command) {
            self.status = match command {
                Command::DebugPause => "Lancez le jeu avant de le mettre en pause.",
                _ => "Le jeu n’est pas arrêté.",
            }
            .into();
            return;
        }
        let message = match command {
            Command::DebugPause => "break",
            Command::DebugStepOver => "next",
            Command::DebugStepInto => "step",
            Command::DebugStepOut => "out",
            _ => "continue",
        };
        self.debugger.send(message, Vec::new());
        if message == "continue" {
            if let Some(link) = &self.debugger.link {
                link.send("servers:foreground", MAIN, Vec::new());
            }
            self.status = "Le jeu continue.".into();
        } else if message != "break" {
            self.debugger.stepping = Some(Instant::now());
        }
    }

    pub(crate) fn toggle_breakpoint(&mut self) {
        let line = self.script.open.as_ref().map(|open| open.buffer.cursor.line);
        self.toggle_breakpoint_at(line);
    }

    /// Adds or removes the breakpoint of a line of the open script.
    pub(crate) fn toggle_breakpoint_at(&mut self, line: Option<usize>) {
        let script = self.script.open.as_ref().filter(|open| open.is_script()).map(|open| open.resource.clone());
        let (Some(script), Some(line)) = (script, line) else {
            self.status = "Ouvrez un script pour y placer un point d’arrêt.".into();
            return;
        };
        let added = self.debugger.breakpoints.toggle(&script, line);
        self.status = format!("Point d’arrêt {} ligne {}.", if added { "ajouté" } else { "retiré" }, line + 1);
        self.breakpoints_changed();
    }

    pub(crate) fn clear_breakpoints(&mut self) {
        let all: Vec<(String, usize)> = self.debugger.breakpoints.all().map(|(script, line)| (script.to_owned(), line)).collect();
        for (script, line) in &all {
            self.debugger.breakpoints.toggle(script, *line);
        }
        let s = if all.len() > 1 { "s" } else { "" };
        self.status = format!("{} point{s} d’arrêt retiré{s}.", all.len());
        self.breakpoints_changed();
    }

    fn remove_breakpoint(&mut self, script: &str, line: usize) {
        if !self.debugger.breakpoints.toggle(script, line) {
            self.breakpoints_changed();
        }
    }

    /// The game and the next launch of the editor learn them.
    fn breakpoints_changed(&mut self) {
        self.debugger.send_breakpoints();
        self.keep_breakpoints();
    }

    fn keep_breakpoints(&mut self) {
        if let Some((path, project)) = &self.tabs.session
            && let Err(error) = tabs::write_breakpoints(path, project, &self.debugger.breakpoints.lines)
        {
            self.status = format!("Impossible d’enregistrer les points d’arrêt. {error}");
        }
    }

    fn skip_breakpoints(&mut self) {
        let skip = !self.debugger.skip;
        self.debugger.skip = skip;
        self.debugger.send("set_skip_breakpoints", vec![Value::Bool(skip)]);
        self.status = if skip { "Le jeu ignore les points d’arrêt." } else { "Le jeu s’arrête aux points d’arrêt." }.into();
    }

    /// The text of an open script changed: its breakpoints move with it.
    pub(crate) fn follow_script_edits(&mut self) {
        for open in self.script.every_mut().filter(|open| open.is_script()) {
            let version = open.buffer.version();
            if open.marked.as_ref().is_some_and(|(marked, _)| *marked == version) {
                continue;
            }
            let after = marks(open.buffer.lines());
            if let Some((_, before)) = open.marked.replace((version, after))
                && let Some((_, after)) = &open.marked
            {
                self.debugger.breakpoints.follow(&open.resource, &before, after);
            }
        }
    }

    /// The running game takes a saved script, as with Godot's editor.
    pub(crate) fn debugger_script_saved(&mut self, script: &str) {
        self.follow_script_edits();
        if self.debugger.connected {
            self.debugger.send("reload_scripts", vec![script.into()]);
        }
        self.breakpoints_changed();
    }

    pub(crate) fn debugger_files_moved(&mut self, changes: &[crate::relocate::Move]) {
        self.debugger.breakpoints.rename(|file: &Path| crate::relocate::target(changes, file));
        self.keep_breakpoints();
    }

    /// What the script shows beside its lines: its breakpoints, then where the game is stopped.
    pub(crate) fn script_marks(&self) -> (Vec<usize>, Option<usize>) {
        let Some(open) = self.script.open.as_ref() else { return Default::default() };
        (self.debugger.breakpoints.of(&open.resource), self.debugger.line_in(&open.resource))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stopped() -> Debugger {
        let mut debugger = Debugger::default();
        let int = |value: i64| Value::Int(value);
        debugger.receive("debug_enter", 1, vec![Value::Bool(true), "Breakpoint".into(), Value::Bool(true), int(1)]);
        assert!(debugger.receive("stack_dump", 1, vec![int(3), "res://a.gd".into(), int(12), "_ready".into()]));
        debugger.receive("stack_frame_vars", 1, vec![int(3)]);
        debugger.receive("stack_frame_var", 1, vec!["list".into(), int(0), int(28), vec![int(1), "b".into()].into(), "".into()]);
        debugger.receive("stack_frame_var", 1, vec!["self".into(), int(1), int(24), Value::Object(7), "Player".into()]);
        debugger.receive("stack_frame_var", 1, vec!["Game".into(), int(2), int(24), Value::Object(9), "Node".into()]);
        debugger
    }

    fn shown(debugger: &Debugger) -> Vec<String> {
        debugger.rows().0.iter().map(|row| format!("{}{} {}", "·".repeat(row.depth), row.name, row.text)).collect()
    }

    #[test]
    fn shows_the_variables_of_a_frame() {
        let mut debugger = stopped();
        assert_eq!(debugger.line_in("res://a.gd"), Some(11));
        assert_eq!(debugger.line_in("res://b.gd"), None);
        assert_eq!(shown(&debugger), ["Locales ", "·list Array (2)", "Membres ", "·self Player", "Globales "]);
        debugger.open.insert("0/list".into());
        assert_eq!(shown(&debugger)[1..4], ["·list Array (2)", "··0 1", "··1 \"b\""]);
    }

    #[test]
    fn asks_once_for_an_open_object() {
        let mut debugger = stopped();
        debugger.open.insert("1/self".into());
        assert_eq!(debugger.rows().1, [7]);
        debugger.ask_objects();
        assert!(debugger.rows().1.is_empty(), "already asked");
        let property = |name: &str, usage: i64, value: Value| Value::from(vec![name.into(), Value::Int(2), Value::Int(0), "".into(), Value::Int(usage), value]);
        let properties = vec![property("Members/speed", 6, Value::Int(3)), property("Node", 128, Value::Nil)];
        debugger.receive("scene:inspect_objects", 1, vec![vec![Value::Int(7), "Node3D".into(), properties.into()].into()]);
        assert_eq!(shown(&debugger)[3..5], ["·self Player", "··speed 3"]);
        debugger.receive("remote_selection_invalidated", 1, vec![vec![Value::Int(7)].into()]);
        assert_eq!(shown(&debugger)[4], "·· Cet objet n’existe plus.");
    }

    #[test]
    fn a_step_keeps_the_panel_until_the_next_stop() {
        let mut debugger = stopped();
        debugger.stepping = Some(Instant::now());
        debugger.receive("debug_exit", 1, Vec::new());
        assert!(!debugger.stopped() && debugger.frames.len() == 1);
        debugger.receive("debug_enter", 1, vec![Value::Bool(true), "Breakpoint".into(), Value::Bool(true), Value::Int(1)]);
        debugger.receive("debug_exit", 1, Vec::new());
        assert!(debugger.frames.is_empty(), "the game runs");
    }
}

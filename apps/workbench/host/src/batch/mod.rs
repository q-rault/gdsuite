//! Nœuds du projet: finds nodes in every scene by class, name or value,
//! defaults included, shows what a new value would do to each, then writes it
//! in all of them. An open scene is edited in its tab, without saving it; the
//! others are written at once. One undo takes the whole change back.

mod index;
mod query;

use crate::document::{SceneChange, SceneOperation, write_checked, write_value};
use crate::inspector::{InputTarget, NumberInput};
use crate::layout::Panel;
use crate::{Workbench, icons, numbers, theme};
use gpui::{Context, Div, MouseButton, UniformListScrollHandle, Window, div, prelude::*, px, rgb, uniform_list};
use index::{Cache, Entry};
pub(crate) use query::ClassInfo;
use query::{Origin, Term};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

const ROW: f32 = 22.;
/// The nodes listed at most.
const LIMIT: usize = 5_000;
const EXAMPLES: [(&str, &str); 4] = [
    ("type:CharacterBody3D prop:collision_mask", "tous les personnages, avec leur masque de collision"),
    ("type:Light3D light_energy>2", "les lumières fortes"),
    ("type:Label scene:hud", "les textes des scènes dont le nom contient « hud »"),
    ("group:enemies visible=false", "les nœuds cachés d’un groupe"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Query,
    Property,
    Value,
}

/// What a node would hold.
#[derive(Clone, Debug, PartialEq)]
struct Next {
    text: String,
    /// The scene leaves the line out: this is the default.
    omitted: bool,
    order: Arc<Vec<String>>,
}

#[derive(Clone, Debug)]
struct Hit {
    entry: usize,
    /// The value of the property shown, and where it comes from.
    value: Option<(Option<String>, Origin)>,
    checked: bool,
    next: Option<Result<Next, String>>,
}

/// One scene before and after.
#[derive(Clone)]
struct Change {
    scene: String,
    before: String,
    after: String,
}

/// A change of several scenes, and where the history of the open ones was
/// just after it: the next undo there takes it all back.
struct Done {
    changes: Vec<Change>,
    nodes: usize,
    places: Vec<(String, (usize, usize))>,
}

#[derive(Default, PartialEq)]
enum Stage {
    #[default]
    Idle,
    Reading,
    /// Godot tells what the classes hold.
    Classes(u64),
}

#[derive(serde::Deserialize)]
pub(crate) struct Converted {
    #[serde(default)]
    text: String,
    #[serde(default)]
    omitted: bool,
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Default)]
pub(crate) struct Batch {
    query: String,
    property: String,
    value: String,
    asked: bool,
    turn: usize,
    stage: Stage,
    searched: bool,
    entries: Arc<Vec<Entry>>,
    /// The scenes that could not be read.
    unread: Vec<String>,
    /// The classes and scripts asked to Godot, in this order.
    kinds: Vec<(String, String)>,
    hits: Vec<Hit>,
    cut: bool,
    /// The values asked to Godot: the hits that wait for each answer.
    converting: Option<(u64, Vec<Vec<usize>>)>,
    past: Vec<Done>,
    future: Vec<Done>,
    pub(crate) message: String,
    /// The next change followed on the disk is this one.
    pub(crate) announce: bool,
    cache: Cache,
    scroll: UniformListScrollHandle,
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn short(value: &str) -> String {
    const SHOWN: usize = 48;
    if value.chars().count() <= SHOWN { value.to_owned() } else { value.chars().take(SHOWN - 1).chain(['…']).collect() }
}

/// A new value, where `x` stands for the number a node has: `x * 1.5`.
fn with_current(text: &str, current: Option<&str>) -> Result<String, String> {
    let Some(number) = current.and_then(|current| current.parse::<f64>().ok()) else { return Ok(text.to_owned()) };
    let letters: Vec<char> = text.chars().collect();
    let word = |at: Option<usize>| at.and_then(|at| letters.get(at)).is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let alone = |at: usize| letters[at] == 'x' && !word(at.checked_sub(1)) && !word(Some(at + 1));
    if !(0..letters.len()).any(alone) {
        return Ok(numbers::evaluate(text).map_or_else(|| text.to_owned(), |value| value.to_string()));
    }
    let filled: String = letters.iter().enumerate().map(|(at, c)| if alone(at) { format!("({number})") } else { c.to_string() }).collect();
    numbers::evaluate(&filled).map(|value| value.to_string()).ok_or_else(|| "Ce calcul n’a pas de résultat.".into())
}

impl Batch {
    fn entry(&self, hit: &Hit) -> &Entry {
        &self.entries[hit.entry]
    }

    /// What applying would write: the hits that are checked and that change.
    fn ready(&self) -> impl Iterator<Item = (&Entry, &Next)> {
        self.hits.iter().filter(|hit| hit.checked).filter_map(|hit| {
            let next = hit.next.as_ref()?.as_ref().ok()?;
            let entry = self.entry(hit);
            let after = (!next.omitted).then_some(&next.text);
            (entry.own.get(&self.property) != after).then_some((entry, next))
        })
    }

    /// Whether a value is what the scenes below give once this change is made
    /// there too. None when no scene below changes.
    fn follows(&self, entry: &Entry, text: &str, roots: &HashMap<&str, (&Entry, Option<&Next>)>) -> Option<bool> {
        let mut below = entry.instance.as_deref();
        for _ in 0..16 {
            let (root, next) = roots.get(below?.trim_start_matches("res://"))?;
            if let Some(next) = next {
                return Some(next.text == text);
            }
            if root.own.contains_key(&self.property) {
                return None;
            }
            below = root.instance.as_deref();
        }
        None
    }

    fn summary(&self) -> String {
        if self.stage != Stage::Idle {
            return "Recherche…".into();
        }
        if !self.searched {
            return String::new();
        }
        let scenes = self.hits.iter().map(|hit| &self.entry(hit).scene).collect::<HashSet<_>>().len();
        let mut text = match self.hits.len() {
            0 => "Aucun nœud".into(),
            count => format!("{} dans {}", plural(count, "nœud", "nœuds"), plural(scenes, "scène", "scènes")),
        };
        if self.cut {
            text.push_str(", arrêté aux 5 000 premiers");
        }
        if !self.unread.is_empty() {
            text.push_str(&format!(" · {} illisible(s) : {}", self.unread.len(), self.unread.join(", ")));
        }
        text
    }

    /// The scenes, each before its nodes.
    fn rows(&self) -> Vec<(usize, bool)> {
        let mut rows = Vec::new();
        for (index, hit) in self.hits.iter().enumerate() {
            if index == 0 || self.entry(&self.hits[index - 1]).scene != self.entry(hit).scene {
                rows.push((index, true));
            }
            rows.push((index, false));
        }
        rows
    }

    pub(crate) fn busy(&self) -> bool {
        self.asked || self.stage != Stage::Idle || self.converting.is_some()
    }

    /// The nodes found, as lines, for the tests.
    pub(crate) fn lines(&self) -> Vec<String> {
        let line = |hit: &Hit| {
            let entry = self.entry(hit);
            let value = match &hit.value {
                None => "-".into(),
                Some((value, Origin::Own)) => value.clone().unwrap_or_default(),
                Some((value, Origin::Default)) => format!("{} (défaut)", value.clone().unwrap_or_default()),
                Some((value, Origin::Scene(scene))) => format!("{} ({scene})", value.clone().unwrap_or_default()),
            };
            let next = match &hit.next {
                None => String::new(),
                Some(Ok(next)) => format!(" > {}{}", next.text, if next.omitted { " (défaut)" } else { "" }),
                Some(Err(error)) => format!(" ! {error}"),
            };
            format!("{} {}:{} {value}{next}", if hit.checked { "x" } else { "-" }, entry.scene, entry.path)
        };
        self.hits.iter().map(line).collect()
    }
}

impl Workbench {
    /// Enter in a field of the panel.
    pub(crate) fn finish_batch_field(&mut self, field: Field, text: &str) -> Result<(), String> {
        let text = text.trim().to_owned();
        match field {
            Field::Query => {
                if let Some(name) = query::properties(&query::parse(&text)).into_iter().next() {
                    self.batch.property = name;
                }
                self.batch.query = text;
                self.batch.asked = true;
            }
            Field::Property => {
                self.batch.property = text;
                self.batch.asked = true;
            }
            Field::Value => {
                self.batch.value = text;
                self.preview_batch();
            }
        }
        Ok(())
    }

    fn open_document(&self, scene: &str) -> Option<&crate::Document> {
        self.documents().find(|(open, _)| *open == scene).map(|(_, document)| document)
    }

    /// Starts the search that was asked, in the background.
    pub(crate) fn follow_batch(&mut self, cx: &mut Context<Self>) {
        // An edit under way is not in the text of the scene yet.
        if !self.batch.asked || self.pending_reload.is_some() {
            return;
        }
        self.batch.asked = false;
        self.batch.turn += 1;
        self.batch.converting = None;
        self.batch.value.clear();
        if self.batch.query.is_empty() {
            (self.batch.hits, self.batch.stage, self.batch.searched) = (Vec::new(), Stage::Idle, false);
            return;
        }
        self.batch.stage = Stage::Reading;
        let (turn, root, cache) = (self.batch.turn, self.files.root().to_path_buf(), self.batch.cache.clone());
        let open: HashMap<String, String> = self.documents().filter(|(_, document)| document.dirty()).map(|(scene, document)| (scene.to_owned(), document.text().to_owned())).collect();
        let work = cx.background_spawn(async move { index::build(&root, &open, &cache) });
        cx.spawn(async move |entity, cx| {
            let (entries, unread) = work.await;
            entity
                .update(cx, |this, cx| {
                    if this.batch.turn == turn {
                        (this.batch.entries, this.batch.unread) = (Arc::new(entries), unread);
                        this.ask_classes();
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }

    /// Asks Godot for the parents and the defaults of the classes found.
    fn ask_classes(&mut self) {
        let mut properties = query::properties(&query::parse(&self.batch.query));
        if !self.batch.property.is_empty() && !properties.contains(&self.batch.property) {
            properties.push(self.batch.property.clone());
        }
        let kinds: HashSet<(String, String)> = self.batch.entries.iter().filter(|entry| !entry.class.is_empty()).map(|entry| (entry.class.clone(), entry.script.clone())).collect();
        self.batch.kinds = kinds.into_iter().collect();
        let items: Vec<_> = self.batch.kinds.iter().map(|(class, script)| serde_json::json!({ "class": class, "script": script })).collect();
        self.gesture_id += 1;
        let payload = serde_json::json!({ "request": self.gesture_id, "properties": properties, "items": items });
        match self.send_command(&format!("class_info {payload}")) {
            Ok(()) => self.batch.stage = Stage::Classes(self.gesture_id),
            Err(error) => {
                self.batch.stage = Stage::Idle;
                self.status = format!("La recherche a besoin de l’aperçu Godot. {error}");
            }
        }
    }

    pub(crate) fn on_class_info(&mut self, request: u64, classes: &[ClassInfo], error: Option<String>) {
        if self.batch.stage != Stage::Classes(request) {
            return;
        }
        self.batch.stage = Stage::Idle;
        if let Some(error) = error {
            self.status = error;
            return;
        }
        let batch = &mut self.batch;
        let known: HashMap<(&str, &str), &ClassInfo> = batch.kinds.iter().map(|(class, script)| (class.as_str(), script.as_str())).zip(classes).collect();
        let terms: Vec<Term> = query::parse(&batch.query);
        let mut hits = Vec::new();
        batch.cut = false;
        for (index, entry) in batch.entries.iter().enumerate() {
            let info = known.get(&(entry.class.as_str(), entry.script.as_str())).copied();
            if !query::matches(entry, info, &terms) {
                continue;
            }
            if hits.len() == LIMIT {
                batch.cut = true;
                break;
            }
            let value = (!batch.property.is_empty()).then(|| query::value(entry, info, &batch.property)).flatten();
            // An instance follows its scene: writing the value there is enough.
            let checked = value.as_ref().is_some_and(|(_, origin)| !matches!(origin, Origin::Scene(_)));
            hits.push(Hit { entry: index, value, checked, next: None });
        }
        batch.hits = hits;
        batch.searched = true;
        batch.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
    }

    /// Asks Godot what the new value gives for each node.
    fn preview_batch(&mut self) {
        let batch = &mut self.batch;
        batch.converting = None;
        for hit in &mut batch.hits {
            hit.next = None;
        }
        if batch.value.is_empty() {
            return;
        }
        let mut items: Vec<serde_json::Value> = Vec::new();
        let mut waiting: Vec<Vec<usize>> = Vec::new();
        let mut known: HashMap<(String, String, String, Option<String>), usize> = HashMap::new();
        for (index, hit) in batch.hits.iter_mut().enumerate() {
            let Some((current, _)) = &hit.value else { continue };
            let entry = &batch.entries[hit.entry];
            let text = match with_current(&batch.value, current.as_deref()) {
                Ok(text) => text,
                Err(error) => {
                    hit.next = Some(Err(error));
                    continue;
                }
            };
            let base = entry.base.get(&batch.property).map(|(value, _)| value.clone());
            let key = (entry.class.clone(), entry.script.clone(), text, base);
            let place = *known.entry(key).or_insert_with_key(|(class, script, text, base)| {
                items.push(serde_json::json!({ "class": class, "script": script, "text": text, "base": base }));
                waiting.push(Vec::new());
                items.len() - 1
            });
            waiting[place].push(index);
        }
        if items.is_empty() {
            return;
        }
        self.gesture_id += 1;
        let payload = serde_json::json!({ "request": self.gesture_id, "property": self.batch.property, "items": items });
        match self.send_command(&format!("class_values {payload}")) {
            Ok(()) => self.batch.converting = Some((self.gesture_id, waiting)),
            Err(error) => self.status = format!("L’effet a besoin de l’aperçu Godot. {error}"),
        }
    }

    pub(crate) fn on_class_values(&mut self, request: u64, values: Vec<Converted>, error: Option<String>) {
        let Some((_, waiting)) = self.batch.converting.take_if(|(asked, _)| *asked == request) else { return };
        if let Some(error) = error {
            self.status = error;
            return;
        }
        for (value, hits) in values.into_iter().zip(waiting) {
            let next = match value.error {
                Some(error) => Err(error),
                None => Ok(Next { text: value.text, omitted: value.omitted, order: Arc::new(value.order) }),
            };
            for hit in hits {
                self.batch.hits[hit].next = Some(next.clone());
            }
        }
    }

    /// The text of a scene as it is edited, or as it is on the disk.
    fn scene_now(&self, scene: &str) -> Result<String, String> {
        match self.open_document(scene) {
            Some(document) => Ok(document.text().to_owned()),
            None => std::fs::read_to_string(self.files.root().join(scene)).map_err(|error| error.to_string()),
        }
    }

    fn batch_ready(&mut self) -> bool {
        let ready = !(self.busy() || self.properties.pending_edit.is_some() || self.batch.busy());
        if !ready {
            self.status = "Attendez la fin de l’opération en cours.".into();
        }
        ready
    }

    /// Writes the new value in every checked node, scene by scene. A scene
    /// that changed since the search stays as it is.
    fn apply_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.batch_ready() {
            return;
        }
        let property = self.batch.property.clone();
        let mut edits: BTreeMap<String, Vec<(Entry, Next)>> = BTreeMap::new();
        let mut roots: HashMap<&str, (&Entry, Option<&Next>)> = self.batch.entries.iter().filter(|entry| entry.path == ".").map(|entry| (entry.scene.as_str(), (entry, None))).collect();
        for (entry, next) in self.batch.ready().filter(|(entry, _)| entry.path == ".") {
            roots.insert(&entry.scene, (entry, Some(next)));
        }
        for (entry, next) in self.batch.ready() {
            let mut next = next.clone();
            if let Some(follows) = self.batch.follows(entry, &next.text, &roots) {
                next.omitted = follows;
            }
            edits.entry(entry.scene.clone()).or_default().push((entry.clone(), next));
        }
        let root = self.files.root().to_path_buf();
        let read = |path: &str| std::fs::read_to_string(root.join(path.trim_start_matches("res://"))).map_err(|error| error.to_string());
        let (mut changes, mut refused, mut nodes) = (Vec::new(), Vec::new(), 0);
        for (scene, edits) in edits {
            let changed = self.scene_now(&scene).and_then(|before| {
                let mut after = before.clone();
                for (entry, next) in &edits {
                    let value = (!next.omitted).then_some(next.text.as_str());
                    after = write_value(&after, &entry.path, &property, entry.own.get(&property).map(String::as_str), value, &next.order, &read)?;
                }
                Ok(Change { scene: scene.clone(), before, after })
            });
            match changed {
                Ok(change) => {
                    changes.push(change);
                    nodes += edits.len();
                }
                Err(error) => refused.push(format!("{scene} : {error}")),
            }
        }
        self.write_batch(changes, nodes, refused, Direction::New, window, cx);
    }

    /// Whether the last thing done here, or the last one undone, is a change
    /// of several scenes.
    pub(crate) fn batch_active(&self, redo: bool) -> bool {
        let last = if redo { self.batch.future.last() } else { self.batch.past.last() };
        let place = self.document.history_place();
        last.is_some_and(|done| done.places.iter().any(|(scene, known)| *scene == self.scene && *known == place))
    }

    pub(crate) fn batch_history(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.batch_ready() {
            return;
        }
        let Some(done) = (if redo { self.batch.future.pop() } else { self.batch.past.pop() }) else { return };
        let turned = |change: Change| if redo { change } else { Change { before: change.after, after: change.before, ..change } };
        let changes = done.changes.into_iter().map(turned).collect();
        self.write_batch(changes, done.nodes, Vec::new(), if redo { Direction::Redo } else { Direction::Undo }, window, cx);
    }

    /// Takes each scene from `before` to `after`: the open ones through their
    /// own history, the open tab last because Godot loads it again.
    fn write_batch(&mut self, changes: Vec<Change>, nodes: usize, mut refused: Vec<String>, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        let redo = direction == Direction::Redo;
        let (mut written, mut places, mut shown) = (Vec::new(), Vec::new(), None);
        let mut on_disk = false;
        for change in changes {
            if change.scene == self.scene {
                shown = Some(change);
                continue;
            }
            let selection = SceneChange { text: change.after.clone(), before: Vec::new(), after: Vec::new(), operation: SceneOperation::Batch, file: None };
            let result = if let Some(tab) = self.tabs.entries.iter_mut().flatten().find(|tab| tab.scene == change.scene) {
                let document = &mut tab.document;
                let result = if document.text() != change.before {
                    Err("modifiée depuis".into())
                } else if direction != Direction::New && document.reload_history(redo).is_some_and(|(text, ..)| text == change.after) {
                    if redo { document.redo() } else { document.undo() };
                    Ok(())
                } else {
                    document.commit_reload(selection)
                };
                places.push((change.scene.clone(), document.history_place()));
                result
            } else {
                let result = self.files.absolute(Path::new(&change.scene)).map_err(|error| error.to_string()).and_then(|path| write_checked(&path, &change.before, &change.after, "Le fichier"));
                on_disk |= result.is_ok();
                result
            };
            match result {
                Ok(()) => written.push(change),
                Err(error) => refused.push(format!("{} : {error}", change.scene)),
            }
        }
        let (undo, again) = self.document.history_place();
        let mut place = (undo, again);
        if let Some(change) = shown {
            let same = self.document.text() == change.before;
            let known = direction != Direction::New && self.document.reload_history(redo).is_some_and(|(text, ..)| text == change.after);
            let selection = self.selected_paths.to_vec();
            let result = if !same {
                Err("modifiée depuis".to_owned())
            } else if known {
                place = if redo { (undo + 1, again - 1) } else { (undo - 1, again + 1) };
                self.history(redo);
                Ok(())
            } else {
                place = (undo + 1, 0);
                self.stage_edit(SceneChange { text: change.after.clone(), before: selection.clone(), after: selection, operation: SceneOperation::Batch, file: None })
            };
            match result {
                Ok(()) => written.push(change),
                Err(error) => refused.push(format!("{} : {error}", change.scene)),
            }
        }
        places.push((self.scene.clone(), place));
        let scenes = plural(written.len(), "scène", "scènes");
        let mut message = match direction {
            Direction::New => format!("{} dans {scenes}. ⌘Z annule tout.", plural(nodes, "nœud modifié", "nœuds modifiés")),
            Direction::Undo => format!("Modification en lot annulée dans {scenes}."),
            Direction::Redo => format!("Modification en lot rétablie dans {scenes}."),
        };
        if written.is_empty() {
            message = "Rien n’a été modifié.".into();
        }
        if !refused.is_empty() {
            message.push_str(&format!(" Laissées telles quelles : {}.", refused.join(" · ")));
        }
        self.batch.message.clone_from(&message);
        self.status = message;
        if !written.is_empty() {
            // Kept as it was first done, whatever the way.
            let forward = |change: Change| if direction == Direction::Undo { Change { before: change.after, after: change.before, ..change } } else { change };
            let done = Done { changes: written.into_iter().map(forward).collect(), nodes, places };
            if direction == Direction::Undo {
                self.batch.future.push(done);
            } else {
                self.batch.past.push(done);
            }
            if direction == Direction::New {
                self.batch.future.clear();
            }
            self.files_left();
        }
        self.batch.asked = true;
        // Scenes that the open one uses may have changed on the disk.
        self.batch.announce = on_disk;
        self.check_external(window, cx);
    }

    fn batch_button(&self, name: &'static str, button: Div, cx: &mut Context<Self>, run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> gpui::Stateful<Div> {
        button.id(name).relative().flex_none().h(theme::tall(22.)).text_size(theme::text(11.)).children(self.property_point(format!("batch:{name}"), cx)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                run(this, window, cx);
                cx.notify();
            }),
        )
    }

    pub(crate) fn batch_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let batch = &self.batch;
        let rows = Arc::new(batch.rows());
        let ready = batch.ready().count();
        let field = |field: Field, label: &'static str, value: String, point: &str, cx: &mut Context<Self>| self.property_field(InputTarget::Batch(field), label, value, true, format!("batch:{point}"), cx);
        let bar = || div().flex().flex_none().items_center().gap_1().px_2().pt_1();
        let search = bar().child(field(Field::Query, "Chercher", batch.query.clone(), "query", cx));
        let edit = (!batch.hits.is_empty()).then(|| {
            let apply = self.batch_button("apply", theme::action(format!("Appliquer ({ready})"), ready > 0), cx, |this, window, cx| {
                if this.batch.ready().next().is_some() {
                    this.apply_batch(window, cx);
                }
            });
            bar()
                .child(field(Field::Property, "Propriété", batch.property.clone(), "property", cx).max_w(px(280.)))
                .child(field(Field::Value, "Nouvelle valeur", batch.value.clone(), "value", cx).max_w(px(280.)))
                .child(apply)
                .child(div().min_w_0().truncate().text_size(theme::text(10.)).text_color(rgb(palette.disabled)).child("x est la valeur actuelle : x * 1.5"))
        });
        let undo = batch.past.last().map(|done| {
            let label = format!("Annuler les {} de {}", plural(done.nodes, "nœud", "nœuds"), plural(done.changes.len(), "scène", "scènes"));
            bar().child(self.batch_button("undo", theme::control(label, false), cx, |this, window, cx| this.batch_history(false, window, cx)))
        });
        let entity = cx.entity().downgrade();
        let list = uniform_list("batch-nodes", rows.len(), move |range, _, cx| {
            let Some(entity) = entity.upgrade() else { return Vec::new() };
            entity.update(cx, |this, cx| range.map(|index| this.batch_row(rows[index], cx)).collect())
        });
        let help = (batch.query.is_empty()).then(|| {
            let examples: Vec<_> = EXAMPLES
                .iter()
                .enumerate()
                .map(|(index, (query, meaning))| {
                    div()
                        .id(("batch-example", index))
                        .flex()
                        // In a narrow panel, what it means goes under it.
                        .flex_wrap()
                        .gap_x_2()
                        .cursor_pointer()
                        .hover(|row| row.bg(rgb(palette.hover)))
                        .child(div().font_family("Menlo").text_color(rgb(palette.accent_text)).child(*query))
                        .child(div().text_color(rgb(palette.muted)).child(*meaning))
                        .relative()
                        .children(self.point_of(format!("batch:example:{index}"), cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                let _ = this.finish_batch_field(Field::Query, query);
                                cx.notify();
                            }),
                        )
                })
                .collect();
            div().id("batch-examples").flex_1().min_h_0().overflow_y_scroll().p_3().flex().flex_col().gap_1().text_size(theme::text(11.)).child("Trouve des nœuds dans toutes les scènes du projet, par exemple :").children(examples)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.field))
            .child(self.pane_header(Panel::Nodes, batch.summary(), None, cx))
            .child(search)
            .children(edit)
            .children(undo)
            .child(match help {
                Some(help) => help.into_any_element(),
                None => div().flex_1().min_h_0().w_full().mt_1().child(list.track_scroll(&batch.scroll).size_full()).into_any_element(),
            })
    }

    fn batch_row(&self, (index, title): (usize, bool), cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let row = div().relative().h(theme::tall(ROW)).w_full().px_3().flex().items_center().gap_2().text_size(theme::text(12.));
        let Some(hit) = self.batch.hits.get(index) else { return row };
        let entry = self.batch.entry(hit);
        let scene = entry.scene.clone();
        if title {
            let count = self.batch.hits.iter().filter(|hit| self.batch.entry(hit).scene == scene).count();
            let open = self.open_document(&scene).is_some();
            return row
                .bg(rgb(palette.panel))
                .child(div().min_w_0().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(scene))
                .child(div().text_color(rgb(palette.muted)).child(count.to_string()))
                .children(open.then(|| div().text_size(theme::text(10.)).text_color(rgb(palette.muted)).child("ouverte")));
        }
        let path = entry.path.clone();
        let place = format!("{scene}:{path}");
        let can = hit.value.is_some();
        let check = div().relative().children(self.property_point(format!("batch:check:{place}"), cx)).child(
            div()
                .id(("batch-check", index))
                .size(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(crate::theme::small())
                .border_1()
                .border_color(rgb(if can { palette.muted } else { palette.border }))
                .bg(rgb(if hit.checked { palette.accent } else { palette.field }))
                .children(hit.checked.then(|| theme::icon(icons::CHECK, palette.accent_ink).size(px(12.))))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(hit) = this.batch.hits.get_mut(index).filter(|hit| hit.value.is_some()) {
                            hit.checked ^= true;
                        }
                        cx.notify();
                    }),
                ),
        );
        let value = hit.value.as_ref().map(|(value, origin)| {
            let from = match origin {
                Origin::Own => None,
                Origin::Default => Some("défaut".to_owned()),
                Origin::Scene(scene) => Some(format!("de {scene}")),
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .child(short(value.as_deref().unwrap_or("vide")))
                .children(from.map(|from| div().text_size(theme::text(10.)).text_color(rgb(palette.disabled)).child(from)))
        });
        let next = hit.next.as_ref().map(|next| {
            let (text, color) = match next {
                Err(error) => (error.clone(), palette.error),
                Ok(next) if entry.own.get(&self.batch.property) == (!next.omitted).then_some(&next.text) => ("inchangé".into(), palette.disabled),
                Ok(next) => (format!("→ {}{}", short(&next.text), if next.omitted { " (défaut)" } else { "" }), if hit.checked { crate::compare::Kind::Added.color() } else { palette.disabled }),
            };
            div().flex_none().text_color(rgb(color)).child(text)
        });
        let name = if path == "." { entry.name.clone() } else { path.clone() };
        row.pl(px(24.))
            .hover(|row| row.bg(rgb(palette.hover)))
            .child(check)
            .child(
                div()
                    .id(("batch-node", index))
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .children(self.property_point(format!("batch:node:{place}"), cx))
                    .child(div().min_w_0().truncate().child(name))
                    .child(div().flex_none().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(entry.class.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(error) = this.open_tab_at(Path::new(&scene), &path) {
                                this.status = error;
                            }
                            cx.notify();
                        }),
                    ),
            )
            .children(value)
            .children(next)
    }

    /// Shows the panel, ready to type.
    pub(crate) fn open_batch(&mut self, cx: &mut Context<Self>) {
        self.script.editing = false;
        self.reveal_panel(Panel::Nodes, cx);
        self.number_input = Some(NumberInput { target: InputTarget::Batch(Field::Query), text: self.batch.query.clone(), select_all: true });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    New,
    Undo,
    Redo,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_the_current_number_in_a_calculation() {
        assert_eq!(with_current("x * 1.5", Some("2.0")), Ok("3".into()));
        assert_eq!(with_current("1+sqrt(x)", Some("4")), Ok("3".into()));
        assert_eq!(with_current("x", Some("-2.5")), Ok("-2.5".into()));
        assert_eq!(with_current("2*3", Some("1")), Ok("6".into()));
        assert_eq!(with_current("x", Some("\"text\"")), Ok("x".into()), "a text stays a text");
        assert!(with_current("x +", Some("1")).is_err());
    }
}

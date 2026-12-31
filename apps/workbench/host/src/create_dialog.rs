//! Godot's « Créer un nouveau Node » dialog: every class of node that the
//! preview's Godot has, with the project's own classes, a search, the
//! favorites, the last ones used and what each is for.

use crate::classes::Class;
use crate::dimmed::Cover;
use crate::search::normalize;
use crate::{NodeKind, Workbench, icons, theme};
use gpui::{AnyElement, Context, Div, MouseButton, SharedString, Window, div, prelude::*, px, rgb, uniform_list};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

const ROW: f32 = 24.;
/// Godot keeps a few more; these fit without scrolling.
const RECENT: usize = 12;

/// A class of node of the running Godot.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct NodeClass {
    pub(crate) name: String,
    /// Empty for Node.
    pub(crate) parent: String,
    /// Whether a scene may hold one.
    pub(crate) creatable: bool,
    /// The script of a class of the project.
    #[serde(default)]
    pub(crate) script: Option<String>,
}

/// The dialog, while it is open.
#[derive(Default)]
pub(crate) struct CreateDialog {
    query: String,
    chosen: String,
    open: HashSet<String>,
    /// Whether the whole query is selected, as when the field opens again.
    all: bool,
    /// The selected nodes take the class, instead of a new node.
    change: bool,
}

/// What the dialog knows between two openings.
#[derive(Default)]
pub(crate) struct NodeClasses {
    /// Those of Godot, once the preview told them.
    engine: Vec<NodeClass>,
    asked: bool,
    pub(crate) dialog: Option<CreateDialog>,
    scroll: gpui::UniformListScrollHandle,
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    class: NodeClass,
    depth: usize,
    parent: bool,
    open: bool,
}

/// What a class is for, how it works, and whether Godot keeps it only for old projects.
fn docs(name: &str) -> Option<&'static [String]> {
    static DOCS: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    let docs = DOCS.get_or_init(|| serde_json::from_str(include_str!("node_docs.json")).expect("the file tools/node_docs.py wrote"));
    docs.get(name).map(Vec::as_slice)
}

/// Godot's classes, then those of the project that extend them.
fn with_project(engine: &[NodeClass], project: &[Class]) -> Vec<NodeClass> {
    let mut classes = engine.to_vec();
    // A class may extend another one of the project, in any order.
    loop {
        let known: HashSet<&str> = classes.iter().map(|class| class.name.as_str()).collect();
        let more: Vec<_> = project
            .iter()
            .filter(|class| known.contains(class.base.as_str()) && !known.contains(class.name.as_str()) && !class.path.starts_with("res://__workbench/"))
            .map(|class| NodeClass { name: class.name.clone(), parent: class.base.clone(), creatable: !class.is_abstract, script: Some(class.path.clone()) })
            .collect();
        if more.is_empty() {
            return classes;
        }
        classes.extend(more);
    }
}

/// How well a name answers the query: lower is better.
fn score(name: &str, query: &str) -> Option<(usize, usize)> {
    let name = normalize(name);
    let rank = if name == query {
        0
    } else if name.starts_with(query) {
        1
    } else if name.contains(query) {
        2
    } else {
        // « cshape » finds CollisionShape3D.
        let mut letters = name.chars();
        query.chars().all(|letter| letters.any(|next| next == letter)).then_some(3)?
    };
    Some((rank, name.len()))
}

/// The classes that match, with what they extend, as a tree.
fn rows(classes: &[NodeClass], query: &str, open: &HashSet<String>) -> Vec<Row> {
    let query = normalize(query.trim()).replace(' ', "");
    let parent_of = |name: &str| classes.iter().find(|class| class.name == name).map(|class| class.parent.as_str());
    let mut kept: Option<HashSet<&str>> = None;
    if !query.is_empty() {
        let scores: Vec<_> = classes.iter().filter_map(|class| Some((score(&class.name, &query)?.0, class.name.as_str()))).collect();
        // Loose matches only when nothing holds the query itself.
        let loosest = if scores.iter().any(|(rank, _)| *rank < 3) { 2 } else { 3 };
        let mut names = HashSet::new();
        for (_, name) in scores.into_iter().filter(|(rank, _)| *rank <= loosest) {
            let mut at = Some(name);
            while let Some(name) = at.filter(|name| !name.is_empty()) {
                names.insert(name);
                at = parent_of(name);
            }
        }
        kept = Some(names);
    }
    let mut children: BTreeMap<&str, Vec<&NodeClass>> = BTreeMap::new();
    for class in classes.iter().filter(|class| kept.as_ref().is_none_or(|kept| kept.contains(class.name.as_str()))) {
        children.entry(&class.parent).or_default().push(class);
    }
    for classes in children.values_mut() {
        classes.sort_by_key(|class| class.name.to_lowercase());
    }
    let mut rows = Vec::new();
    let mut left: Vec<(&NodeClass, usize)> = children.get("").into_iter().flatten().map(|class| (*class, 0)).collect();
    while let Some((class, depth)) = left.pop() {
        let below = children.get(class.name.as_str());
        let open = kept.is_some() || open.contains(&class.name);
        rows.push(Row { class: class.clone(), depth, parent: below.is_some(), open });
        if open {
            left.extend(below.into_iter().flatten().rev().map(|class| (*class, depth + 1)));
        }
    }
    rows
}

impl NodeClasses {
    /// The preview starts again: its classes may be others.
    pub(crate) fn forget(&mut self) {
        self.asked = false;
    }

    pub(crate) fn took(&mut self, classes: Vec<NodeClass>) {
        self.engine = classes;
    }

    /// The preview has told its classes, for the tests.
    pub(crate) fn known(&self) -> bool {
        !self.engine.is_empty()
    }
}

impl Workbench {
    fn node_class_list(&self) -> Vec<NodeClass> {
        with_project(&self.node_classes.engine, &self.classes.known)
    }

    /// The names of the rows shown, for the tests.
    pub(crate) fn create_rows(&self) -> Vec<String> {
        let Some(dialog) = &self.node_classes.dialog else { return Vec::new() };
        rows(&self.node_class_list(), &dialog.query, &dialog.open).into_iter().map(|row| row.class.name).collect()
    }

    pub(crate) fn create_chosen(&self) -> &str {
        self.node_classes.dialog.as_ref().map_or("", |dialog| &dialog.chosen)
    }

    pub(crate) fn open_create_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() || self.nodes.is_empty() && !self.document.is_empty() {
            return;
        }
        if !self.node_classes.asked {
            self.node_classes.asked = true;
            self.send("node_classes {}");
        }
        self.number_input = None;
        self.rename_input = None;
        self.command_search = None;
        self.cancel_placement();
        self.workspace_controls.close_menus();
        self.script.editing = false;
        let open = ["Node", "CanvasItem", "Node2D", "Node3D", "Control"].map(String::from).into();
        self.node_classes.dialog = Some(CreateDialog { chosen: "Node".into(), open, ..Default::default() });
        self.node_classes.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
        self.status.clear();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The same list, for another class of the selected nodes.
    pub(crate) fn open_type_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_change_type() {
            self.status = "Sélectionnez des nœuds de cette scène, qui ne sont pas des instances.".into();
            return;
        }
        let class = self.nodes.iter().find(|row| row.path == self.selection).map(|row| row.class.clone()).unwrap_or_default();
        self.open_create_dialog(window, cx);
        if let Some(dialog) = &mut self.node_classes.dialog {
            dialog.change = true;
            dialog.chosen = class;
        }
        self.show_chosen_class();
    }

    fn create_query(&mut self, change: impl FnOnce(&mut String)) {
        let classes = self.node_class_list();
        let Some(dialog) = &mut self.node_classes.dialog else { return };
        if std::mem::take(&mut dialog.all) {
            dialog.query.clear();
        }
        change(&mut dialog.query);
        let query = normalize(dialog.query.trim()).replace(' ', "");
        if query.is_empty() {
            return;
        }
        // The best one that can be created, a short name first.
        let best = classes.iter().filter(|class| class.creatable).filter_map(|class| Some((score(&class.name, &query)?, &class.name))).min();
        if let Some((_, name)) = best {
            dialog.chosen.clone_from(name);
        }
        self.show_chosen_class();
    }

    fn show_chosen_class(&mut self) {
        let Some(dialog) = &self.node_classes.dialog else { return };
        let rows = rows(&self.node_class_list(), &dialog.query, &dialog.open);
        if let Some(at) = rows.iter().position(|row| row.class.name == dialog.chosen) {
            self.node_classes.scroll.scroll_to_item(at, gpui::ScrollStrategy::Center);
        }
    }

    /// While the dialog is open, it takes every key.
    pub(crate) fn create_key(&mut self, key: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        if self.node_classes.dialog.is_none() {
            return false;
        }
        let classes = self.node_class_list();
        let dialog = self.node_classes.dialog.as_mut().expect("open");
        match key.key.as_str() {
            "escape" => self.node_classes.dialog = None,
            "enter" => self.create_chosen_class(cx),
            "up" | "down" => {
                let shown = rows(&classes, &dialog.query, &dialog.open);
                let at = shown.iter().position(|row| row.class.name == dialog.chosen).unwrap_or(0);
                let next = if key.key == "up" { at.saturating_sub(1) } else { (at + 1).min(shown.len().saturating_sub(1)) };
                if let Some(row) = shown.get(next) {
                    dialog.chosen.clone_from(&row.class.name);
                }
                self.show_chosen_class();
            }
            "left" => {
                let name = dialog.chosen.clone();
                dialog.open.remove(&name);
            }
            "right" => {
                let name = dialog.chosen.clone();
                dialog.open.insert(name);
            }
            "backspace" | "delete" => self.create_query(|query| _ = query.pop()),
            "a" if crate::keys::command(key.modifiers) => dialog.all = !dialog.query.is_empty(),
            "v" if crate::keys::command(key.modifiers) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.create_query(|query| query.push_str(text.trim()));
                }
            }
            _ if !key.modifiers.platform && !key.modifiers.control => {
                if let Some(text) = key.key_char.clone() {
                    self.create_query(|query| query.extend(text.chars().filter(|letter| !letter.is_control())));
                }
            }
            _ => {}
        }
        true
    }

    fn create_chosen_class(&mut self, cx: &mut Context<Self>) {
        let name = self.create_chosen().to_owned();
        self.create_class(&name);
        cx.notify();
    }

    /// Adds a node of this class under the selected one, or as the root of an
    /// empty scene. The dialog stays open when that is impossible.
    pub(crate) fn create_class(&mut self, name: &str) {
        let result = self.new_node_of(name);
        match result {
            Ok(()) => {
                self.node_classes.dialog = None;
                if let Err(error) = self.layout.used_node(name, RECENT) {
                    self.status = format!("Impossible d’enregistrer les nœuds récents. {error}");
                }
            }
            Err(error) => self.status = error,
        }
    }

    fn new_node_of(&mut self, name: &str) -> Result<(), String> {
        self.new_node_in(name, None, None)
    }

    /// Spike: the same edit with its parent and its name given, for `actions`.
    pub(crate) fn new_node_in(&mut self, name: &str, under: Option<&str>, called: Option<&str>) -> Result<(), String> {
        if self.busy() || self.pending_edit.is_some() || self.properties.pending_edit.is_some() {
            return Err("Attendez la fin de l’opération en cours.".into());
        }
        let classes = self.node_class_list();
        let find = |name: &str| classes.iter().find(|class| class.name == name);
        let class = find(name).ok_or("Choisissez une classe.")?;
        if !class.creatable {
            return Err(format!("{name} regroupe d’autres classes : choisissez l’une d’elles."));
        }
        // The class of Godot under those of the project, and what it extends.
        let mut chain = vec![class];
        while let Some(parent) = find(&chain[chain.len() - 1].parent) {
            chain.push(parent);
        }
        let native = chain.iter().find(|class| class.script.is_none()).ok_or("Cette classe n’étend aucun nœud de Godot.")?;
        let is = |name: &str| chain.iter().any(|class| class.name == name);
        let script = class.script.as_ref().map(|path| {
            let file = std::path::Path::new(path.trim_start_matches("res://"));
            (path.clone(), crate::relocate::uid(self.files.root(), file).unwrap_or_default())
        });
        if under.is_none() && self.node_classes.dialog.as_ref().is_some_and(|dialog| dialog.change) {
            let native = native.name.clone();
            return self.change_type(name, &native, script);
        }
        if self.document.is_empty() {
            if !is("Node3D") && !is("CanvasItem") {
                return Err(format!("L’aperçu n’ouvre pas encore une scène dont la racine est un {}. Choisissez un nœud 2D, 3D ou d’interface.", native.name));
            }
            let text = crate::projects::scene(name, &native.name, "");
            return self.create_root(text, script);
        }
        let parent = match (under, self.selected_paths.as_slice()) {
            (Some(path), _) => path.to_owned(),
            (None, [path]) => path.clone(),
            (None, []) => ".".into(),
            _ => return Err("Sélectionnez un seul parent pour le nouveau nœud.".into()),
        };
        let row = self.nodes.iter().find(|row| row.path == parent).ok_or("Le parent n’est plus dans la scène.")?;
        // A node's name and class live as long as the program: a few bytes for each one used.
        let kind = NodeKind::Class { class: native.name.clone().leak(), name: called.unwrap_or(name).to_owned().leak(), control: is("Control") };
        let live = self.live_paths();
        let change = if self.nodes.first().is_some_and(|root| root.inherited) {
            let base_ids: Vec<_> = self.nodes.iter().filter(|row| row.inherited).map(|row| row.base_id).collect();
            let parent = crate::document::inherited::ChildParent {
                path: &parent,
                index: row.child_count,
                id: (parent != "." && row.base_id != -1).then_some(row.base_id),
                base_ids: &base_ids,
            };
            self.document.create_inherited_child(kind, [0.; 3], &self.selected_paths, &live, parent)?
        } else {
            if !row.local {
                return Err("Ce nœud vient d’une autre scène : ouvrez-la pour lui ajouter un enfant.".into());
            }
            self.document.create_canvas_node(kind, [0.; 3], &self.selected_paths, &live, &parent, row.container)?
        };
        let change = match script {
            Some((path, uid)) => crate::document::with_script(change, &path, &uid)?,
            None => change,
        };
        self.stage_edit(change)
    }

    /// The first node of an empty scene.
    pub(crate) fn create_root(&mut self, text: String, script: Option<(String, String)>) -> Result<(), String> {
        let change = crate::SceneChange { text, before: Vec::new(), after: vec![".".into()], operation: crate::SceneOperation::Create, file: None };
        let change = match script {
            Some((path, uid)) => crate::document::with_script(change, &path, &uid)?,
            None => change,
        };
        self.stage_edit(change)
    }

    /// A class in the lists of the favorites and of the last ones used.
    fn short_list(&self, title: &'static str, names: &[String], cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let chosen = self.create_chosen().to_owned();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_1()
            .child(div().flex_none().text_size(theme::text(12.)).child(title))
            .child(
                div().id(title).flex_1().min_h_0().p_1().rounded(theme::small()).bg(rgb(palette.field)).overflow_y_scroll().children(names.iter().map(|name| {
                    let (pick, make) = (name.clone(), name.clone());
                    div()
                        .id(SharedString::from(format!("{title}-{name}")))
                        .relative()
                        .flex()
                        .items_center()
                        .gap_2()
                        .h(theme::tall(ROW))
                        .px_1()
                        .rounded(theme::small())
                        .cursor_pointer()
                        .when(*name == chosen, |row| row.bg(rgb(palette.selected)))
                        .hover(|row| row.bg(rgb(palette.hover)))
                        .children(self.point_of(format!("create:{title}{name}"), cx))
                        .child(self.class_picture(name))
                        .child(div().min_w_0().truncate().child(name.clone()))
                        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                            if let Some(dialog) = &mut this.node_classes.dialog {
                                dialog.chosen.clone_from(&pick);
                            }
                            this.show_chosen_class();
                            if event.click_count() == 2 {
                                this.create_class(&make);
                            }
                            cx.notify();
                        }))
                })),
            )
    }

    /// Godot's icon of a class. One of the project has that of the class it extends.
    fn class_picture(&self, name: &str) -> Div {
        let mut name = name;
        while let Some(class) = self.classes.known.iter().find(|class| class.name == name) {
            name = &class.base;
        }
        crate::godot::picture(name)
    }

    pub(crate) fn create_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let dialog = self.node_classes.dialog.as_ref()?;
        let palette = theme::get();
        let shown = rows(&self.node_class_list(), &dialog.query, &dialog.open);
        let chosen = dialog.chosen.clone();
        let creatable = shown.iter().any(|row| row.class.name == chosen && row.class.creatable);
        let favorites = self.layout.favorite_nodes();
        let favorite = favorites.contains(&chosen);
        let docs = docs(&chosen).unwrap_or_default();
        let script = self.classes.known.iter().find(|class| class.name == chosen).map(|class| class.path.clone());
        let room = window.viewport_size();
        let button = |id: &'static str, label: &'static str, main: bool, cx: &mut Context<Self>| theme::control(label, main).id(id).relative().w(px(120.)).flex().justify_center().children(self.point_of(id.into(), cx));
        let cancel = button("create:cancel", "Annuler", false, cx);
        let create = button("create:create", if dialog.change { "Changer" } else { "Créer" }, creatable, cx);
        let entity = cx.entity();
        let count = shown.len();
        let test = self.verify.is_some();
        let project: HashSet<String> = self.classes.known.iter().map(|class| class.name.clone()).collect();
        let pictures: Vec<String> = shown.iter().map(|row| row.class.name.clone()).collect();
        let bases: BTreeMap<String, String> = self.classes.known.iter().map(|class| (class.name.clone(), class.base.clone())).collect();
        let tree = uniform_list("create-tree", count, move |range, _, _| {
            range
                .map(|at| {
                    let row = &shown[at];
                    let name = row.class.name.clone();
                    let (pick, make, turn) = (entity.clone(), entity.clone(), entity.clone());
                    let (picked, folded) = (name.clone(), name.clone());
                    let mut icon = pictures[at].as_str();
                    while let Some(base) = bases.get(icon) {
                        icon = base;
                    }
                    div()
                        .id(("create-row", at))
                        .relative()
                        .w_full()
                        .h(theme::tall(ROW))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .pl(px(4. + row.depth as f32 * 14.))
                        .pr_2()
                        .rounded(theme::small())
                        .cursor_pointer()
                        .text_color(rgb(if row.class.creatable { palette.text } else { palette.disabled }))
                        .when(name == chosen, |line| line.bg(rgb(palette.selected)))
                        .hover(|line| line.bg(rgb(palette.hover)))
                        .children(test.then(|| {
                            let (entity, name) = (entity.clone(), name.clone());
                            crate::workspaces::hit_box(move |hitbox, cx| {
                                entity.update(cx, |this, _| {
                                    let point = this.test.mark(format!("create:row:{name}"), hitbox);
                                    this.test.points.insert(format!("create:row:{name}"), point);
                                });
                            })
                        }))
                        .child(div().flex_none().size(px(14.)).children(row.parent.then(|| {
                            div().size(px(12.)).id(("create-arrow", at)).relative()
                                .child(theme::icon(if row.open { "GuiTreeArrowDown" } else { "GuiTreeArrowRight" }, palette.muted).size(px(12.)))
                                .children(test.then(|| crate::godot::mark_point(&entity, format!("create:arrow:{name}"))))
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    turn.update(cx, |this, cx| {
                                        if let Some(dialog) = &mut this.node_classes.dialog
                                            && !dialog.open.remove(&folded)
                                        {
                                            dialog.open.insert(folded.clone());
                                        }
                                        cx.notify();
                                    });
                                })
                        })))
                        .child(crate::godot::picture(icon).when(!row.class.creatable, |icon| icon.opacity(0.5)))
                        .child(name.clone())
                        .children(project.contains(&name).then(|| {
                            let file = row.class.script.as_deref().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned();
                            div().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child(format!("({file})"))
                        }))
                        .on_click(move |event, _, cx| {
                            let double = event.click_count() == 2;
                            pick.update(cx, |this, cx| {
                                if let Some(dialog) = &mut this.node_classes.dialog {
                                    dialog.chosen.clone_from(&picked);
                                }
                                cx.notify();
                            });
                            if double {
                                make.update(cx, |this, cx| this.create_chosen_class(cx));
                            }
                        })
                        .into_any_element()
                })
                .collect::<Vec<AnyElement>>()
        })
        .track_scroll(&self.node_classes.scroll)
        .size_full();
        let field = div()
            .flex()
            .flex_1()
            .items_center()
            .h(theme::tall(28.))
            .px_2()
            .rounded(theme::small())
            .bg(rgb(palette.field))
            .border_1()
            .border_color(rgb(palette.accent))
            .child(if dialog.query.is_empty() {
                div().text_color(rgb(palette.disabled)).child("▏Nom d’une classe")
            } else if dialog.all {
                div().bg(rgb(palette.selected)).child(dialog.query.clone())
            } else {
                div().child(format!("{}▏", dialog.query))
            });
        let label = |text: &'static str| div().flex_none().text_size(theme::text(12.)).child(text);
        let window_box = div()
            .relative()
            .occlude()
            .w(px(860.).min(room.width - px(40.)))
            .h(px(600.).min(room.height - px(60.)))
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(theme::medium())
            .bg(rgb(palette.chrome))
            .border_1()
            .border_color(rgb(palette.border))
            .child(self.cover(Cover::Dialog, cx))
            .children(self.point_of("floating:create".into(), cx))
            .child(div().flex_none().text_center().font_weight(gpui::FontWeight::SEMIBOLD).child(if dialog.change { "Changer le type" } else if self.document.is_empty() { "Créer le nœud racine" } else { "Créer un nouveau Node" }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .w(px(210.))
                            .gap_2()
                            .child(self.short_list("Favoris :", favorites, cx))
                            .child(self.short_list("Récents :", self.layout.recent_nodes(), cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(label("Rechercher :"))
                            .child(
                                div().flex().flex_none().items_center().gap_2().child(field).child(
                                    theme::icon_control("Favorites", favorite)
                                        .size(theme::tall(28.))
                                        .id("create-favorite")
                                        .relative()
                                        .children(self.point_of("create:favorite".into(), cx))
                                        .tooltip(theme::hint(if favorite { "Retirer des favoris" } else { "Ajouter aux favoris" }))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let name = this.create_chosen().to_owned();
                                            if let Err(error) = this.layout.turn_favorite_node(&name) {
                                                this.status = format!("Impossible d’enregistrer les favoris. {error}");
                                            }
                                            cx.notify();
                                        })),
                                ),
                            )
                            .child(label("Correspondances :"))
                            .child(div().flex_1().min_h_0().p_1().rounded(theme::small()).bg(rgb(palette.field)).child(if self.node_classes.known() { tree.into_any_element() } else { div().p_2().text_color(rgb(palette.muted)).child("Lecture des classes de Godot…").into_any_element() }))
                            .child(label("Description :"))
                            .child(
                                div()
                                    .id("create-docs")
                                    .flex_none()
                                    .h(px(130.))
                                    .overflow_y_scroll()
                                    .p_2()
                                    .rounded(theme::small())
                                    .bg(rgb(palette.field))
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .text_size(theme::text(12.))
                                    .children(docs.get(2).map(|state| {
                                        div().text_color(rgb(palette.warning)).child(if state == "deprecated" { "Obsolète : Godot conseille une autre classe." } else { "Expérimentale : elle peut encore changer." })
                                    }))
                                    .children(script.map(|path| div().child(format!("Classe du projet : {path}"))))
                                    .children(docs.first().filter(|text| !text.is_empty()).map(|text| div().font_weight(gpui::FontWeight::SEMIBOLD).child(text.clone())))
                                    .children(docs.get(1).into_iter().flat_map(|text| text.lines()).map(|line| div().child(line.to_owned()))),
                            ),
                    ),
            )
            .children((!self.status.is_empty()).then(|| div().flex_none().text_size(theme::text(12.)).text_color(rgb(palette.warning)).child(self.status.clone())))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .gap_4()
                    .child(cancel.on_click(cx.listener(|this, _, _, cx| {
                        this.node_classes.dialog = None;
                        cx.notify();
                    })))
                    .child(create.on_click(cx.listener(|this, _, _, cx| this.create_chosen_class(cx)))),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x0000_0080))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(window_box),
        )
    }

    /// In place of the tree of a scene without any node: Godot's shortcuts to
    /// its first one.
    pub(crate) fn root_choice(&self, cx: &mut Context<Self>) -> Stateful {
        use crate::projects::Root;
        let palette = theme::get();
        let line = |id: String, picture: Div, label: String, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(id.clone()))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .gap_2()
                .h(theme::tall(30.))
                .px_2()
                .rounded(theme::medium())
                .bg(rgb(palette.control))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(palette.hover)))
                .children(self.point_of(id, cx))
                .child(picture)
                .child(div().min_w_0().truncate().child(label))
        };
        let root = |root: Root, label: &str, cx: &mut Context<Self>| {
            line(format!("root:{root:?}"), crate::godot::picture(root.class()), label.into(), cx).on_click(cx.listener(move |this, _, _, cx| {
                if this.busy() {
                    return;
                }
                if let Err(error) = this.create_root(root.scene(root.class()), None) {
                    this.status = error;
                }
                cx.notify();
            }))
        };
        div()
            .id("root-choice")
            .flex()
            .flex_col()
            // All the room: the list of the nodes under it has none.
            .flex_basis(px(0.))
            .flex_grow(100.)
            .min_h_0()
            .gap_2()
            .p_2()
            .overflow_y_scroll()
            .child("Créer un nœud racine :")
            .child(root(Root::Plane, "Scène 2D", cx))
            .child(root(Root::Space, "Scène 3D", cx))
            .child(root(Root::Interface, "Interface utilisateur", cx))
            .child(line("root:other".into(), div().flex().child(theme::icon(icons::ADD, palette.text)), "Autre nœud".into(), cx).on_click(cx.listener(|this, _, window, cx| this.open_create_dialog(window, cx))))
            .children((!self.layout.favorite_nodes().is_empty()).then(|| div().mt_2().text_color(rgb(palette.muted)).child("Favoris :")))
            .children(self.layout.favorite_nodes().iter().map(|name| {
                let class = name.clone();
                line(format!("root:favorite:{name}"), self.class_picture(name), name.clone(), cx).on_click(cx.listener(move |this, _, _, cx| {
                    if !this.node_classes.known() {
                        this.status = "Lecture des classes de Godot : recommencez dans un instant.".into();
                    } else {
                        this.create_class(&class);
                    }
                    cx.notify();
                }))
            }))
    }

    /// The favorites of an empty scene need the classes of Godot.
    pub(crate) fn follow_node_classes(&mut self) {
        if !self.node_classes.asked && !self.busy() && self.document.is_empty() {
            self.node_classes.asked = true;
            self.send("node_classes {}");
        }
    }
}

type Stateful = gpui::Stateful<Div>;

#[cfg(test)]
mod tests {
    use super::*;

    fn classes() -> Vec<NodeClass> {
        let class = |name: &str, parent: &str, creatable| NodeClass { name: name.into(), parent: parent.into(), creatable, script: None };
        vec![
            class("Node", "", true),
            class("Node3D", "Node", true),
            class("CollisionObject3D", "Node3D", false),
            class("Area3D", "CollisionObject3D", true),
            class("CollisionShape3D", "Node3D", true),
            class("CanvasItem", "Node", false),
            class("Node2D", "CanvasItem", true),
        ]
    }

    #[test]
    fn a_search_keeps_what_the_matches_extend() {
        let names = |query: &str, open: &[&str]| {
            let open = open.iter().map(|name| (*name).to_owned()).collect();
            rows(&classes(), query, &open).into_iter().map(|row| format!("{}{}", " ".repeat(row.depth), row.class.name)).collect::<Vec<_>>()
        };
        assert_eq!(names("", &[]), ["Node"]);
        assert_eq!(names("", &["Node"]), ["Node", " CanvasItem", " Node3D"]);
        assert_eq!(names("area", &[]), ["Node", " Node3D", "  CollisionObject3D", "   Area3D"]);
        assert_eq!(names("cshape", &[]), ["Node", " Node3D", "  CollisionShape3D"], "the letters in order");
        assert_eq!(names("collision", &[]).len(), 4, "no loose match beside true ones");
        assert!(score("Node2D", "node2d") < score("Node2D", "node") && score("Node2D", "node") < score("Node2D", "2d"));
    }

    #[test]
    fn the_classes_of_the_project_go_under_what_they_extend() {
        let class = |name: &str, base: &str| {
            let mut class = Class::default();
            (class.name, class.base, class.path) = (name.into(), base.into(), format!("res://{name}.gd"));
            class
        };
        let all = with_project(&classes(), &[class("Boss", "Enemy"), class("Enemy", "Area3D"), class("Save", "Resource")]);
        assert_eq!(all[7..].iter().map(|class| class.name.as_str()).collect::<Vec<_>>(), ["Enemy", "Boss"]);
        assert!(all[8].script.as_deref() == Some("res://Boss.gd"));
    }

    #[test]
    fn godot_explains_its_nodes() {
        assert!(docs("MeshInstance3D").unwrap()[0].contains("mesh"));
        assert!(docs("NotANode").is_none());
    }
}

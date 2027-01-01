//! Comparison: the open scene, unsaved edits included, next to its version in
//! a Git commit. The panel lists the nodes that differ and their values, the
//! tree marks them, and the view shows where they were. Nothing is written.

mod diff;
mod git;
pub(crate) mod scene;

use crate::fit::Fit;
use crate::layout::Panel;
use crate::workspaces::header_hint;
use crate::{Workbench, icons, theme};
pub(crate) use diff::Kind;
use diff::NodeDiff;
pub(crate) use diff::diff as between;
use git::{History, Version};
use gpui::{Context, Div, MouseButton, UniformListScrollHandle, div, prelude::*, px, rgb, uniform_list};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

const ROW: f32 = 22.;
/// The characters of a value shown at most.
const SHOWN: usize = 64;

impl Kind {
    pub(crate) fn color(self) -> u32 {
        let light = !crate::theme::dark();
        match self {
            Self::Added if light => 0x1d7a3c,
            Self::Removed if light => 0xb3261e,
            Self::Changed if light => 0x8f5200,
            Self::Added => 0x5fd38a,
            Self::Removed => 0xff6b6b,
            Self::Changed => 0xffb454,
        }
    }

    /// The letter Git's tools use.
    pub(crate) fn letter(self) -> &'static str {
        match self {
            Self::Added => "A",
            Self::Removed => "S",
            Self::Changed => "M",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Added => "ajouté",
            Self::Removed => "supprimé",
            Self::Changed => "modifié",
        }
    }
}

/// What Godot drew for a node.
#[derive(Clone, Debug, serde::Deserialize, PartialEq)]
pub(crate) struct Mark {
    pub(crate) path: String,
    pub(crate) kind: String,
    /// Its older place shows in red.
    pub(crate) moved: bool,
}

/// The older text, with the commit it comes from.
struct Older {
    version: Version,
    text: Arc<str>,
}

#[derive(Default)]
pub(crate) struct Comparison {
    scene: String,
    history: History,
    error: Option<String>,
    /// Read the history again: another scene, a save, or a return to the window.
    pub(crate) stale: bool,
    dirty: bool,
    /// The commit chosen in the list; none for the last one.
    chosen: Option<String>,
    older: Option<Older>,
    /// The text of today that `nodes` describes.
    compared: Option<Arc<str>>,
    nodes: Arc<Vec<NodeDiff>>,
    /// The differences by the path of today, for the tree.
    kinds: Arc<HashMap<String, Kind>>,
    /// The parents of a removed node.
    lost: Arc<HashSet<String>>,
    turn: usize,
    running: bool,
    /// The view does not show the differences.
    hidden: bool,
    /// Godot has the marks of `nodes`, or an older set.
    sent: bool,
    pub(crate) drawn: bool,
    /// Kept while Godot reads it.
    file: Option<tempfile::NamedTempFile>,
    pub(crate) marks: Vec<Mark>,
    scroll: UniformListScrollHandle,
}

/// What a background read brings back.
struct Found {
    history: History,
    older: Option<Older>,
}

fn load(root: &Path, scene: &str, chosen: Option<&str>) -> Result<Found, String> {
    let history = git::history(root, scene)?;
    let version = history.versions.iter().find(|version| Some(version.commit.as_str()) == chosen).or(history.versions.first());
    let older = version.map(|version| git::text(root, version).map(|text| Older { version: version.clone(), text: text.into() })).transpose()?;
    Ok(Found { history, older })
}

pub(crate) fn short(value: &str) -> String {
    let value = value.replace('\n', " ");
    if value.chars().count() <= SHOWN { value } else { value.chars().take(SHOWN - 1).chain(['…']).collect() }
}

/// The nodes for Godot to mark in the view.
pub(crate) fn marked(nodes: &[NodeDiff]) -> Vec<serde_json::Value> {
    let kind = |kind| match kind {
        Kind::Added => "added",
        Kind::Removed => "removed",
        Kind::Changed => "changed",
    };
    nodes.iter().map(|node| serde_json::json!({ "old": node.old, "new": node.new, "kind": kind(node.kind) })).collect()
}

fn count(nodes: &[NodeDiff]) -> String {
    let parts: Vec<_> = [Kind::Changed, Kind::Added, Kind::Removed]
        .into_iter()
        .filter_map(|kind| {
            let count = nodes.iter().filter(|node| node.kind == kind).count();
            (count > 0).then(|| format!("{count} {}{}", kind.label(), if count > 1 { "s" } else { "" }))
        })
        .collect();
    parts.join(" · ")
}

impl Comparison {
    /// How a node of the tree differs, while the panel is shown.
    pub(crate) fn kind(&self) -> (Arc<HashMap<String, Kind>>, Arc<HashSet<String>>) {
        (self.kinds.clone(), self.lost.clone())
    }

    fn summary(&self) -> String {
        if self.running && self.compared.is_none() {
            return "Lecture de Git…".into();
        }
        match (&self.error, &self.older) {
            (Some(_), _) | (None, None) => String::new(),
            (None, Some(_)) if self.nodes.is_empty() => "Aucune différence".into(),
            (None, Some(_)) => count(&self.nodes),
        }
    }

    /// The nodes and their changes, one per row.
    fn rows(&self) -> Vec<(usize, Option<usize>)> {
        let nodes = self.nodes.iter().enumerate();
        nodes.flat_map(|(index, node)| std::iter::once((index, None)).chain((0..node.changes.len()).map(move |change| (index, Some(change))))).collect()
    }

    pub(crate) fn busy(&self) -> bool {
        self.running || self.stale
    }

    /// Whether Godot still has to draw the marks, for the tests.
    pub(crate) fn waiting(&self) -> bool {
        self.file.is_some() || !self.scene.is_empty() && !self.drawn
    }

    /// The nodes that differ, as lines, for the tests.
    pub(crate) fn lines(&self) -> Vec<String> {
        let show = |value: &Option<String>| value.clone().unwrap_or_else(|| "-".into());
        let changes = |node: &NodeDiff| -> Vec<String> { node.changes.iter().map(|change| format!("{}: {} > {}", change.name, show(&change.before), show(&change.after))).collect() };
        self.nodes.iter().map(|node| format!("{} {} [{}]", node.kind.letter(), node.path(), changes(node).join("; "))).collect()
    }

    /// The commits and the other scenes listed, for the tests.
    pub(crate) fn listed(&self) -> (Vec<&str>, &[String]) {
        (self.history.versions.iter().map(|version| version.subject.as_str()).collect(), &self.history.changed)
    }

    fn set_nodes(&mut self, nodes: Vec<NodeDiff>) {
        self.kinds = Arc::new(nodes.iter().filter_map(|node| Some((node.new.clone()?, node.kind))).collect());
        let above = |node: &NodeDiff| node.path().rsplit_once('/').map_or(".", |(parent, _)| parent).to_owned();
        self.lost = Arc::new(nodes.iter().filter(|node| node.kind == Kind::Removed).map(above).collect());
        self.nodes = Arc::new(nodes);
        self.drawn = false;
    }
}

impl Workbench {
    /// Keeps the comparison up to date with the scene while its panel shows.
    pub(crate) fn follow_comparison(&mut self, cx: &mut Context<Self>) {
        if !self.panel_shown(Panel::Compare) {
            if std::mem::take(&mut self.compare.sent) {
                self.send("compare {}");
            }
            if !self.compare.scene.is_empty() {
                let hidden = self.compare.hidden;
                self.compare = Comparison { hidden, turn: self.compare.turn + 1, ..Comparison::default() };
            }
            return;
        }
        if self.compare.scene != self.scene {
            let (hidden, turn, sent) = (self.compare.hidden, self.compare.turn, self.compare.sent);
            self.compare = Comparison { scene: self.scene.clone(), stale: true, hidden, turn, sent, ..Comparison::default() };
        }
        let dirty = self.document.dirty();
        if self.compare.dirty && !dirty {
            self.compare.stale = true;
        }
        self.compare.dirty = dirty;
        if self.compare.running {
            return;
        }
        if std::mem::take(&mut self.compare.stale) {
            self.load_comparison(cx);
        } else if self.compare.older.is_some() && self.compare.compared.as_deref() != Some(self.document.text()) && self.viewport_drag.is_none() {
            self.compare_texts(cx);
        } else {
            self.show_comparison();
        }
    }

    fn load_comparison(&mut self, cx: &mut Context<Self>) {
        self.compare.turn += 1;
        self.compare.running = true;
        let (turn, root, scene, chosen) = (self.compare.turn, self.files.root().to_path_buf(), self.scene.clone(), self.compare.chosen.clone());
        let work = cx.background_spawn(async move { load(&root, &scene, chosen.as_deref()) });
        cx.spawn(async move |entity, cx| {
            let found = work.await;
            entity
                .update(cx, |this, cx| {
                    if this.compare.turn != turn {
                        return;
                    }
                    this.compare.running = false;
                    match found {
                        Ok(Found { history, older }) => {
                            let same = |older: &Older| this.compare.older.as_ref().is_some_and(|known| known.version == older.version);
                            if !older.as_ref().is_some_and(same) {
                                this.compare.compared = None;
                            }
                            (this.compare.history, this.compare.older, this.compare.error) = (history, older, None);
                            if this.compare.older.is_none() {
                                this.compare.set_nodes(Vec::new());
                            }
                        }
                        Err(error) => {
                            (this.compare.history, this.compare.older, this.compare.error) = (History::default(), None, Some(error));
                            this.compare.set_nodes(Vec::new());
                        }
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn compare_texts(&mut self, cx: &mut Context<Self>) {
        let Some(older) = &self.compare.older else { return };
        self.compare.turn += 1;
        self.compare.running = true;
        let (turn, old, new) = (self.compare.turn, older.text.clone(), Arc::<str>::from(self.document.text()));
        let text = new.clone();
        let work = cx.background_spawn(async move { diff::diff(&old, &new) });
        cx.spawn(async move |entity, cx| {
            let nodes = work.await;
            entity
                .update(cx, |this, cx| {
                    if this.compare.turn != turn {
                        return;
                    }
                    this.compare.running = false;
                    this.compare.compared = Some(text);
                    let (nodes, error) = match nodes {
                        Ok(nodes) => (nodes, None),
                        Err(error) => (Vec::new(), Some(error)),
                    };
                    this.compare.error = error;
                    this.compare.set_nodes(nodes);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    /// Sends Godot the older scene and the nodes to mark in the view.
    fn show_comparison(&mut self) {
        if self.compare.drawn || self.busy() || self.compare.compared.is_none() {
            return;
        }
        self.compare.drawn = true;
        self.compare.marks.clear();
        let Some(older) = self.compare.older.as_ref().filter(|_| !self.compare.hidden && !self.compare.nodes.is_empty()) else {
            if std::mem::take(&mut self.compare.sent) {
                self.send("compare {}");
            }
            return;
        };
        let nodes = marked(&self.compare.nodes);
        let exists = |path: &str| path.strip_prefix("res://").is_some_and(|path| self.preview.join(path).exists());
        let text = scene::openable(&older.text, self.document.text(), if self.canvas_scene() { "Node2D" } else { "Node3D" }, exists);
        let version = format!("{}:{}", older.version.commit, older.version.path);
        let file = tempfile::Builder::new().prefix("__workbench_older_").suffix(".tscn").tempfile_in(&self.preview).and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.flush()?;
            Ok(file)
        });
        match file {
            Ok(file) => {
                let name = file.path().file_name().and_then(|name| name.to_str()).unwrap_or_default();
                let payload = serde_json::json!({ "version": version, "file": format!("res://{name}"), "nodes": nodes });
                self.send(&format!("compare {payload}"));
                self.compare.file = Some(file);
                self.compare.sent = true;
            }
            Err(error) => self.status = format!("L’ancienne version ne se montre pas dans la vue. {error}"),
        }
    }

    pub(crate) fn on_compared(&mut self, error: Option<String>, marks: Vec<Mark>) {
        self.compare.file = None;
        if let Some(error) = error {
            self.status = error;
        }
        self.compare.marks = marks;
    }

    fn choose_version(&mut self, commit: &str) {
        let first = self.compare.history.versions.first().is_some_and(|version| version.commit == commit);
        self.compare.chosen = (!first).then(|| commit.to_owned());
        self.compare.stale = true;
    }

    /// The commits of the scene, then the other scenes that changed.
    fn comparison_versions(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let palette = theme::get();
        let compare = &self.compare;
        let shown = compare.older.as_ref().map(|older| older.version.commit.clone());
        let title = |text: &'static str| div().px_2().pt_1().text_size(theme::text(10.)).text_color(rgb(palette.muted)).child(text);
        let row = |active: bool| {
            div()
                .relative()
                .px_2()
                .py(px(2.))
                .flex()
                .flex_col()
                .cursor_pointer()
                .bg(rgb(if active { palette.selected } else { palette.panel }))
                .hover(|row| row.bg(rgb(palette.hover)))
        };
        let versions = compare.history.versions.iter().enumerate().map(|(index, version)| {
            let commit = version.commit.clone();
            row(shown.as_ref() == Some(&version.commit))
                .id(("compare-version", index))
                .tooltip(theme::hint(format!("{} · {}", &version.commit[..version.commit.len().min(9)], version.subject)))
                .children(self.property_point(format!("compare:version:{}", version.subject), cx))
                .child(div().truncate().text_size(theme::text(12.)).child(version.subject.clone()))
                .child(div().text_size(theme::text(10.)).text_color(rgb(palette.muted)).child(if index == 0 { format!("{} · dernier commit", version.date) } else { version.date.clone() }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.choose_version(&commit);
                        cx.notify();
                    }),
                )
        });
        let versions: Vec<_> = versions.collect();
        let others: Vec<_> = compare.history.changed.iter().filter(|scene| **scene != self.scene).cloned().collect();
        let others: Vec<_> = others
            .into_iter()
            .enumerate()
            .map(|(index, scene)| {
                let label = scene.clone();
                row(false)
                    .id(("compare-scene", index))
                    .children(self.property_point(format!("compare:scene:{scene}"), cx))
                    .child(div().truncate().text_size(theme::text(12.)).child(label))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(error) = this.open_tab(Path::new(&scene)) {
                                this.status = error;
                            }
                            cx.notify();
                        }),
                    )
            })
            .collect();
        div()
            .id("compare-versions")
            .w(px(230.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .bg(rgb(palette.panel))
            .border_r_1()
            .border_color(rgb(palette.border))
            .children((!versions.is_empty()).then(|| title("COMPARER AVEC")))
            .children(versions)
            .children((!others.is_empty()).then(|| title("AUTRES SCÈNES MODIFIÉES")))
            .children(others)
    }

    pub(crate) fn compare_panel(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let compare = &self.compare;
        let rows = Arc::new(compare.rows());
        let shown = !compare.hidden;
        let name = Fit::new("Dans la vue").or_icon(theme::icon("GuiVisibilityVisible", theme::get().text), px(16.));
        let replaced = name.replaced();
        let view = div().relative().min_w_0().children(self.point_of("compare:view".into(), cx)).child(
            theme::control("", shown).w_full().child(name).id("compare-view").h(theme::tall(22.)).text_size(theme::text(11.)).tooltip(move |_, cx| theme::tooltip(cx, header_hint(replaced.get().then_some("Dans la vue"), None, "Montrer les différences dans la vue 2D ou 3D"))).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.compare.hidden ^= true;
                    this.compare.drawn = false;
                    cx.notify();
                }),
            ),
        );
        let again = theme::icon_quiet(icons::RELOAD).id("compare-reload").relative().children(self.point_of("compare:reload".into(), cx)).size(theme::tall(22.)).tooltip(theme::hint("Relire l’historique Git")).on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.compare.stale = true;
                cx.notify();
            }),
        );
        let message = match &compare.error {
            Some(error) => Some(error.clone()),
            None if compare.busy() => None,
            None if compare.older.is_none() => Some("Cette scène n’est encore dans aucun commit.".into()),
            None if compare.nodes.is_empty() => Some("La scène ouverte est la même que dans ce commit.".into()),
            None => None,
        };
        let entity = cx.entity().downgrade();
        let list = uniform_list("compare-nodes", rows.len(), move |range, _, cx| {
            let Some(entity) = entity.upgrade() else { return Vec::new() };
            entity.update(cx, |this, cx| range.map(|index| this.compare_row(rows[index], cx)).collect())
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.field))
            .child(self.pane_header(Panel::Compare, compare.summary(), Some([theme::tool_group().flex_initial().min_w_0().child(view), theme::tool_group().child(again)]), cx))
            .child(
                div().flex().flex_1().min_h_0().child(self.comparison_versions(cx)).child(match message {
                    Some(message) => div().flex_1().min_w_0().p_3().text_size(theme::text(12.)).text_color(rgb(palette.muted)).child(message),
                    None => div().flex_1().min_w_0().h_full().child(list.track_scroll(&compare.scroll).size_full()),
                }),
            )
    }

    fn compare_row(&self, (index, change): (usize, Option<usize>), cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let row = div().relative().h(theme::tall(ROW)).w_full().px_3().flex().items_center().gap_2().text_size(theme::text(12.));
        let Some(node) = self.compare.nodes.get(index) else { return row };
        if let Some(change) = change {
            let Some(change) = node.changes.get(change) else { return row };
            let value = |value: &Option<String>, color: u32| match value {
                Some(value) => div().min_w_0().truncate().text_color(rgb(color)).child(short(value)),
                None => div().flex_none().text_color(rgb(palette.disabled)).child("par défaut"),
            };
            let row = row.pl(px(36.)).text_size(theme::text(11.)).child(div().flex_none().text_color(rgb(palette.muted)).child(change.name.clone()));
            // A new order has no older value to show.
            if change.name == "Ordre" {
                return row.child(value(&change.after, Kind::Changed.color()));
            }
            return row
                .child(value(&change.before, Kind::Removed.color()))
                .child(div().flex_none().text_color(rgb(palette.muted)).child("→"))
                .child(value(&change.after, Kind::Added.color()));
        }
        let path = node.path().to_owned();
        let (above, name) = path.rsplit_once('/').map_or((None, path.clone()), |(above, name)| (Some(above.to_owned()), name.to_owned()));
        let name = if name == "." { "Racine".to_owned() } else { name };
        let target = node.new.clone();
        let active = target.as_ref().is_some_and(|path| self.selected_paths.contains(path));
        row.bg(rgb(if active { palette.selected } else { palette.panel }))
            .when(target.is_some(), |row| row.cursor_pointer().hover(|row| row.bg(rgb(palette.hover))))
            .children(self.property_point(format!("compare:node:{path}"), cx))
            .child(div().w(px(12.)).flex_none().text_color(rgb(node.kind.color())).font_weight(gpui::FontWeight::SEMIBOLD).child(node.kind.letter()))
            .child(div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).when(node.kind == Kind::Removed, |name| name.line_through()).child(name))
            .children((!node.class.is_empty()).then(|| div().flex_none().text_color(rgb(palette.muted)).child(node.class.clone())))
            .children(above.map(|above| div().min_w_0().truncate().text_size(theme::text(10.)).text_color(rgb(palette.disabled)).child(format!("dans {above}"))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    match &target {
                        Some(path) => this.select(path, false),
                        None => this.status = "Ce nœud n’est plus dans la scène.".into(),
                    }
                    cx.notify();
                }),
            )
    }
}

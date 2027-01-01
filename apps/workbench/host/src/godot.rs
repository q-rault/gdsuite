//! The Godot interface: the window drawn as Godot 4.8's editor draws it. Its
//! sizes were read from the running editor, with `tests/godot_shot.sh`. What
//! GDSuite Workbench adds stays one step away: the Workbench menu holds its
//! tools, and a dock's ⋮ moves it anywhere.

use crate::document::Mark;
use crate::commands::Command;
use crate::fit::Fit;
use crate::inspector::{InputTarget, NumberInput};
use crate::layout::Panel;
use crate::workspaces::DragLabel;
use crate::{SceneNode, Workbench, icons, theme};
use gpui::{App, Context, Div, MouseButton, SharedString, Stateful, Window, div, prelude::*, px, rgb};
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The font of Godot's editor.
pub const FONT: &str = "Inter";
/// The gap between the docks, and around them.
pub const GAP: f32 = 3.;
pub const MARGIN: f32 = 4.;
/// The title bar, with the margins above and under it.
pub const TITLE_BAR: f32 = 41.;
const TAB_BAR: f32 = 33.;
const BUTTON: f32 = 28.;
const BOTTOM_BAR: f32 = 40.;
pub const ROW: f32 = 23.;
/// The lines that join a node to its parents, on the way to the selected one.
const BRANCH: f32 = 0.2;
/// The lines that join the selected row to its children.
const CHILDREN: f32 = 0.1;
/// The header of a class in the inspector.
const CATEGORY: f32 = 0.075;
/// The row under the pointer.
pub const HOVER: f32 = 0.042;

pub fn load_font(cx: &mut App) {
    let fonts = [
        include_bytes!("fonts/Inter_Regular.ttf").as_slice(),
        include_bytes!("fonts/Inter_Medium.ttf").as_slice(),
        include_bytes!("fonts/Inter_SemiBold.ttf").as_slice(),
        include_bytes!("fonts/Inter_Bold.ttf").as_slice(),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts.map(Cow::Borrowed).to_vec()) {
        eprintln!("ERROR: la police Inter est indisponible. {error}");
    }
}

/// What the Godot interface keeps between two frames.
pub struct GodotInterface {
    /// The project's name, for the title bar.
    project: String,
    /// The nodes whose children are hidden in the tree.
    collapsed: HashSet<String>,
    pub(crate) node_filter: String,
    pub(crate) property_filter: String,
    /// The Signals tab of the inspector is shown.
    pub(crate) signals: bool,
    /// The bottom panel to open again.
    bottom: Panel,
}

impl GodotInterface {
    pub fn new(project: &Path) -> Self {
        Self {
            project: crate::projects::Project::read(project).map(|project| project.name).unwrap_or_default(),
            collapsed: HashSet::new(),
            node_filter: String::new(),
            property_filter: String::new(),
            signals: false,
            bottom: Panel::Output,
        }
    }
}

/// An icon with its own colors.
pub(crate) fn picture(name: &str) -> Div {
    div().flex_none().size(px(16.)).children(icons::path(name).map(|path| icons::picture(&path, 16.)))
}

/// The icon of the scene's root, read from its text.
fn root_class(text: &str) -> &str {
    text.lines()
        .find(|line| line.starts_with("[node "))
        .and_then(|line| line.split(" type=\"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or("PackedScene")
}

fn button(icon: &str, enabled: bool) -> Div {
    theme::icon_action(icon, enabled).w(theme::tall(BUTTON)).h(theme::tall(BUTTON)).rounded(px(4.))
}

/// A search field, as Godot draws it: a hint or the text, then the loupe.
fn search_text(input: Option<&NumberInput>, value: &str, hint: &str) -> (String, bool) {
    match input {
        Some(input) if input.select_all && input.text.is_empty() => ("▏".into(), true),
        Some(input) => (format!("{}{}", input.text, if input.select_all { "" } else { "▏" }), true),
        None if value.is_empty() => (hint.to_owned(), false),
        None => (value.to_owned(), true),
    }
}

/// The rows of the tree: without the children of closed nodes, or, with a
/// filter, the nodes whose name or class holds it, with their parents.
fn shown_rows(nodes: &[SceneNode], collapsed: &HashSet<String>, filter: &str) -> Vec<usize> {
    if !filter.is_empty() {
        let filter = filter.to_lowercase();
        let mut keep = vec![false; nodes.len()];
        // The parents of the row being read, by depth.
        let mut parents: Vec<usize> = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            parents.truncate(node.depth);
            if node.name.to_lowercase().contains(&filter) || node.class.to_lowercase().contains(&filter) {
                keep[index] = true;
                parents.iter().for_each(|&parent| keep[parent] = true);
            }
            parents.push(index);
        }
        return (0..nodes.len()).filter(|&index| keep[index]).collect();
    }
    let mut hidden_under: Option<usize> = None;
    let mut rows = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        if hidden_under.is_some_and(|depth| node.depth > depth) {
            continue;
        }
        hidden_under = collapsed.contains(&node.path).then_some(node.depth);
        rows.push(index);
    }
    rows
}

/// What the tree draws on the left of a row, for each depth: the line that goes
/// down to the selected node, and the one that turns to it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Branch {
    /// The depths whose line crosses the row.
    down: u64,
    /// The depth whose line ends here.
    turn: Option<usize>,
    /// The line from the selected row to its children, which this row is on.
    family: Option<Family>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Family {
    depth: usize,
    child: bool,
    last: bool,
}

/// The lines of each row, from the depths of the rows.
pub(crate) fn branches(depths: &[usize], selected: Option<usize>) -> Vec<Branch> {
    let mut lines = vec![Branch::default(); depths.len()];
    let Some(mut child) = selected.filter(|&row| row < depths.len()) else { return lines };
    let depth = depths[child];
    let end = (child + 1..depths.len()).find(|&row| depths[row] <= depth).unwrap_or(depths.len());
    if let Some(last) = (child + 1..end).rev().find(|&row| depths[row] == depth + 1) {
        for row in child + 1..=last {
            lines[row].family = Some(Family { depth, child: depths[row] == depth + 1, last: row == last });
        }
    }
    while let Some(parent) = (0..child).rev().find(|&row| depths[row] < depths[child]) {
        let depth = depths[parent];
        for line in &mut lines[parent + 1..child] {
            line.down |= 1u64.checked_shl(depth as u32).unwrap_or(0);
        }
        lines[child].turn = Some(depth);
        child = parent;
    }
    lines
}

impl Workbench {
    /// The text a filter uses: as it is typed.
    pub(crate) fn filter_text<'a>(&'a self, target: InputTarget, kept: &'a str) -> &'a str {
        match &self.number_input {
            Some(input) if input.target == target => if input.select_all { kept } else { &input.text },
            _ => kept,
        }
    }

    pub(crate) fn point_of(&self, name: String, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.verify.is_some().then(|| {
            mark_point(&cx.entity(), name)
        })
    }

    /// A button that runs a command, with Godot's words in its tooltip.
    fn command_button(&self, icon: &str, label: &str, command: Command, enabled: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        button(icon, enabled)
            .id(SharedString::from(format!("godot-{command:?}")))
            .relative()
            .children(self.point_of(format!("godot:{}", command.label()), cx))
            .tooltip(theme::hint(self.tip(label, command)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                if enabled {
                    this.run_command(command, window, cx);
                }
            }))
    }

    /// The title bar: the scene and the project, the main areas, the run buttons.
    pub(crate) fn godot_title_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let scene = self.new_scene_title(self.tabs.active).map_or_else(|| Path::new(&self.scene).file_name().unwrap_or_default().to_string_lossy().into_owned(), str::to_owned);
        let mark = if self.document.dirty() { "(*) " } else { "" };
        let title = if self.godot.project.is_empty() { format!("{mark}{scene}") } else { format!("{mark}{scene} - {}", self.godot.project) };
        let canvas = self.canvas_scene();
        let view = self.panel_shown(Panel::Viewport);
        let extra = |panel: Panel| self.layout.dock.as_ref().is_some_and(|dock| dock.contains(panel));
        let areas = [
            ("2D", "2D", view && canvas, (!canvas).then_some("Cette scène est en 3D"), Command::ShowView),
            ("3D", "3D", view && !canvas, canvas.then_some("Cette scène est en 2D"), Command::ShowView),
            ("Script", "Script", self.panel_shown(Panel::Script), None, Command::ShowScript),
            ("Game", "Jeu", false, None, Command::ShowGame),
        ];
        let running = self.launching();
        // A large text makes them no higher than the bar.
        let tall = theme::tall(TAB_BAR).min(px(TITLE_BAR));
        // The window's three buttons, which full screen hides.
        let start = px(if window.is_fullscreen() { 8. } else { 81. });
        div()
            .flex_none()
            .h(px(TITLE_BAR))
            .w_full()
            .pb(px(4.))
            .pt(px(4.))
            .px(px(MARGIN))
            .flex()
            .items_center()
            .bg(rgb(palette.window))
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 { window.titlebar_double_click() } else { crate::move_window(window) }
            })
            .child(
                // The areas stay in the middle of the window while the buttons on the right leave
                // them room. Then the title gives its own, and at last the areas scroll.
                div().flex_1().min_w(start).child(div().w_full().pl(start).flex().justify_center().child(
                    div().min_w_0().truncate().font_weight(gpui::FontWeight::BOLD).children(self.point_of("godot:title".into(), cx)).relative().child(title),
                )),
            )
            .child(
                div()
                    .id("godot-areas")
                    .flex()
                    .min_w_0()
                    .overflow_x_scroll()
                    .children(areas.map(|(icon, label, active, unavailable, command)| {
                        let color = if active { palette.accent } else if unavailable.is_some() { palette.disabled } else { palette.text };
                        div()
                            .id(label)
                            .relative()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(3.))
                            .h(tall)
                            .px(px(9.5))
                            .rounded(px(4.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(color))
                            .when(unavailable.is_none(), |area| area.cursor_pointer().hover(|style| style.bg(rgb(palette.panel))))
                            .children(self.point_of(format!("area:{label}"), cx))
                            .tooltip(theme::hint(unavailable.map_or_else(|| self.tip(command.label().as_str(), command), str::to_owned)))
                            .child(theme::icon(icon, color))
                            .child(label)
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if unavailable.is_none() {
                                    this.run_command(command, window, cx);
                                }
                            }))
                    }))
                    // Godot opens these in windows of their own. Here they take the main area.
                    .children([Panel::Project, Panel::Export].into_iter().filter(|panel| extra(*panel)).map(|panel| {
                        let active = self.panel_shown(panel);
                        let color = if active { palette.accent } else { palette.text };
                        div()
                            .id(panel.label())
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_1()
                            .h(tall)
                            .px(px(9.5))
                            .cursor_pointer()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(color))
                            .child(panel.label())
                            .relative()
                            .children(self.point_of(format!("godot:tab:{panel:?}"), cx))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.reveal_panel(panel, cx);
                            }))
                            .child(theme::icon_quiet(icons::CLOSE).size(theme::tall(18.)).relative().children(self.point_of(format!("godot:close:{panel:?}"), cx)).on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.update_layout(cx, |layout| layout.toggle(panel));
                            })))
                    })),
            )
            .child(
                // Never narrower than its buttons, which would go over the areas.
                div()
                    .flex_1()
                    .flex()
                    .justify_end()
                    .gap_1()
                    .children(self.agent_button(cx))
                    .child(self.command_button("MainPlay", "Lancer le projet", Command::RunProject, true, cx))
                    .child(if self.debugger.stopped() {
                        self.command_button(icons::DEBUG_CONTINUE, "Continuer le jeu", Command::DebugContinue, true, cx)
                    } else {
                        self.command_button(icons::PAUSE, "Mettre le jeu en pause", Command::DebugPause, self.debugger.can_run(Command::DebugPause), cx)
                    })
                    .child(self.command_button(icons::STOP, "Arrêter le jeu", Command::StopRun, running, cx))
                    .child(div().w(px(4.)))
                    .child(self.command_button("PlayScene", "Lancer la scène ouverte", Command::RunScene, true, cx).mr(px(8.)))
                    .child(self.frame_buttons(cx)),
            )
    }

    /// The tabs of a dock, each one a place to drag the dock from.
    pub(crate) fn godot_dock_tabs(&self, active: Panel, panels: &[Panel], cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        // The docks that Godot opens beside these, as long as they are nowhere else.
        let beside = [(Panel::Inspector, Panel::Groups), (Panel::Files, Panel::History)]
            .into_iter()
            .find(|(home, panel)| panels.contains(home) && !self.layout.dock.as_ref().is_some_and(|dock| dock.contains(*panel)))
            .map(|(_, panel)| panel);
        let import = panels.contains(&Panel::Scene) && !self.layout.dock.as_ref().is_some_and(|dock| dock.contains(Panel::Import));
        // Three tabs fit in a dock of the usual width.
        let several = panels.len() + usize::from(active == Panel::Inspector) + usize::from(import) + usize::from(beside.is_some()) > 2;
        let tab = |label: &'static str, shown: bool, cx: &mut Context<Self>| {
            div()
                .id(label)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .h_full()
                .px(px(if several { 9. } else { 16. }))
                .rounded_t(px(4.))
                .cursor_pointer()
                .text_color(rgb(if shown { palette.text } else { palette.muted }))
                .when(shown, |tab| tab.bg(rgb(palette.panel)))
                .when(!shown, |tab| tab.hover(|style| style.text_color(rgb(palette.text))))
                .children(self.point_of(format!("dock:{label}"), cx))
                .child(label)
        };
        let signals = active == Panel::Inspector && self.godot.signals;
        let moving = self.panel_menu_open(active);
        let current = Some(if signals { panels.len() } else { panels.iter().position(|panel| *panel == active).unwrap_or(0) });
        let mut tabs: Vec<gpui::AnyElement> = Vec::new();
        tabs.extend(panels.iter().copied().map(|panel| {
            let entity = cx.entity();
            tab(panel.godot_label(), panel == active && !signals, cx)
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.godot.signals = false;
                    if event.click_count() == 2 {
                        this.expand_panel(panel, cx);
                    } else {
                        this.update_layout(cx, |layout| layout.activate(panel));
                    }
                }))
                .on_drag(panel, move |panel, _, _, cx| {
                    entity.update(cx, |this, cx| this.start_moving(*panel, cx));
                    cx.new(|_| DragLabel(panel.godot_label().into()))
                })
        }).map(IntoElement::into_any_element));
        tabs.extend((active == Panel::Inspector).then(|| {
            tab("Signaux", signals, cx).on_click(cx.listener(|this, _, _, cx| {
                this.godot.signals = true;
                this.signal_picker.get_or_insert_default();
                cx.notify();
            }))
        }).map(IntoElement::into_any_element));
        tabs.extend(import.then(|| {
            tab("Importer", false, cx).on_click(cx.listener(|this, _, _, cx| {
                this.show_import(cx);
                cx.notify();
            }))
        }).map(IntoElement::into_any_element));
        tabs.extend(beside.map(|panel| {
            tab(panel.godot_label(), false, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.reveal_panel(panel, cx);
                cx.notify();
            }))
        }).map(IntoElement::into_any_element));
        div()
            .flex()
            .flex_none()
            .w_full()
            .h(theme::tall(TAB_BAR))
            .bg(rgb(palette.window))
            // In a narrow dock the tabs scroll: its menu stays in reach.
            .child(self.strip(crate::workspaces::strip_name("dock", panels), current, (0., if several { 8. } else { 15. }), tabs, cx).h_full())
            .child(div().flex_1())
            .child(
                theme::icon_quiet("GuiTabMenuHl")
                    .h(theme::tall(TAB_BAR))
                    .flex_none()
                    .when(moving, |button| button.bg(rgb(palette.selected)))
                    .id(SharedString::from(format!("dock-menu-{active:?}")))
                    .relative()
                    .children(self.point_of(format!("dock-menu:{}", active.godot_label()), cx))
                    .tooltip(theme::hint("Placer, agrandir ou masquer ce panneau"))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| this.open_panel_menu(active, event.position(), cx))),
            )
    }

    /// The class of the root of an open scene.
    pub(crate) fn tab_class(&self, index: usize) -> String {
        match self.tabs.entries[index].as_ref() {
            Some(tab) if index != self.tabs.active => root_class(tab.document.text()).to_owned(),
            _ => self.nodes.first().map_or("PackedScene".into(), |root| root.class.clone()),
        }
    }

    pub(crate) fn signals_shown(&self) -> bool {
        (theme::godot() || self.layout.interface() == crate::commands::ProfileId::Object) && self.godot.signals
    }

    /// The tabs of the open scenes, above the main area.
    pub(crate) fn godot_scene_tabs(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let one = self.tabs.entries.len() < 2;
        let tabs = (0..self.tabs.entries.len()).map(|index| {
                let active = index == self.tabs.active;
                let scene = self.tab_scene(index).to_owned();
                let name = self.new_scene_title(index).map_or_else(|| Path::new(&scene).file_stem().unwrap_or_default().to_string_lossy().into_owned(), str::to_owned);
                let mark = if self.tab_dirty(index) { "(*)" } else { "" };
                let class = self.tab_class(index);
                let label = name.clone();
                div()
                    .id(("godot-scene-tab", index))
                    .relative()
                    .h_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .px(px(16.))
                    .rounded_t(px(4.))
                    .cursor_pointer()
                    .text_color(rgb(if active { palette.text } else { palette.muted }))
                    .when(active, |tab| tab.bg(rgb(palette.panel)))
                    .tooltip(theme::hint(format!("res://{scene}")))
                    .children(self.point_of(format!("tab:{scene}"), cx))
                    .child(picture(&class).when(!active, |icon| icon.opacity(0.7)))
                    .child(format!("{name}{mark}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(error) = this.switch_tab(index) {
                            this.status = error;
                        }
                        cx.notify();
                    }))
                    .when(!active, |tab| {
                        tab.on_drag(crate::files::SceneFileDrag(PathBuf::from(&scene)), move |_, _, _, cx| cx.new(|_| DragLabel(label.clone().into())))
                    })
                    .children((active && !(one && self.document.is_empty())).then(|| {
                        theme::icon_quiet(icons::CLOSE)
                            .size(theme::tall(18.))
                            .id(("godot-scene-close", index))
                            .relative()
                            .children(self.point_of(format!("close:{scene}"), cx))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_scene(index);
                                cx.notify();
                            }))
                    }))
                    .into_any_element()
            }).collect();
        div()
            .flex()
            .flex_none()
            .w_full()
            .h(theme::tall(TAB_BAR))
            .bg(rgb(palette.window))
            .child(self.strip("scenes", Some(self.tabs.active), (0., 1.), tabs, cx).h_full())
            .child(self.command_button(icons::ADD, "Ajouter une nouvelle scène", Command::NewScene, true, cx).h(theme::tall(TAB_BAR)))
            .child(div().flex_1())
            .child(self.command_button(icons::MAXIMIZE, "Activer/désactiver le mode sans distraction", Command::DistractionFree, true, cx).h(theme::tall(TAB_BAR)))
    }

    /// The names of the bottom panels, then what just happened and the version.
    pub(crate) fn godot_bottom_bar(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let open = |panel: Panel| self.layout.dock.as_ref().is_some_and(|dock| dock.contains(panel));
        let problems = self.output.stream.diagnostics();
        // Godot's order: Sortie, Débogueur, Audio, Animation, Éditeur de shader, then the others.
        let first = [Panel::Output, Panel::Debugger, Panel::Audio, Panel::Animation, Panel::Shader];
        let others = Panel::ALL.into_iter().filter(|panel| !first.contains(panel));
        let panels = first.into_iter().chain(others).filter(|panel| {
            first.contains(panel)
                || *panel == Panel::TileSet && self.tile_layer().is_some()
                || *panel == Panel::SpriteFrames && self.sprite_node().is_some()
                // The other ones have a name here only while they are open.
                || panel.bottom() && open(*panel)
        });
        let panels: Vec<_> = panels.collect();
        let current = panels.iter().position(|panel| self.panel_shown(*panel));
        let help = self.search_help();
        let names = panels.into_iter().map(|panel| {
                let shown = self.panel_shown(panel);
                let label = match panel {
                    Panel::Output if problems > 0 => format!("Sortie ({problems})"),
                    Panel::Animation if self.animation.previewing => "Animation (aperçu)".into(),
                    panel => panel.godot_label().into(),
                };
                let warning = panel == Panel::Output && problems > 0 || panel == Panel::Debugger && self.debugger.stopped();
                div()
                    .id(SharedString::from(format!("bottom-{panel:?}")))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(theme::tall(32.))
                    .px(px(10.))
                    .tooltip(theme::hint(panel.godot_label()))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(shown, |name| name.bg(rgb(palette.control)))
                    .when(!shown, |name| name.hover(|style| style.bg(rgb(theme::get().over_panel(CATEGORY)))))
                    .text_color(rgb(if warning { palette.warning } else if shown { palette.accent_text } else { palette.text }))
                    .children(self.point_of(format!("bottom:{}", panel.godot_label()), cx))
                    .child(label)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| this.choose_bottom(panel, cx)))
                    .into_any_element()
            }).collect();
        div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(theme::tall(BOTTOM_BAR))
            .px(px(MARGIN))
            .rounded(px(4.))
            .bg(rgb(palette.panel))
            .child(self.strip("bottom", current, (0., 9.), names, cx))
            .child(
                div()
                    .id("godot-status")
                    // It is often longer than its place.
                    .when(!self.status.is_empty(), |status| status.tooltip(theme::hint(self.status.clone())))
                    .flex_1()
                    .map(|status| if help.is_some() { status } else { status.min_w_0().truncate() })
                    .px_2()
                    .text_right()
                    .text_size(theme::text(12.))
                    .text_color(rgb(palette.muted))
                    .relative()
                    .children(self.point_of("godot:status".into(), cx))
                    .map(|status| match help {
                        Some(shorter) => status.child(Fit::new(crate::keys::label(self.status.clone())).or_texts(shorter)),
                        None => status.child(crate::keys::label(self.status.clone())),
                    }),
            )
            .child(div().flex_none().w(px(2.)).h(theme::tall(24.)).bg(rgb(palette.window)))
            .child(div().flex_none().px_2().text_color(rgb(palette.muted)).child("4.8.stable"))
    }

    /// The bar of a dock's own buttons: for the scene, its filter and its scripts.
    pub(crate) fn godot_scene_tools(&self, cx: &mut Context<Self>) -> Div {
        let menu = self.header_menu == Some((Panel::Scene, 0));
        let script = self.can_attach_script();
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .gap_1()
            .w_full()
            .p(px(MARGIN))
            .child(self.command_button(icons::ADD, "Ajouter/Créer un nouveau nœud", Command::AddNode, !self.nodes.is_empty() || self.document.is_empty(), cx))
            .child(self.filter_field(InputTarget::NodeFilter, &self.godot.node_filter, "Filtrer les nœuds", cx))
            .child(if script || !self.can_open_node_script() {
                self.command_button("ScriptCreate", "Attacher un script au nœud sélectionné", Command::AttachScript, script, cx)
            } else {
                self.command_button("Script", "Ouvrir le script du nœud sélectionné", Command::OpenScript, true, cx)
            })
            .child(
                button("GuiTabMenuHl", true)
                    .when(menu, |button| button.bg(rgb(theme::get().control)))
                    .id("godot-scene-menu")
                    .relative()
                    .children(self.point_of("godot:scene-menu".into(), cx))
                    .tooltip(theme::hint("Options de scène supplémentaires"))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        this.header_menu = (!menu).then_some((Panel::Scene, 0));
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
    }

    /// A filter over a dock's rows, which follows the text as it is typed.
    pub(crate) fn filter_field(&self, target: InputTarget, value: &str, hint: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let input = self.number_input.as_ref().filter(|input| input.target == target);
        let (text, filled) = search_text(input, value, hint);
        let kept = value.to_owned();
        let side = |width| div().w(px(width)).min_w_0();
        div()
            .id(SharedString::from(format!("filter-{hint}")))
            // On all of the field: its hint may have no width.
            .tooltip(theme::hint(hint))
            .relative()
            .flex()
            .flex_1()
            .min_w(px(16.))
            .items_center()
            .h(theme::tall(BUTTON))
            .rounded(px(4.))
            .bg(rgb(palette.field))
            .when(input.is_some(), |field| field.border_1().border_color(rgb(palette.accent)))
            .cursor_text()
            .text_color(rgb(if filled { palette.text } else { palette.disabled }))
            .children(self.point_of(format!("filter:{hint}"), cx))
            // The empty sides give their place before the icon does.
            .child(side(8.))
            // In a narrow panel the hint is cut, as in Godot, and hidden when less than half of it shows: the pointer gives it whole.
            .child(div().flex_1().min_w_0().truncate().map(|field| {
                if filled { field.child(text) } else { field.child(Fit::new(text).or_start().over(0, self.point_of(format!("hint:{hint}"), cx))) }
            }))
            .child(side(4.))
            .child(if filled && !value.is_empty() {
                theme::icon_quiet(icons::CLOSE).size(theme::tall(18.)).relative().children(self.point_of(format!("filter-clear:{hint}"), cx)).on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_filter(target, "");
                    this.number_input = None;
                    cx.notify();
                }))
            } else {
                div().flex_none().child(theme::icon("Search", palette.text))
            })
            .child(side(8.))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                this.number_input = Some(NumberInput { target, text: kept.clone(), select_all: true });
                window.focus(&this.focus, cx);
                cx.notify();
            }))
    }

    /// A click elsewhere: the filter stays, without the keys. The commands
    /// would do nothing while it has them.
    pub(crate) fn leave_filter(&mut self) {
        let filter = |target| matches!(target, InputTarget::NodeFilter | InputTarget::PropertyFilter | InputTarget::ClassFilter | InputTarget::FileFilter | InputTarget::CodeFilter(_) | InputTarget::MethodFilter | InputTarget::Groups(crate::groups::Field::Filter));
        if let Some(input) = self.number_input.take_if(|input| filter(input.target)) {
            self.set_filter(input.target, &input.text);
        }
    }

    pub(crate) fn set_filter(&mut self, target: InputTarget, text: &str) {
        match target {
            InputTarget::NodeFilter => self.godot.node_filter = text.trim().into(),
            InputTarget::PropertyFilter => self.godot.property_filter = text.trim().into(),
            InputTarget::ClassFilter => self.properties.class_filter = text.trim().into(),
            InputTarget::FileFilter => self.files.filter_by(text),
            InputTarget::CodeFilter(shaders) => self.script.ui_mut(shaders).filter = text.trim().into(),
            InputTarget::Groups(_) => self.filter_groups(text),
            InputTarget::MethodFilter => self.script.ui_mut(false).methods = text.trim().into(),
            _ => {}
        }
    }

    pub(crate) fn property_filter(&self) -> String {
        self.filter_text(InputTarget::PropertyFilter, &self.godot.property_filter).trim().to_lowercase()
    }

    pub(crate) fn filter_nodes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !theme::godot() {
            self.open_command_search(window, cx);
            return;
        }
        self.reveal_panel(Panel::Scene, cx);
        self.number_input = Some(NumberInput { target: InputTarget::NodeFilter, text: self.godot.node_filter.clone(), select_all: true });
        window.focus(&self.focus, cx);
    }

    /// The rows of the scene tree, and the lines on their left.
    pub(crate) fn godot_rows(&self) -> Vec<usize> {
        shown_rows(&self.nodes, &self.godot.collapsed, self.filter_text(InputTarget::NodeFilter, &self.godot.node_filter).trim())
    }

    /// The left of each row: the lines, the arrow of a parent.
    pub(crate) fn godot_margins(&self, rows: &[usize], cx: &mut Context<Self>) -> Vec<RowMargin> {
        let depths: Vec<_> = rows.iter().map(|&row| self.nodes[row].depth).collect();
        let lines = branches(&depths, rows.iter().position(|&row| self.nodes[row].path == self.selection));
        let filtered = !self.filter_text(InputTarget::NodeFilter, &self.godot.node_filter).trim().is_empty();
        rows.iter()
            .zip(lines)
            .map(|(&index, branch)| RowMargin {
                depth: self.nodes[index].depth,
                branch,
                arrow: (!filtered && self.nodes.get(index + 1).is_some_and(|next| next.depth > self.nodes[index].depth))
                    .then(|| !self.godot.collapsed.contains(&self.nodes[index].path)),
                entity: cx.entity(),
                kind: self.verify.is_some().then_some("node"),
                toggle: Self::toggle_node_children,
            })
            .collect()
    }

    fn toggle_node_children(&mut self, path: &str) {
        if !self.godot.collapsed.remove(path) {
            self.godot.collapsed.insert(path.to_owned());
        }
    }

    pub(crate) fn toggle_node_visibility(&mut self, path: &str) {
        if self.busy() || self.properties.pending_edit.is_some() {
            return;
        }
        let Some((shown, inherited)) = self.nodes.iter().find(|row| row.path == path).and_then(|row| Some((row.seen?, row.inherited))) else { return };
        self.number_input = None;
        let result = if inherited && path == self.selection {
            self.edit_property("visible", serde_json::json!(!shown))
        } else {
            self.document.set_visibility(path, !shown).and_then(|change| change.map_or(Ok(()), |change| self.stage_edit(change)))
        };
        if let Err(error) = result {
            self.status = error;
        }
    }

    pub(crate) fn copy_node_path(&mut self, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            return;
        }
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.selection.clone()));
        self.status = format!("Chemin du nœud copié · {}", self.selection);
    }

    /// The header of a class in the inspector, between its lines.
    pub(crate) fn godot_category(&self, class: &str, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .h(theme::tall(30.))
            .rounded(px(3.))
            .bg(rgb(theme::get().over_panel(CATEGORY)))
            .font_weight(gpui::FontWeight::BOLD)
            .relative()
            .children(self.point_of(format!("category:{class}"), cx))
            .child(picture(if icons::path(class).is_some() { class } else { "Object" }))
            .child(class.to_owned())
    }

    /// A group of properties, which opens and closes.
    pub(crate) fn godot_section(&self, key: String, label: &str, open: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let point = format!("section:{key}");
        div()
            .id(SharedString::from(point.clone()))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.))
            .h(theme::tall(22.))
            .rounded(px(3.))
            .cursor_pointer()
            .font_weight(gpui::FontWeight::BOLD)
            .hover(|style| style.bg(rgb(theme::get().over_panel(CATEGORY))))
            .children(self.point_of(point, cx))
            .child(theme::icon(if open { "GuiTreeArrowDown" } else { "GuiTreeArrowRight" }, theme::get().muted))
            .child(label.to_owned())
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                if !this.properties.open.remove(&key) {
                    this.properties.open.insert(key.clone());
                }
                cx.notify();
            }))
    }

    /// The name of the selected node, over its properties.
    pub(crate) fn godot_object(&self, row: Option<&SceneNode>, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_1()
            .p(px(MARGIN))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(theme::tall(BUTTON))
                    .pl(px(8.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .children(row.map(|row| picture(if icons::path(&row.class).is_some() { &row.class } else { "Node" })))
                    .child(div().flex_1().min_w_0().children(row.map(|row| {
                        div().id("inspected-node").relative().children(self.point_of("name:node".into(), cx)).tooltip(theme::hint(format!("{} · {}", row.name, row.class))).child(div().truncate().child(row.name.clone()))
                    })))
                    .children(row.map(|_| self.command_button(icons::COPY, "Copier le chemin du nœud", Command::CopyNodePath, true, cx)))
                    .children(row.filter(|_| self.can_rename()).map(|_| self.command_button(icons::RENAME, "Renommer le nœud", Command::Rename, true, cx))),
            )
            .child(div().flex().child(self.filter_field(InputTarget::PropertyFilter, &self.godot.property_filter, "Filtrer les propriétés", cx)))
    }

    pub(crate) fn choose_bottom(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.godot.bottom = panel;
        if self.panel_shown(panel) {
            self.update_layout(cx, |layout| layout.close_bottom());
        } else {
            self.reveal_panel(panel, cx);
        }
    }

    pub(crate) fn toggle_bottom(&mut self, cx: &mut Context<Self>) {
        match Panel::ALL.into_iter().find(|panel| panel.bottom() && self.panel_shown(*panel)) {
            Some(shown) => {
                self.godot.bottom = shown;
                self.update_layout(cx, |layout| layout.close_bottom());
            }
            None => self.reveal_panel(self.godot.bottom, cx),
        }
    }

    /// Godot hides its docks and keeps the main area; again shows them back.
    pub(crate) fn toggle_distraction_free(&mut self, cx: &mut Context<Self>) {
        let center = Panel::ALL.into_iter().find(|panel| panel.center() && self.panel_shown(*panel)).unwrap_or(Panel::Viewport);
        self.toggle_solo(center, cx);
    }

    pub(crate) fn show_scripts(&mut self, cx: &mut Context<Self>) {
        self.reveal_panel(Panel::Script, cx);
    }
}

/// Keeps where a control is under this name, for `check.sh session` and `check.sh
/// layout`: only for a list that draws its rows without `self`. See `point_of`.
pub(crate) fn mark_point(entity: &gpui::Entity<Workbench>, name: String) -> impl IntoElement + use<> {
    let entity = entity.clone();
    crate::workspaces::hit_box(move |hitbox, cx| {
        entity.update(cx, |this, _| {
            let point = this.test.mark(name.clone(), hitbox);
            this.test.points.insert(name.clone(), point);
        });
    })
}

/// The left of a row of the scene tree.
pub(crate) struct RowMargin {
    pub(crate) depth: usize,
    pub(crate) branch: Branch,
    /// A parent's arrow, and whether its children are shown.
    pub(crate) arrow: Option<bool>,
    pub(crate) entity: gpui::Entity<Workbench>,
    /// In the tests, what the row is: a node and a file can have the same path.
    pub(crate) kind: Option<&'static str>,
    /// What the arrow does with the row's path.
    pub(crate) toggle: fn(&mut Workbench, &str),
}

impl RowMargin {
    /// The icon's place in the row.
    pub(crate) fn icon_at(&self) -> f32 {
        22. + 12. * self.depth as f32
    }

    pub(crate) fn draw(&self, index: usize, path: &str) -> Vec<gpui::AnyElement> {
        let at = |depth: usize| px(11. + 12. * depth as f32);
        let mut drawn: Vec<gpui::AnyElement> = (0..self.depth.min(63))
            .filter(|depth| self.branch.down & (1 << depth) != 0)
            .map(|depth| div().absolute().left(at(depth)).top_0().w(px(2.)).h_full().bg(rgb(theme::get().over_panel(BRANCH))).into_any_element())
            .collect();
        if let Some(depth) = self.branch.turn {
            drawn.push(div().absolute().left(at(depth)).top_0().w(px(2.)).h(px(theme::scaled(ROW) / 2.)).bg(rgb(theme::get().over_panel(BRANCH))).into_any_element());
            let end = self.icon_at() - 4.;
            let start = 11. + 12. * depth as f32;
            drawn.push(div().absolute().left(px(start)).top(px(theme::scaled(ROW) / 2. - 1.)).w(px((end - start).max(0.))).h(px(2.)).bg(rgb(theme::get().over_panel(BRANCH))).into_any_element());
        }
        if let Some(family) = self.branch.family {
            let start = 11. + 12. * family.depth as f32;
            let height = if family.last { px(theme::scaled(ROW) / 2.) } else { px(theme::scaled(ROW)) };
            drawn.push(div().absolute().left(px(start)).top_0().w(px(1.)).h(height).bg(rgb(theme::get().over_panel(CHILDREN))).into_any_element());
            if family.child {
                // An arrow stands on the way to the icon.
                let end = self.icon_at() - if self.arrow.is_some() { 18. } else { 4. };
                drawn.push(div().absolute().left(px(start)).top(px(theme::scaled(ROW) / 2.)).w(px((end - start).max(0.))).h(px(1.)).bg(rgb(theme::get().over_panel(CHILDREN))).into_any_element());
            }
        }
        if let Some(open) = self.arrow {
            let toggle = self.toggle;
            let (entity, path) = (self.entity.clone(), path.to_owned());
            drawn.push(
                div()
                    .id(("tree-arrow", index))
                    .absolute()
                    .left(px(self.icon_at() - 18.))
                    .top(px((theme::scaled(ROW) - 16.) / 2.))
                    .cursor_pointer()
                    .child(theme::icon(if open { "GuiTreeArrowDown" } else { "GuiTreeArrowRight" }, theme::get().muted))
                    .children(self.kind.map(|kind| mark_point(&self.entity, format!("arrow:{kind}:{path}"))))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        entity.update(cx, |this, cx| {
                            toggle(this, &path);
                            cx.notify();
                        });
                    })
                    .into_any_element(),
            );
        }
        drawn
    }
}

/// The buttons at the end of a row: the script, the instanced scene, the eye.
/// How many buttons `row_buttons` draws.
pub(crate) fn row_button_count(row: &SceneNode) -> usize {
    [row.seen.is_some(), row.locked, row.grouped, !row.script_path.is_empty(), !row.instance.is_empty()].into_iter().filter(|shown| *shown).count()
}

pub(crate) fn row_buttons(row: &SceneNode, index: usize, verify: bool, entity: &gpui::Entity<Workbench>) -> Div {
    let act = |icon: &'static str, tip: &'static str, act: fn(&mut Workbench, &str, &mut Context<Workbench>), argument: &str| {
        let (entity, argument) = (entity.clone(), argument.to_owned());
        div()
            .id((icon, index))
            .relative()
            .cursor_pointer()
            .tooltip(theme::hint(tip))
            .children(verify.then(|| mark_point(&entity, format!("{icon}:{}", row.path))))
            .child(theme::icon(icon, theme::get().text))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                entity.update(cx, |this, cx| {
                    act(this, &argument, cx);
                    cx.notify();
                });
            })
    };
    div()
        .absolute()
        .right(px(8.))
        .top_0()
        .h_full()
        .flex()
        .items_center()
        .gap(px(4.))
        .children((!row.instance.is_empty()).then(|| {
            act("InstanceOptions", "Ouvrir dans l’éditeur", |this, scene, _| {
                if let Some(scene) = scene.strip_prefix("res://")
                    && let Err(error) = this.open_tab(Path::new(scene))
                {
                    this.status = error;
                }
            }, &row.instance)
        }))
        .children((!row.script_path.is_empty()).then(|| {
            act("Script", "Ouvrir le script", |this, script, cx| {
                match script.strip_prefix("res://").map(|script| this.files.absolute(Path::new(script))) {
                    Some(Ok(file)) => this.open_script(&file, cx),
                    _ => this.status = format!("Script introuvable : {script}"),
                }
            }, &row.script_path)
        }))
        // As in Godot, a click on one of these takes it off.
        .children(row.locked.then(|| {
            act("Lock", "Déverrouiller le nœud", |this, path, _| this.mark_nodes(&[path.to_owned()], Mark::Lock, false), &row.path)
        }))
        .children(row.grouped.then(|| {
            act("Group", "Ne plus regrouper les enfants", |this, path, _| this.mark_nodes(&[path.to_owned()], Mark::Group, false), &row.path)
        }))
        .children(row.seen.map(|seen| {
            let icon = if seen { "GuiVisibilityVisible" } else { "GuiVisibilityHidden" };
            act(icon, "Changer la visibilité", |this, path, _| this.toggle_node_visibility(path), &row.path)
        }))
}

pub(crate) fn row_text(selected: bool) -> gpui::Rgba {
    rgb(if selected { theme::get().ink() } else { theme::get().text })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes(list: &[(&str, &str, usize)]) -> Vec<SceneNode> {
        list.iter()
            .map(|(path, class, depth)| {
                serde_json::from_value(serde_json::json!({
                    "path": path, "name": path.rsplit('/').next().unwrap(), "class": class, "depth": depth, "spatial": true, "local": true,
                    "inherited": false, "base_id": -1, "child_count": 0, "visible": true, "optics": null,
                }))
                .unwrap()
            })
            .collect()
    }

    fn tree() -> Vec<SceneNode> {
        nodes(&[(".", "Node3D", 0), ("Arm", "Node3D", 1), ("Arm/Hand", "Marker3D", 2), ("Leg", "Node3D", 1), ("Leg/Foot", "Marker3D", 2)])
    }

    #[test]
    fn closes_branches_and_keeps_the_parents_of_what_a_filter_finds() {
        let tree = tree();
        let none = HashSet::new();
        assert_eq!(shown_rows(&tree, &none, ""), [0, 1, 2, 3, 4]);
        assert_eq!(shown_rows(&tree, &HashSet::from(["Arm".to_owned()]), ""), [0, 1, 3, 4]);
        assert_eq!(shown_rows(&tree, &HashSet::from([".".to_owned()]), ""), [0]);
        assert_eq!(shown_rows(&tree, &none, "foot"), [0, 3, 4]);
        // A filter looks inside closed nodes too, and at classes.
        assert_eq!(shown_rows(&tree, &HashSet::from([".".to_owned()]), "marker"), [0, 1, 2, 3, 4]);
        assert!(shown_rows(&tree, &none, "wing").is_empty());
    }

    #[test]
    fn joins_the_selected_node_to_each_of_its_parents() {
        let tree = tree();
        let depths: Vec<_> = tree.iter().map(|node| node.depth).collect();
        let lines = branches(&depths, Some(4));
        assert_eq!(lines[1], Branch { down: 1, ..Default::default() }, "the root's line passes the first arm");
        assert_eq!(lines[2], Branch { down: 1, ..Default::default() });
        assert_eq!(lines[3], Branch { down: 0, turn: Some(0), family: None });
        assert_eq!(lines[4], Branch { down: 0, turn: Some(1), family: None });
        // The root's children: a line past the hand, which ends at the leg.
        let family = |child, last| Some(Family { depth: 0, child, last });
        let lines = branches(&depths, Some(0));
        assert_eq!(lines.iter().map(|line| line.family).collect::<Vec<_>>(), [None, family(true, false), family(false, false), family(true, true), None]);
        assert!(branches(&depths, None).iter().all(|line| *line == Branch::default()));
    }

    #[test]
    fn reads_the_class_of_a_scene_that_is_not_shown() {
        assert_eq!(root_class("[gd_scene format=3]\n\n[node name=\"A\" type=\"Area2D\" unique_id=1]\n"), "Area2D");
        assert_eq!(root_class("[node name=\"A\" instance=ExtResource(\"1\")]"), "PackedScene");
    }
}

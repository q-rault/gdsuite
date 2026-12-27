use super::{Workbench, button, theme};
use crate::commands::{Command, KeymapId, Look, ProfileId};
use crate::dimmed::Cover;
use crate::fit::{Fit, Forms};
use crate::layout::{Axis, Dock, FOCUS, Half, Layout, Panel, Placement, STOCK, Side};
use gpui::{
    Bounds, Context, Div, MouseButton, Pixels, SharedString, Stateful, Window, canvas, div, prelude::*, px,
    rgb,
};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

type Areas = Vec<(Panel, Bounds<Pixels>)>;

#[derive(Default)]
pub struct WorkspaceControls {
    /// The menu of the layouts and the panels.
    pub open: bool,
    /// The menu of a panel, where its handle was clicked.
    panel_menu: Option<(Panel, gpui::Point<Pixels>)>,
    /// The panel being dragged, and where it goes if it is dropped now.
    dragged: Option<Panel>,
    drop: Option<(Drop, Bounds<Pixels>)>,
    /// Where each area is, with the panel it shows, then the room of them all.
    pub(crate) areas: Rc<RefCell<Areas>>,
    pub(crate) body: Rc<Cell<Bounds<Pixels>>>,
    /// Where the open menu is, and its button: a click elsewhere closes it.
    menu: Rc<Cell<Bounds<Pixels>>>,
    menu_button: Rc<Cell<Bounds<Pixels>>>,
    solo: Option<Panel>,
    /// The area whose list of editors is open.
    pub(crate) types: Option<Panel>,
    /// The rows of documents, and the tab each one last scrolled to: with the
    /// view, and of the code beside it.
    pub(crate) documents: [(gpui::ScrollHandle, std::cell::Cell<Option<usize>>); 2],
    /// The rows of tabs that scroll.
    pub(crate) strips: crate::strip::Strips,
    pub(super) name: Option<String>,
    /// The parts of the look are shown under the presets.
    pub(crate) parts: bool,
    /// The menu scrolls when the window is too low for it.
    pub(crate) scroll: gpui::ScrollHandle,
    /// The name typed is the one of a preset, not of a layout.
    naming_preset: bool,
    resized: bool,
    /// The divider being dragged, and the share it had.
    moving_split: Option<(Vec<bool>, f32)>,
    pub width: f32,
    pub verify_presets: [Option<gpui::Point<Pixels>>; 2],
    pub verify_grip: Option<gpui::Point<Pixels>>,
    pub verify_expand: Option<gpui::Point<Pixels>>,
}

/// Where a dragged panel goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drop {
    /// Along a whole edge of the window, at its start or its end.
    Edge(Axis, bool),
    /// Beside or with the panels of an area.
    Area(Panel, Placement),
}

/// A panel's header, from a wide panel to one as narrow as it can be. Its
/// buttons are whole in all of them.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Form {
    /// An area of Zones with room to spare: its name never gets shorter.
    Named,
    /// The name gets shorter, then the detail does.
    Whole,
    /// An icon in place of the name of a menu.
    Short,
    /// Also without the icon of the panel.
    Handle,
    /// Also with hardly any space.
    Tight,
}

impl Form {
    fn pictured(self) -> bool {
        matches!(self, Self::Named | Self::Whole | Self::Short)
    }

    /// Of the menus.
    fn short(self) -> bool {
        matches!(self, Self::Short | Self::Handle | Self::Tight)
    }
}

/// The detail of a header, for the tooltip of another control while it does not show.
#[derive(Clone)]
pub(crate) struct Hidden {
    text: SharedString,
    gone: Rc<Cell<bool>>,
}

impl Hidden {
    pub(crate) fn text(&self) -> Option<&str> {
        self.gone.get().then_some(self.text.as_ref())
    }
}

/// What a header no longer shows, then what the control does.
pub(crate) fn header_hint(name: Option<&str>, hidden: Option<&Hidden>, hint: &str) -> String {
    [name, hidden.and_then(Hidden::text), Some(hint)].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// So close to an edge of the window, a panel goes along all of it.
const EDGE: f32 = 26.;
/// More than the header of any area of Zones needs.
const ROOMY: f32 = 280.;

/// The side of `area` the pointer is near, or its middle.
fn placement_at(area: Bounds<Pixels>, at: gpui::Point<Pixels>, middle: bool) -> Placement {
    let x = (at.x - area.left()) / area.size.width.max(px(1.));
    let y = (at.y - area.top()) / area.size.height.max(px(1.));
    let sides = [
        (x, Placement::Before(Axis::Horizontal)),
        (1. - x, Placement::After(Axis::Horizontal)),
        (y, Placement::Before(Axis::Vertical)),
        (1. - y, Placement::After(Axis::Vertical)),
    ];
    let (distance, side) = sides.into_iter().min_by(|one, other| one.0.total_cmp(&other.0)).unwrap();
    if middle && distance > 0.28 { Placement::Tab } else { side }
}

/// The part of `room` a panel takes on one of its sides.
fn part(room: Bounds<Pixels>, axis: Axis, first: bool, share: f32) -> Bounds<Pixels> {
    let mut part = room;
    if axis == Axis::Horizontal {
        part.size.width = room.size.width * share;
        if !first {
            part.origin.x = room.right() - part.size.width;
        }
    } else {
        part.size.height = room.size.height * share;
        if !first {
            part.origin.y = room.bottom() - part.size.height;
        }
    }
    part
}

/// What the menu of a panel does.
#[derive(Clone, Copy)]
enum PanelAct {
    Edge(Axis, bool),
    Solo,
    Hide,
}

impl WorkspaceControls {
    /// Whether one of its menus, or the place of a dragged panel, is over the panels.
    pub(crate) fn floats(&self) -> bool {
        self.open || self.panel_menu.is_some() || self.drop.is_some()
    }

    /// The panel whose menu is open.
    pub(crate) fn panel_of_menu(&self) -> Option<Panel> {
        self.panel_menu.map(|(panel, _)| panel)
    }

    pub(crate) fn close_panel_menu(&mut self) {
        self.panel_menu = None;
    }

    /// Closes the menus. Says whether one was open.
    pub(crate) fn close_menus(&mut self) -> bool {
        self.name = None;
        std::mem::take(&mut self.open) | self.panel_menu.take().is_some()
    }

    /// A click away from the menu closes it.
    pub(crate) fn pressed(&mut self, at: gpui::Point<Pixels>) -> bool {
        !self.menu.get().contains(&at) && !(self.open && self.menu_button.get().contains(&at)) && self.close_menus()
    }
}

pub fn settings_path(verify: bool) -> Option<PathBuf> {
    if verify {
        return None;
    }
    std::env::var_os("WORKBENCH_LAYOUT_SETTINGS")
        .map(PathBuf::from)
        .or_else(|| crate::projects::support().map(|folder| folder.join("layouts.json")))
}

pub(crate) struct DragLabel(pub(crate) SharedString);

impl gpui::Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        button(self.0.clone(), true)
    }
}

struct ResizeDock;
struct ResizeGrip;

impl gpui::Render for ResizeGrip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Workbench {
    pub(super) fn update_layout(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Layout),
    ) {
        if self.viewport_drag.is_some() {
            self.finish_pointer(None);
        }
        self.layout
            .keep_display_sizes(self.workspace_controls.width);
        change(&mut self.layout);
        if let Err(error) = self.layout.commit() {
            self.status = format!("Impossible d’enregistrer la disposition. {error}");
        }
        self.refresh_panels(cx);
    }

    fn refresh_panels(&mut self, cx: &mut Context<Self>) {
        if self.workspace_controls.solo.is_some_and(|panel| {
            !self
                .layout
                .dock
                .as_ref()
                .is_some_and(|dock| dock.contains(panel))
        }) {
            self.workspace_controls.solo = None;
        }
        if !self.panel_shown(Panel::Inspector) {
            self.rename_input = None;
            self.number_input = None;
        }
        if !self.panel_shown(Panel::Viewport) {
            self.last_pointer = None;
            self.view = Bounds::default();
            // The demo recording no longer shows Godot's image there.
            crate::demo::set_view(Bounds::default());
        }
        cx.notify();
    }

    pub(super) fn panel_shown(&self, panel: Panel) -> bool {
        if let Some(solo) = self.workspace_controls.solo {
            return solo == panel;
        }
        self.layout
            .dock
            .as_ref()
            .is_some_and(|dock| dock.shows(panel))
    }

    pub(super) fn reveal_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if matches!(panel, Panel::Script | Panel::Shader) {
            self.take_editor(panel == Panel::Shader, cx);
        }
        if !self.panel_shown(panel) {
            self.workspace_controls.solo = None;
            self.update_layout(cx, |layout| {
                if layout
                    .dock
                    .as_ref()
                    .is_some_and(|dock| dock.contains(panel))
                {
                    layout.activate(panel);
                } else {
                    layout.toggle(panel);
                }
            });
        }
    }

    /// The active layout as it came, or as it was saved.
    pub(super) fn reset_layout(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.layout.reset() {
            self.status = format!("Impossible d’enregistrer la disposition. {error}");
        }
        let name = self.layout.active().to_owned();
        self.choose_layout(&name, cx);
    }

    pub(super) fn choose_layout(&mut self, name: &str, cx: &mut Context<Self>) {
        self.workspace_controls.name = None;
        self.workspace_controls.types = None;
        self.workspace_controls.solo = None;
        if let Err(error) = self.layout.select(name) {
            self.status = format!("Impossible d’enregistrer la disposition. {error}");
        }
        if self.viewport_drag.is_some() {
            self.finish_pointer(None);
        }
        self.refresh_panels(cx);
    }

    pub fn layout_resizing(&self) -> bool {
        self.workspace_controls.resized
    }

    pub fn finish_layout_resize(&mut self, cx: &mut Context<Self>) {
        self.workspace_controls.moving_split = None;
        if let Some(panel) = self.workspace_controls.dragged.take() {
            if let Some((place, _)) = self.workspace_controls.drop.take() {
                self.update_layout(cx, |layout| match place {
                    Drop::Edge(axis, first) => layout.move_to_edge(panel, axis, first),
                    Drop::Area(target, placement) => layout.move_panel(panel, target, placement),
                });
            }
            cx.notify();
        }
        if std::mem::take(&mut self.workspace_controls.resized) {
            if let Err(error) = self.layout.commit() {
                self.status = format!("Impossible d’enregistrer la disposition. {error}");
            }
            cx.notify();
        }
    }

    pub fn layout_key(&mut self, key: &gpui::Keystroke, cx: &Context<Self>) -> bool {
        let Some(name) = &mut self.workspace_controls.name else {
            if key.key != "escape"
                || self.viewport_drag.is_some()
                || self.number_input.is_some()
                || self.rename_input.is_some()
                || self.placing.is_some()
                || self.add_palette
            {
                return false;
            }
            if self.workspace_controls.close_menus() {
                return true;
            }
            return self.workspace_controls.solo.take().is_some();
        };
        match key.key.as_str() {
            "escape" => self.workspace_controls.name = None,
            "enter" => match if self.workspace_controls.naming_preset { self.layout.save_preset(name) } else { self.layout.save_as(name, self.workspace_controls.width) } {
                Ok(()) => {
                    let (what, saved) = if self.workspace_controls.naming_preset { ("Préréglage", "enregistré") } else { ("Disposition", "enregistrée") };
                    self.status = format!("{what} « {} » {saved}.", name.trim());
                    self.workspace_controls.name = None;
                }
                Err(error) => self.status = error,
            },
            "backspace" | "delete" => {
                name.pop();
            }
            "v" if crate::keys::command(key.modifiers) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    name.extend(
                        text.chars()
                            .filter(|ch| !ch.is_control())
                            .take(40 - name.chars().count()),
                    );
                }
            }
            _ if !key.modifiers.platform && !key.modifiers.control => {
                if let Some(text) = &key.key_char {
                    name.extend(
                        text.chars()
                            .filter(|ch| !ch.is_control())
                            .take(40 - name.chars().count()),
                    );
                }
            }
            _ => {}
        }
        true
    }

    /// The workspaces of the interface and the user's layouts, in the title bar.
    pub(crate) fn space_tabs(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::get();
        let spaces = self.layout.spaces();
        let several = spaces.len() > 1 || self.layout.custom_names().next().is_some();
        let tab = |name: String, label: String, icon: Option<&'static str>, cx: &mut Context<Self>| {
            let active = self.layout.active() == name;
            div()
                .id(SharedString::from(format!("space-{name}")))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(theme::tall(28.))
                .px_2()
                .rounded(crate::theme::medium())
                .cursor_pointer()
                .text_size(theme::text(12.))
                .text_color(rgb(if active { palette.text } else { palette.muted }))
                .when(active, |tab| tab.bg(rgb(palette.selected)))
                .hover(|style| style.bg(rgb(palette.hover)))
                .children(self.point_of(format!("space:{label}"), cx))
                .tooltip(theme::hint(format!("Espace {label}")))
                // Only the shown one has its name: the others are one icon wide.
                .children((active || icon.is_none()).then_some(label))
                .children(icon.map(crate::godot::picture))
                .flex_row_reverse()
                .on_click(cx.listener(move |this, _, _, cx| this.choose_space(&name, cx)))
        };
        let mut tabs = Vec::new();
        if several {
            tabs.extend(spaces.iter().map(|space| tab(space.name.into(), space.label.into(), Some(space.icon), cx)));
            tabs.extend(self.layout.custom_names().map(|name| tab(name.into(), name.into(), None, cx)));
        }
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap_2()
            .child(div().id("space-tabs").flex().items_center().min_w_0().gap_1().overflow_x_scroll().children(tabs))
    }

    /// The buttons of the title bar for what is around the view: its left side,
    /// its right side, and the menu of the layouts.
    pub(crate) fn frame_buttons(&self, cx: &mut Context<Self>) -> Div {
        let side = |side: Side, label: &'static str, cx: &mut Context<Self>| {
            self.layout.side_open(side).map(|open| {
                // A window with this side, filled when it is open.
                let color = rgb(theme::mark(open));
                let column = div().w(px(5.)).h_full().when(open, |column| column.bg(color)).map(|column| if side == Side::Left { column.border_r_1() } else { column.border_l_1() }).border_color(color);
                let sign = div().w(px(15.)).h(px(12.)).flex().rounded(px(2.)).border_1().border_color(color).when(side == Side::Right, |sign| sign.justify_end()).child(column);
                theme::control("", false)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(theme::tall(28.))
                    .p_0()
                    .bg(gpui::transparent_black())
                    .hover(|style| style.bg(rgb(theme::get().hover)))
                    .child(sign)
                    .id(SharedString::from(format!("side-{side:?}")))
                    .relative()
                    .children(self.point_of(format!("side:{side:?}"), cx))
                    .tooltip(theme::hint(self.tip(label, if side == Side::Left { Command::LeftPanels } else { Command::RightPanels })))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_side(side, cx)))
            })
        };
        let button = Rc::clone(&self.workspace_controls.menu_button);
        theme::tool_group()
            .flex_none()
            .children(side(Side::Left, "Panneaux de gauche", cx))
            .children(side(Side::Right, "Panneaux de droite", cx))
            .child(
                theme::icon_control("Panels4", self.workspace_controls.open)
                    .id("space-layouts")
                    .relative()
                    .child(canvas(move |bounds, _, _| button.set(bounds), |_, _, _, _| {}).absolute().inset_0())
                    .children(self.point_of("space:layouts".into(), cx))
                    .tooltip(theme::hint(self.tip("Apparence, dispositions et panneaux", Command::Layouts)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_layouts(window, cx))),
            )
    }

    /// Closes the panels on one side of the view, or brings them back.
    pub(crate) fn toggle_side(&mut self, side: Side, cx: &mut Context<Self>) {
        self.workspace_controls.solo = None;
        self.update_layout(cx, |layout| layout.toggle_side(side));
    }

    /// Shows another workspace. In Duo, the panels on the sides stay.
    pub(crate) fn choose_space(&mut self, name: &str, cx: &mut Context<Self>) {
        let sides = [Panel::Scene, Panel::Files, Panel::Inspector].map(|panel| (panel, self.layout.dock.as_ref().is_some_and(|dock| dock.contains(panel)) && !self.layout.folded(panel)));
        let duo = |layout: &Layout| layout.interface() == ProfileId::Duo && !layout.custom();
        let from = duo(&self.layout);
        self.choose_layout(name, cx);
        if from && duo(&self.layout) {
            self.update_layout(cx, |layout| layout.keep_sides(&sides));
        }
    }

    /// The next workspace: in Duo, ⌘E goes from the view to both, then to the code.
    pub(crate) fn next_space(&mut self, cx: &mut Context<Self>) {
        let spaces = self.layout.spaces();
        let at = spaces.iter().position(|space| space.name == self.layout.active());
        let next = spaces[at.map_or(0, |at| (at + 1) % spaces.len())].name;
        self.choose_space(next, cx);
        // The keys go to what is shown.
        self.script.editing = self.panel_shown(Panel::Script) && self.script.open.is_some() && !self.panel_shown(Panel::Viewport);
    }

    /// What an area can become, as in Blender, with the button that shows the list.
    fn area_type(&self, panel: Panel, form: Form, hidden: Option<Hidden>, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = theme::get();
        let (label, short) = (self.panel_name(panel), panel.short_label());
        let mut name = Fit::new(label).or_text(short);
        for (index, text) in [Some(label), short].into_iter().flatten().enumerate() {
            name = name.over(index, self.point_of(format!("title:{panel:?}:{text}"), cx));
        }
        let replaced = name.replaced();
        let open = self.workspace_controls.types == Some(panel);
        div()
            .id(SharedString::from(format!("area-{panel:?}")))
            .relative()
            .flex()
            .items_center()
            .gap(px(if form == Form::Tight { 0. } else { 6. }))
            .h(theme::tall(24.))
            .px(px(if form == Form::Tight { 2. } else { 8. }))
            .rounded(crate::theme::medium())
            .cursor_pointer()
            .bg(rgb(if open { palette.selected } else { palette.control }))
            .hover(|style| style.bg(rgb(palette.hover)))
            .children(self.point_of(format!("area:{panel:?}"), cx))
            .children(form.pictured().then(|| crate::godot::picture(self.panel_icon(panel))))
            .children(form.pictured().then(|| {
                let text = div().text_size(theme::text(12.));
                if form == Form::Named { text.relative().children(self.point_of(format!("title:{panel:?}:{label}"), cx)).child(label) } else { text.min_w_0().child(name) }
            }))
            .child(theme::icon(crate::icons::MORE, palette.muted).size(px(12.)))
            .tooltip(move |_, cx| {
                let shorter = form != Form::Named && (!form.pictured() || replaced.get());
                theme::tooltip(cx, header_hint(shorter.then_some(label), hidden.as_ref(), "Changer, diviser ou fermer cette zone"))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.header_menu = None;
                    this.workspace_controls.types = (!open).then_some(panel);
                    cx.notify();
                }),
            )
    }

    /// The list opens under the header: the 3D view would hide one drawn over it.
    fn area_types(&self, panel: Panel, cx: &mut Context<Self>) -> Option<Div> {
        if self.workspace_controls.types != Some(panel) || self.layout.interface() != ProfileId::Zones {
            return None;
        }
        let palette = theme::get();
        let alone = matches!(self.layout.dock, Some(Dock::Tabs { ref panels, .. }) if panels.len() == 1);
        let act = |id: &'static str, icon: &'static str, label: &'static str, act: fn(&mut Self, Panel, &mut Context<Self>), cx: &mut Context<Self>| {
            theme::quiet(label)
                .flex_row_reverse()
                .gap(px(6.))
                .h(theme::tall(24.))
                .text_size(theme::text(12.))
                .child(theme::icon(icon, palette.muted))
                .id(SharedString::from(format!("{id}-{panel:?}")))
                .relative()
                .children(self.point_of(format!("{id}:{panel:?}"), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.workspace_controls.types = None;
                        this.workspace_controls.solo = None;
                        act(this, panel, cx);
                        cx.notify();
                    }),
                )
        };
        let actions = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .child(act("split:Horizontal", "Panels2Alt", "Diviser en colonnes", |this, panel, cx| this.split_area(panel, Axis::Horizontal, cx), cx))
            .child(act("split:Vertical", "Panels2", "Diviser en rangées", |this, panel, cx| this.split_area(panel, Axis::Vertical, cx), cx))
            .children((!alone).then(|| act("area:close", crate::icons::CLOSE, "Fermer la zone", |this, panel, cx| this.update_layout(cx, |layout| layout.toggle(panel)), cx)));
        // A small area scrolls through the editors; its own actions stay in sight.
        let list = div().id(SharedString::from(format!("types-{panel:?}"))).flex().flex_wrap().min_h_0().overflow_y_scroll().gap_1().children(Panel::ALL.map(|next| {
            let shown = self.layout.dock.as_ref().is_some_and(|dock| dock.contains(next));
            div()
                .id(SharedString::from(format!("type-{panel:?}-{next:?}")))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(theme::tall(24.))
                .px_2()
                .rounded(crate::theme::medium())
                .cursor_pointer()
                .text_size(theme::text(12.))
                .text_color(rgb(if shown && next != panel { palette.muted } else { palette.text }))
                .when(next == panel, |line| line.bg(rgb(palette.selected)))
                .hover(|style| style.bg(rgb(palette.hover)))
                .children(self.point_of(format!("type:{panel:?}:{next:?}"), cx))
                .child(crate::godot::picture(self.panel_icon(next)))
                .child(self.panel_name(next))
                .when(shown && next != panel, |line| line.tooltip(theme::hint("Déjà affiché : les deux zones échangent leur place")))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.workspace_controls.types = None;
                        this.workspace_controls.solo = None;
                        if next != panel {
                            this.update_layout(cx, |layout| layout.replace(panel, next));
                        }
                        cx.notify();
                    }),
                )
        }));
        Some(
            div()
                .flex()
                .flex_col()
                .min_h_0()
                .gap_1()
                .p_1()
                .bg(rgb(palette.chrome))
                .border_b_1()
                .border_color(rgb(palette.border))
                .child(actions)
                .child(div().h(px(1.)).flex_none().bg(rgb(palette.border)))
                .child(list),
        )
    }

    /// Splits an area in two; the new one asks what it shows.
    fn split_area(&mut self, panel: Panel, axis: Axis, cx: &mut Context<Self>) {
        self.workspace_controls.solo = None;
        let mut added = None;
        self.update_layout(cx, |layout| added = layout.split_area(panel, axis));
        self.workspace_controls.types = added;
        if added.is_none() {
            self.status = "Tous les éditeurs sont déjà affichés.".into();
        }
    }

    fn panel_icon(&self, panel: Panel) -> &'static str {
        if panel == Panel::Viewport && self.canvas_scene() { "2D" } else { panel.icon() }
    }

    fn panel_name(&self, panel: Panel) -> &'static str {
        match panel {
            Panel::Viewport if self.canvas_scene() => "Vue 2D",
            // It opens every text file here.
            Panel::Script if self.layout.interface().modern() => "Code",
            _ => panel.label(),
        }
    }

    fn layout_button(&self, name: &str, cx: &mut Context<Self>) -> Div {
        let active = self.layout.active() == name;
        let label = self.layout.spaces().iter().find(|space| space.name == name).map_or(name, |space| space.label).to_owned();
        let name = name.to_owned();
        let verify = self
            .verify
            .as_ref()
            .and_then(|_| [STOCK, FOCUS].iter().position(|preset| *preset == name));
        theme::workspace_tab(label, active)
            .relative()
            .children(self.point_of(format!("layout:{name}"), cx))
            .children(verify.map(|index| {
                let entity = cx.entity();
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.workspace_controls.verify_presets[index] = Some(bounds.center());
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.choose_space(&name, cx)),
            )
    }

    /// The menu of the layouts, the panels and the looks, over the window.
    pub fn workspace_controls(&self, window: &Window, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        if !self.workspace_controls.open {
            return None;
        }
        let palette = theme::get();
        let dock = self.layout.dock.as_ref();
        let name = self.workspace_controls.name.as_deref();
        let custom = self.layout.custom();
        let place = Rc::clone(&self.workspace_controls.menu);
        let naming = |preset: bool| {
            name.filter(|_| self.workspace_controls.naming_preset == preset).map(|name| {
                div()
                    .px_2()
                    .py_1()
                    .bg(rgb(palette.field))
                    .border_1()
                    .border_color(rgb(palette.accent))
                    .rounded(crate::theme::medium())
                    .child(if name.is_empty() { "Nom · Entrée pour enregistrer".into() } else { format!("{name}▏") })
            })
        };
        let names: Vec<String> = self.layout.spaces().iter().map(|space| space.name).chain(self.layout.custom_names()).map(str::to_owned).collect();
        let spaces = names.iter().map(|name| self.layout_button(name, cx).into_any_element()).collect::<Vec<_>>();
        let actions = div()
            .flex()
            .gap_1()
            .child(control("Enregistrer sous…", name.is_some() && !self.workspace_controls.naming_preset).id("save-layout").relative().children(self.point_of("layout:save".into(), cx)).on_click(cx.listener(|this, _, window, cx| {
                this.workspace_controls.name = Some(String::new());
                this.workspace_controls.naming_preset = false;
                window.focus(&this.focus, cx);
                cx.notify();
            })))
            .child(if custom {
                theme::quiet("Supprimer").id("remove-layout").relative().children(self.point_of("layout:remove".into(), cx)).tooltip(theme::hint("Supprimer la disposition active")).on_click(cx.listener(|this, _, _, cx| {
                    if let Err(error) = this.layout.delete_active() {
                        this.status = format!("Impossible de supprimer la disposition. {error}");
                    }
                    this.workspace_controls.name = None;
                    this.refresh_panels(cx);
                }))
            } else {
                theme::quiet("Réinitialiser").id("reset-layout").relative().children(self.point_of("layout:reset".into(), cx)).tooltip(theme::hint("Revenir à la disposition d’origine")).on_click(cx.listener(|this, _, _, cx| this.reset_layout(cx)))
            });
        let panels = Panel::ALL.map(|panel| {
            let visible = dock.is_some_and(|dock| dock.contains(panel)) && !self.layout.folded(panel);
            let entity = cx.entity();
            div()
                .id(SharedString::from(format!("visibility-{panel:?}")))
                .relative()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(theme::tall(24.))
                .px_2()
                .rounded(crate::theme::medium())
                .cursor_pointer()
                .text_size(theme::text(12.))
                .text_color(rgb(if visible { palette.text } else { palette.muted }))
                .hover(|style| style.bg(rgb(palette.hover)))
                .children(self.point_of(format!("panel:{panel:?}"), cx))
                .child(crate::godot::picture(self.panel_icon(panel)).when(!visible, |icon| icon.opacity(0.5)))
                .child(div().flex_1().min_w_0().truncate().child(self.panel_name(panel)))
                .children(visible.then(|| theme::icon(crate::icons::CHECK, palette.accent_text).size(px(12.))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace_controls.solo = None;
                    this.update_layout(cx, |layout| layout.toggle(panel));
                }))
                .on_drag(panel, move |panel, _, _, cx| {
                    entity.update(cx, |this, cx| this.start_moving(*panel, cx));
                    cx.new(|_| DragLabel(panel.label().into()))
                })
                .into_any_element()
        });
        let title = |text: &'static str| div().text_size(theme::text(11.)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(rgb(palette.muted)).child(text);
        Some(
            div()
                .id("workspace-controls")
                .absolute()
                .top(px(if theme::godot() { 40. } else { super::TOOLBAR + 4. }))
                .right(px(8.))
                .w(px(694.))
                .max_h(window.viewport_size().height - px(super::TOOLBAR + 20.))
                .occlude()
                .rounded(crate::theme::medium())
                .bg(rgb(palette.chrome))
                .border_1()
                .border_color(rgb(palette.border))
                .shadow_lg()
                .children(self.point_of("floating:layouts".into(), cx))
                .child(canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {}).absolute().inset_0())
                .child(self.cover(Cover::Menu, cx))
                .child(
                    div()
                        .id("workspace-menu")
                        .track_scroll(&self.workspace_controls.scroll)
                        .max_h(window.viewport_size().height - px(super::TOOLBAR + 22.))
                        .overflow_y_scroll()
                        // In one piece, or its height would be the one of the window and nothing would scroll.
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex_none()
                                .p_3()
                                .flex()
                                .gap_3()
                                .child(
                                    div()
                                        .w(px(176.))
                                        .flex_none()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(title("PANNEAUX"))
                                        .child(div().flex().flex_col().children(panels))
                                        .child(div().text_size(theme::text(11.)).text_color(rgb(palette.muted)).child("Glissez un panneau vers un côté d’un autre, ou vers un bord de la fenêtre.")),
                                )
                                .child(div().w(px(1.)).flex_none().bg(rgb(palette.border)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(div().flex().items_center().justify_between().child(title("DISPOSITION")).child(actions))
                                        .children((spaces.len() > 1).then(|| row().children(spaces)))
                                        .children(naming(false))
                                        .child(div().h(px(1.)).flex_none().bg(rgb(palette.border)))
                                        .child(title("APPARENCE"))
                                        .children(self.look_rows(cx))
                                        .children(naming(true)),
                                ),
                        ),
                ),
        )
    }

    /// The menu of a panel: the places its drag reaches, without a drag.
    pub(crate) fn panel_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<gpui::Deferred> {
        use crate::popup::Entry;
        let (_, at) = self.workspace_controls.panel_menu?;
        let solo = self.workspace_controls.solo.is_some();
        let mut entries: Vec<_> = [
            ("Placer à gauche de la fenêtre", Axis::Horizontal, true),
            ("Placer à droite de la fenêtre", Axis::Horizontal, false),
            ("Placer en haut de la fenêtre", Axis::Vertical, true),
            ("Placer en bas de la fenêtre", Axis::Vertical, false),
        ]
        .map(|(label, axis, first)| Entry::new(label, PanelAct::Edge(axis, first)))
        .into();
        entries.push(Entry { line: true, ..Entry::new(if solo { "Restaurer la disposition" } else { "Agrandir ce panneau" }, PanelAct::Solo) });
        entries.push(Entry::new("Masquer ce panneau", PanelAct::Hide));
        let place = Rc::clone(&self.workspace_controls.menu);
        let pane = Bounds::new(gpui::Point::default(), window.viewport_size());
        let run = |this: &mut Self, act: PanelAct, _: &mut Window, cx: &mut Context<Self>| {
            let Some((panel, _)) = this.workspace_controls.panel_menu.take() else { return };
            match act {
                PanelAct::Edge(axis, first) => {
                    this.workspace_controls.solo = None;
                    this.update_layout(cx, |layout| layout.move_to_edge(panel, axis, first));
                }
                PanelAct::Solo => this.toggle_solo(panel, cx),
                PanelAct::Hide => {
                    this.workspace_controls.solo = None;
                    this.update_layout(cx, |layout| layout.toggle(panel));
                }
            }
        };
        Some(
            self.popup("panel-menu", at, pane, entries, run, |menu| menu.child(canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {}).absolute().inset_0()), cx),
        )
    }

    /// Where the dragged panel goes, over the panels.
    pub(crate) fn drop_preview(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (_, place) = self.workspace_controls.drop?;
        let accent = theme::get().accent;
        Some(
            div()
                .absolute()
                .left(place.left())
                .top(place.top())
                .w(place.size.width)
                .h(place.size.height)
                .bg(gpui::rgba(accent << 8 | 0x59))
                .border_2()
                .border_color(rgb(accent))
                .rounded(crate::theme::medium())
                .child(self.cover(Cover::Drop, cx)),
        )
    }

    /// Follows a dragged panel: an edge of the window, a side of an area, or its middle.
    fn follow_drag(&mut self, panel: Panel, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let found = self.drop_at(panel, at);
        if self.workspace_controls.drop != found {
            self.workspace_controls.drop = found;
            cx.notify();
        }
    }

    fn drop_at(&self, panel: Panel, at: gpui::Point<Pixels>) -> Option<(Drop, Bounds<Pixels>)> {
        self.workspace_controls.dragged?;
        let body = self.workspace_controls.body.get();
        let dock = self.layout.dock.as_ref()?;
        // Alone in the window, it has nowhere to go.
        if matches!(dock, Dock::Tabs { panels, .. } if panels == &[panel]) || at.y < body.top() - px(EDGE) {
            return None;
        }
        let edges = [
            (at.x - body.left(), Axis::Horizontal, true),
            (body.right() - at.x, Axis::Horizontal, false),
            (at.y - body.top(), Axis::Vertical, true),
            (body.bottom() - at.y, Axis::Vertical, false),
        ];
        // The top edge is thinner: the headers and the tabs are there.
        if let Some((_, axis, first)) = edges.into_iter().find(|(distance, axis, first)| *distance < px(if *axis == Axis::Vertical && *first { 6. } else { EDGE })) {
            return Some((Drop::Edge(axis, first), part(body, axis, first, crate::layout::edge_share(axis))));
        }
        let areas = self.workspace_controls.areas.borrow();
        let (shown, area) = *areas.iter().find(|(_, area)| area.contains(&at))?;
        let with = dock.area(shown);
        // An area can be split around itself, but not around its only panel.
        let target = with.iter().copied().find(|other| *other != panel)?;
        let kind = |panel: Panel| (panel.center(), panel.bottom());
        // Godot's tabs keep the docks, the main area and the bottom panels apart.
        let mixes = !theme::godot() || with.iter().all(|other| kind(*other) == kind(panel));
        Some(match placement_at(area, at, mixes) {
            Placement::Tab if with.contains(&panel) => return None,
            Placement::Tab => (Drop::Area(target, Placement::Tab), area),
            place @ Placement::Before(axis) => (Drop::Area(target, place), part(area, axis, true, 0.5)),
            place @ Placement::After(axis) => (Drop::Area(target, place), part(area, axis, false, 0.5)),
        })
    }

    /// The presets as drawings, dark or light, then what each preset puts
    /// together, folded: any layout goes with any style, any colors and any
    /// shortcuts.
    fn look_rows(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let palette = theme::get();
        let line = |text: &'static str, choices: Div| {
            div().w_full().flex().gap_2().child(div().w(px(theme::wide(78.))).flex_none().pt(px(6.)).text_size(theme::text(12.)).child(text)).child(choices.flex_1().min_w_0())
        };
        let look = self.layout.look();
        let choice = |command: Command, point: String, label: &'static str, chosen: bool, cx: &mut Context<Self>| {
            control("", chosen)
                .gap(px(6.))
                .child(label)
                .id(SharedString::from(point.clone()))
                .relative()
                .children(self.point_of(point, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.run_command(command, window, cx);
                    this.workspace_controls.open = true;
                }))
        };
        let card = |point: String, name: String, drawn: &Look, chosen: bool, close: Option<gpui::Stateful<Div>>, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(point.clone()))
                .relative()
                .flex()
                .flex_col()
                .gap(px(3.))
                .cursor_pointer()
                .text_size(theme::text(12.))
                .text_color(rgb(if chosen { palette.text } else { palette.muted }))
                .hover(|style| style.text_color(rgb(palette.text)))
                .children(self.point_of(point, cx))
                .child(
                    div()
                        .rounded(theme::medium())
                        .overflow_hidden()
                        .border_2()
                        .border_color(rgb(if chosen { palette.accent } else { palette.border }))
                        .child(crate::sketch::window(drawn, self.layout.sketch(drawn).as_ref())),
                )
                .child(div().w(px(crate::sketch::SIZE.0)).flex().items_center().gap_1().px(px(2.)).child(div().flex_1().min_w_0().truncate().child(name)).children(close))
        };
        let saved: Vec<(String, Look)> = self.layout.presets().map(|(name, kept)| (name.to_owned(), kept.clone())).collect();
        let known = ProfileId::ALL.iter().any(|id| look.is(*id)) || saved.iter().any(|(_, kept)| *kept == look);
        let presets = div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap_x(px(3.))
            .gap_y_2()
            .children(ProfileId::ALL.map(|id| {
                card(format!("interface:{id:?}"), id.label().into(), &Look::of(id), look.is(id), None, cx).on_click(cx.listener(move |this, _, window, cx| {
                    this.run_command(Command::Profile(id), window, cx);
                    this.workspace_controls.open = true;
                }))
            }))
            .children(saved.into_iter().map(|(name, kept)| {
                let (used, removed) = (name.clone(), name.clone());
                let close = div()
                    .id(SharedString::from(format!("preset-close-{name}")))
                    .relative()
                    .flex_none()
                    .children(self.point_of(format!("preset:close:{name}"), cx))
                    .tooltip(theme::hint("Supprimer ce préréglage"))
                    .child(theme::icon(crate::icons::CLOSE, palette.muted).size(px(12.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Err(error) = this.layout.delete_preset(&removed) {
                            this.status = format!("Impossible de supprimer le préréglage. {error}");
                        }
                        cx.notify();
                    }));
                card(format!("preset:{name}"), name, &kept, kept == look, Some(close), cx).on_click(cx.listener(move |this, _, _, cx| {
                    this.use_preset(&used, cx);
                    this.workspace_controls.open = true;
                }))
            }));
        let mode = theme::mode();
        let open = self.workspace_controls.parts;
        // Folded, it says what is chosen when no drawing does.
        let keys = |id: KeymapId| if id == KeymapId::Godot { "Godot" } else { "Blender" };
        let chosen = format!("{} · style {} · couleurs {} · touches {}", look.interface.label(), look.style.label(), look.colors.label(), keys(look.keymap));
        let fold = div()
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .child(
                theme::quiet("")
                    .gap_1()
                    .px_1()
                    .text_size(theme::text(12.))
                    .child(theme::fold_arrow(open))
                    .child("Personnaliser")
                    .id("look-parts")
                    .relative()
                    .children(self.point_of("look:parts".into(), cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace_controls.parts = !this.workspace_controls.parts;
                        cx.notify();
                    })),
            )
            .child(div().flex_1().min_w_0().truncate().text_size(theme::text(11.)).text_color(rgb(palette.muted)).children((!known && !open).then_some(chosen)))
            // What is already a preset needs no other name.
            .children((!known).then(|| {
                control("Enregistrer comme préréglage…", false)
                    .id("save-preset")
                    .relative()
                    .flex_none()
                    .children(self.point_of("preset:save".into(), cx))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.workspace_controls.name = Some(String::new());
                        this.workspace_controls.naming_preset = true;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))
            }));
        let mut rows = vec![
            presets,
            line("Mode", row().children(theme::Mode::ALL.map(|id| choice(Command::Mode(id), format!("mode:{id:?}"), id.label(), mode == id, cx)))),
            fold,
        ];
        if open {
            rows.extend([
                line("Disposition", row().children(ProfileId::ALL.map(|id| choice(Command::Arrange(id), format!("arrange:{id:?}"), id.label(), look.interface == id, cx)))),
                line("Style", row().children(theme::StyleId::ALL.map(|id| choice(Command::Style(id), format!("style:{id:?}"), id.label(), look.style == id, cx)))),
                line(
                    "Couleurs",
                    div().flex().flex_col().gap_2().child(row().children(theme::ColorsId::ALL.map(|id| {
                        let palette = id.palette(theme::dark());
                        choice(Command::Colors(id), format!("colors:{id:?}"), id.label(), look.colors == id, cx).child(
                            div().flex().children([palette.panel, palette.control, palette.accent].map(|color| div().size(px(10.)).bg(rgb(color)).border_1().border_color(rgb(palette.border)))),
                        )
                    }))).children((look.colors == theme::ColorsId::Own).then(|| self.own_rows(cx))),
                ),
                line("Raccourcis", row().children([KeymapId::Godot, KeymapId::Workbench].map(|id| choice(Command::Keymap(id), format!("keymap:{id:?}"), keys(id), look.keymap == id, cx)))),
                line("Texte", row().children(theme::TextSize::ALL.map(|id| choice(Command::TextSize(id), format!("text:{id:?}"), id.label(), theme::text_size() == id, cx)))),
                line("Densité", row().children(theme::Density::ALL.map(|id| choice(Command::Density(id), format!("density:{id:?}"), id.label(), theme::density() == id, cx)))),
            ]);
        }
        rows
    }

    /// Whether the menu of this panel is open.
    pub(crate) fn panel_menu_open(&self, panel: Panel) -> bool {
        self.workspace_controls.panel_menu.is_some_and(|(open, _)| open == panel)
    }

    /// A panel is being dragged from its handle, its tab or the menu.
    pub(crate) fn start_moving(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.workspace_controls.close_menus();
        self.workspace_controls.solo = None;
        self.workspace_controls.dragged = Some(panel);
        cx.notify();
    }

    /// Gives up the drag of a panel.
    pub(crate) fn cancel_moving(&mut self) -> bool {
        self.workspace_controls.drop = None;
        self.workspace_controls.dragged.take().is_some()
    }

    pub(crate) fn open_panel_menu(&mut self, panel: Panel, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        self.workspace_controls.close_menus();
        self.workspace_controls.panel_menu = Some((panel, at));
        cx.notify();
    }

    pub(crate) fn toggle_solo(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if self.viewport_drag.is_some() {
            self.finish_pointer(None);
        }
        self.workspace_controls.solo = if self.workspace_controls.solo.is_some() { None } else { Some(panel) };
        self.refresh_panels(cx);
    }

    /// Shows or hides the layouts and the list of the panels.
    pub(crate) fn toggle_layouts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = !self.workspace_controls.open;
        self.workspace_controls.close_menus();
        self.workspace_controls.open = open;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Puts a panel alone along the right side, this wide, for the tests.
    pub(crate) fn dock_right(&mut self, panel: Panel, width: f32) {
        self.layout.move_to_edge(panel, Axis::Horizontal, false);
        let room = f32::from(self.workspace_controls.body.get().size.width) - theme::style().gap;
        self.layout.resize(&[], room - width, room, 0.5);
    }

    /// Shows one panel alone, as its button does, for the tests.
    pub(crate) fn expand_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.workspace_controls.solo = Some(panel);
        self.refresh_panels(cx);
    }

    pub(super) fn pane_header(
        &self,
        panel: Panel,
        detail: impl Into<SharedString>,
        tools: Option<[Div; 2]>,
        cx: &mut Context<Self>,
    ) -> Div {
        let detail = detail.into();
        let (editing, navigation) = tools
            .map(|[editing, navigation]| (Some(editing), Some(navigation)))
            .unwrap_or_default();
        // The tests give every panel a long one.
        let detail = self.test.detail.clone().unwrap_or(detail);
        let solo = self.workspace_controls.solo == Some(panel);
        let strip = self.header_menu_strip(panel, cx);
        // Cut when it must be. It has only the room that the buttons leave, so it can go away: `Hidden` then gives it to another tooltip.
        let cut = |size: f32, cx: &mut Context<Self>| {
            if detail.is_empty() {
                return (None, None);
            }
            let text = Fit::new(detail.clone()).or_cut().over(0, self.point_of(format!("detail:{panel:?}"), cx));
            let hidden = Hidden { text: detail.clone(), gone: text.replaced() };
            let shown = div().id(SharedString::from(format!("detail-{panel:?}"))).min_w_0().text_size(theme::text(size)).text_color(rgb(theme::get().muted)).tooltip(theme::hint(detail.clone())).child(text);
            (Some(shown), Some(hidden))
        };
        if theme::godot() {
            // The dock's tab has its name: a bar stays only for its tools.
            let menus = self.header_menu_buttons(panel, false, None, cx);
            let detail = cut(12., cx).0;
            let empty = detail.is_none() && editing.is_none() && (menus.is_none() || panel == Panel::Scene);
            let tools = (!empty).then(|| {
                let line = || div().flex_none().w(px(2.)).h(theme::tall(24.)).bg(rgb(theme::get().window));
                div()
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .items_center()
                    .w_full()
                    .min_h(px(40.))
                    .gap(px(8.))
                    .px(px(4.))
                    .bg(rgb(theme::get().panel))
                    .children(editing.map(|editing| editing.p(px(4.)).rounded(px(6.))))
                    .children(navigation.map(|navigation| div().flex().items_center().gap(px(8.)).child(line()).child(navigation).child(line())))
                    .children(menus.filter(|_| panel != Panel::Scene).map(|menus| menus.flex_initial().min_w_0().flex_wrap()))
                    .child(div().flex_1())
                    .child(match detail {
                        Some(detail) => detail.into_any_element(),
                        // An empty text still counts when the tools wrap: without it, a full bar loses its second line and the view under it moves.
                        None => div().text_size(theme::text(12.)).child(SharedString::default()).into_any_element(),
                    })
            });
            return div().map(|top| if strip.is_some() { top.flex_initial().min_h_0() } else { top.flex_none() }).w_full().flex().flex_col().children(tools).children(strip);
        }
        let interface = self.layout.interface();
        let zones = interface == ProfileId::Zones;
        // The tabs over it already have the name of the panel.
        let tabbed = self.layout.dock.as_ref().is_some_and(|dock| dock.area(panel).len() > 1);
        let named = match interface {
            ProfileId::Documents => !panel.center(),
            ProfileId::Linear => !panel.center() && !tabbed,
            ProfileId::Object => !tabbed,
            _ => true,
        };
        let height = theme::tall(if interface.modern() || theme::style_id() != theme::StyleId::Workbench { theme::style().header } else { super::PANE_HEADER });
        let expand = |form: Form, cx: &mut Context<Self>| {
            theme::icon_control(crate::icons::MAXIMIZE, solo)
                .size(if form == Form::Tight { px(24.) } else { theme::tall(24.) })
                .id(format!("expand-{panel:?}"))
                .children(self.point_of(format!("expand:{panel:?}"), cx))
                .relative()
                .flex_none()
                .tooltip(move |_, cx| {
                    theme::tooltip(
                        cx,
                        if solo {
                            "Restaurer la disposition (Échap)"
                        } else {
                            "Agrandir ce panneau"
                        },
                    )
                })
                .children(
                    (self.verify.is_some() && panel == Panel::Inspector).then(|| {
                        let entity = cx.entity();
                        hit_point(move |point, cx| {
                            entity.update(cx, |this, _| {
                                this.workspace_controls.verify_expand = Some(point)
                            });
                        })
                    }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.viewport_drag.is_some() {
                        this.finish_pointer(None);
                    }
                    this.workspace_controls.solo = if solo { None } else { Some(panel) };
                    this.refresh_panels(cx);
                }))
        };
        let grip = |form: Form, hidden: Option<Hidden>, cx: &mut Context<Self>| {
            // They give their place before the detail does.
            let mut grip = if zones { self.area_type(panel, form, hidden, cx) } else { self.panel_grip(panel, form, hidden, cx) };
            grip.style().flex_shrink = Some(1000.);
            grip
        };
        let gripped = zones || named;
        let row = |form: Form| {
            div().w_full().flex().items_center().map(|row| match form {
                Form::Tight => row.px(px(2.)),
                _ if interface.modern() => row.px_2().gap_1(),
                _ => row.px_2().gap_2(),
            })
        };
        // Its width in the last frame. A text that is measured can be half a point lower than one that is not.
        let roomy = zones && detail.is_empty() && self.workspace_controls.areas.borrow().iter().any(|(shown, bounds)| *shown == panel && bounds.size.width > px(theme::wide(ROOMY)));
        let header = if roomy && editing.is_none() {
            row(Form::Named).h(height).child(grip(Form::Named, None, cx)).children(self.header_menu_buttons(panel, false, None, cx)).child(div().flex_1()).child(expand(Form::Named, cx))
        } else if editing.is_some() {
            // These go on several lines.
            let (detail, hidden) = cut(11., cx);
            row(Form::Whole)
                .min_h(height)
                .when(!interface.modern(), |header| header.py_1())
                .flex_wrap()
                .children(gripped.then(|| grip(Form::Whole, hidden.clone(), cx)))
                .children(self.header_menu_buttons(panel, false, hidden.filter(|_| !gripped), cx))
                .children(editing)
                .child(div().flex_1())
                .children(navigation)
                .children(detail)
                .child(expand(Form::Whole, cx))
        } else {
            let forms = [Form::Whole, Form::Short, Form::Handle, Form::Tight].map(|form| {
                // Without a name to hover, the detail must keep some room of its own.
                let least = if gripped || detail.is_empty() { 0. } else { 30. };
                let fixed = row(form)
                    .children(gripped.then(|| {
                        let icons = |sides: f32, gap: f32, icons: &[f32]| sides + icons.iter().sum::<f32>() + gap * icons.len() as f32;
                        div().flex_none().w(px(match form {
                            Form::Named | Form::Whole | Form::Short if zones => icons(16., 6., &[16., 0., 12.]) - 6.,
                            Form::Named | Form::Whole | Form::Short => icons(16., 4., &[16., 16.]),
                            Form::Handle if zones => 28.,
                            Form::Handle => 32.,
                            Form::Tight if zones => 16.,
                            Form::Tight => 20.,
                        }))
                    }))
                    .children(self.header_menu_buttons(panel, form.short(), None, cx))
                    .child(div())
                    .children((!detail.is_empty()).then(|| div().flex_none().w(px(least))))
                    .child(expand(form, cx));
                let (text, hidden) = cut(11., cx);
                let whole = row(form)
                    .h_full()
                    .children(gripped.then(|| grip(form, hidden.clone(), cx)))
                    .children(self.header_menu_buttons(panel, form.short(), hidden.filter(|_| !gripped), cx))
                    .child(div().flex_1())
                    .children(text)
                    .child(expand(form, cx));
                (fixed, whole)
            });
            // Its lower border is in its height.
            div().h(height).child(Forms::new(height - px(1.), forms))
        };
        let header = header.flex_none().w_full().bg(rgb(theme::head(panel.sidebar()))).border_b_1().border_color(rgb(theme::get().border));
        let types = self.area_types(panel, cx);
        div()
            .map(|top| if types.is_some() || strip.is_some() { top.flex_initial().min_h_0() } else { top.flex_none() })
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .children(types)
            .children(strip)
    }

    fn panel_grip(&self, panel: Panel, form: Form, hidden: Option<Hidden>, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let entity = cx.entity();
        let moving = self.panel_menu_open(panel);
        let icon = || crate::godot::picture(self.panel_icon(panel));
        // Too narrow for its name, the panel has its short one, then its icon only.
        let pictured = self.layout.interface().modern();
        let (label, short) = (self.panel_name(panel), panel.short_label());
        let name = form.pictured().then(|| {
            let mut name = Fit::new(label).or_text(short);
            for (index, text) in [Some(label), short].into_iter().flatten().enumerate() {
                name = name.over(index, self.point_of(format!("title:{panel:?}:{text}"), cx));
            }
            if pictured { name } else { name.or_icon(icon(), px(16.)) }
        });
        let replaced = name.as_ref().map(Fit::replaced);
        div()
            .id(format!("grip-{panel:?}"))
            .h(theme::tall(28.))
            .relative()
            .flex()
            .items_center()
            .gap_1()
            .px(px(if form == Form::Tight { 2. } else { 8. }))
            .rounded(crate::theme::medium())
            .cursor_grab()
            .when(moving, |grip| grip.bg(rgb(theme::get().selected)))
            .hover(|style| style.bg(rgb(theme::get().control)))
            .child(
                theme::icon("DragHandle", if moving { theme::get().accent_text } else { theme::get().muted }),
            )
            .children((form.pictured() && pictured).then(icon))
            .children(name.map(|name| div().min_w_0().font_weight(gpui::FontWeight::SEMIBOLD).child(name)))
            .tooltip(move |_, cx| {
                let hint = "Glisser pour déplacer, cliquer pour les autres actions";
                let replaced = replaced.as_ref().is_none_or(|replaced| replaced.get());
                theme::tooltip(cx, header_hint(replaced.then_some(label), hidden.as_ref(), hint))
            })
            .children(
                (self.verify.is_some() && panel == Panel::Inspector).then(|| {
                    let entity = entity.clone();
                    hit_point(move |point, cx| {
                        entity.update(cx, |this, _| {
                            this.workspace_controls.verify_grip = Some(point)
                        });
                    })
                }),
            )
            .children(self.point_of(format!("grip:{panel:?}"), cx))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| this.open_panel_menu(panel, event.position(), cx)))
            .on_drag(panel, move |panel, _, _, cx| {
                entity.update(cx, |this, cx| this.start_moving(*panel, cx));
                cx.new(|_| DragLabel(panel.label().into()))
            })
    }

    /// The panels, which a dragged one is placed among.
    pub fn workspace_body(&self, scale: f32, cx: &mut Context<Self>) -> Div {
        let (body, areas) = (Rc::clone(&self.workspace_controls.body), Rc::clone(&self.workspace_controls.areas));
        div()
            .size_full()
            .relative()
            .child(
                canvas(
                    move |bounds, _, _| {
                        body.set(bounds);
                        // Each area says where it is, after this.
                        areas.borrow_mut().clear();
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .on_drag_move(cx.listener(|this, event: &gpui::DragMoveEvent<Panel>, _, cx| {
                let panel = *event.drag(cx);
                this.follow_drag(panel, event.event.position, cx);
            }))
            .child(self.workspace_panels(scale, cx))
    }

    fn workspace_panels(&self, scale: f32, cx: &mut Context<Self>) -> Div {
        if let Some(panel) = self.workspace_controls.solo {
            return if theme::godot() { self.with_bottom_bar(self.dock_panel(panel, &[panel], scale, cx), cx) } else { self.dock_panel(panel, &[panel], scale, cx) };
        }
        let dock = self.layout.display_dock(self.workspace_controls.width);
        if theme::godot() && let Some(dock) = dock.as_ref() {
            let body = self.render_dock(dock, Vec::new(), scale, cx);
            // Without a main area, the bar goes along the whole window.
            return if dock.has_center() { body } else { self.with_bottom_bar(body, cx) };
        }
        match self.layout.display_dock(self.workspace_controls.width) {
            Some(dock) => self.render_dock(&dock, Vec::new(), scale, cx),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(control("Restaurer la vue 3D", true).relative().children(self.point_of("layout:show-view".into(), cx)).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.update_layout(cx, |layout| layout.toggle(Panel::Viewport))
                    }),
                )),
        }
    }

    fn with_bottom_bar(&self, body: Div, cx: &mut Context<Self>) -> Div {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(crate::godot::GAP))
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(self.godot_bottom_bar(cx))
    }

    fn render_dock(&self, dock: &Dock, branch: Vec<bool>, scale: f32, cx: &mut Context<Self>) -> Div {
        let body = self.render_dock_body(dock, branch.clone(), scale, cx);
        // Godot's bar goes under the whole main area, once.
        let inside = !branch.is_empty() && self.layout.display_dock(self.workspace_controls.width).is_some_and(|root| {
            let mut dock = &root;
            branch.iter().any(|second| {
                let center = dock.is_center();
                if let Dock::Split { first, second: other, .. } = dock {
                    dock = if *second { other } else { first };
                }
                center
            })
        });
        if theme::godot() && dock.is_center() && !inside { self.with_bottom_bar(body, cx) } else { body }
    }

    fn render_dock_body(
        &self,
        dock: &Dock,
        branch: Vec<bool>,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let gap = px(theme::style().gap);
        match dock {
            Dock::Tabs { panels, active } => self.dock_panel(*active, panels, scale, cx),
            Dock::Split { axis, fraction, first, second, closed } => {
                let (axis, fraction, closed) = (*axis, *fraction, *closed);
                let horizontal = axis == Axis::Horizontal;
                let half = |second: bool| branch.iter().copied().chain([second]).collect::<Vec<_>>();
                let extent = Rc::new(Cell::new(Bounds::<Pixels>::default()));
                let measure = Rc::clone(&extent);
                let (begin, opened) = (branch.clone(), branch.clone());
                let share = |half: Half| match closed {
                    Some(gone) if gone == half => None,
                    Some(_) => Some(1.),
                    None => Some(if half == Half::First { fraction } else { 1. - fraction }),
                };
                // Of a closed side, a handle stays: a click or a drag brings it back.
                let gap = if closed.is_some() { gap.max(px(8.)) } else { gap };
                let one = share(Half::First).map(|share| slot(share).child(self.render_dock(first, half(false), scale, cx)));
                let other = share(Half::Second).map(|share| slot(share).child(self.render_dock(second, half(true), scale, cx)));
                let point = closed.map(|half| format!("folded:{axis:?}:{half:?}")).unwrap_or_else(|| format!("split:{branch:?}"));
                div()
                    .size_full()
                    .relative()
                    .flex()
                    .when(!horizontal, |dock| dock.flex_col())
                    .child(
                        canvas(move |bounds, _, _| measure.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .children(one)
                    .child(
                        div()
                            .id(format!("split-{branch:?}"))
                            .relative()
                            .children(self.point_of(point, cx))
                            .flex_none()
                            .bg(rgb(theme::get().divider))
                            .hover(|handle| handle.bg(rgb(theme::get().accent)))
                            .when(horizontal, |handle| {
                                handle.w(gap).h_full().cursor_col_resize()
                            })
                            .when(!horizontal, |handle| {
                                handle.h(gap).w_full().cursor_row_resize()
                            })
                            .when(closed.is_some(), |handle| {
                                let mark = div().rounded_full().bg(rgb(theme::get().muted));
                                handle
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(if horizontal { mark.w(px(3.)).h(px(36.)) } else { mark.w(px(36.)).h(px(3.)) })
                                    .tooltip(theme::hint("Rouvrir ces panneaux"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        // The end of the drag that closed them is no click.
                                        if !this.workspace_controls.resized {
                                            this.update_layout(cx, |layout| layout.open_half(&opened));
                                        }
                                    }))
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, _| {
                                    this.workspace_controls.moving_split = Some((begin.clone(), fraction));
                                }),
                            )
                            .on_drag(ResizeDock, |_, _, _, cx| cx.new(|_| ResizeGrip))
                            .on_drag_move(cx.listener(
                                move |this, event: &gpui::DragMoveEvent<ResizeDock>, _, cx| {
                                    let bounds = extent.get();
                                    // GPUI sends active resize events to every divider.
                                    let Some(kept) = this.workspace_controls.moving_split.as_ref().and_then(|(moved, kept)| (*moved == branch).then_some(*kept)) else {
                                        return;
                                    };
                                    let (distance, available) = if horizontal {
                                        (event.event.position.x - bounds.left(), bounds.size.width)
                                    } else {
                                        (event.event.position.y - bounds.top(), bounds.size.height)
                                    };
                                    if available > gap {
                                        this.layout
                                            .keep_display_sizes(this.workspace_controls.width);
                                        this.layout.resize(&branch, f32::from(distance), f32::from(available - gap), kept);
                                        this.workspace_controls.resized = true;
                                        cx.notify();
                                    }
                                },
                            )),
                    )
                    .children(other)
            }
        }
    }

    fn dock_panel(
        &self,
        active: Panel,
        panels: &[Panel],
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let content = match active {
            Panel::Scene => self.tree_panel(cx),
            Panel::Files => self.files_panel(cx),
            Panel::Viewport => self.viewport_panel(scale, cx),
            Panel::Inspector => self.inspector_panel(cx),
            Panel::Output => self.output_panel(cx),
            Panel::Animation => self.animation_panel(cx),
            Panel::Script => self.script_panel(false, cx),
            Panel::Shader => self.script_panel(true, cx),
            Panel::Audio => self.audio_panel(cx),
            Panel::Groups => self.groups_panel(cx),
            Panel::History => self.history_panel(cx),
            Panel::Project => self.project_panel(cx),
            Panel::Import => self.import_panel(cx),
            Panel::Export => self.export_panel(cx),
            Panel::Debugger => self.debugger_panel(cx),
            Panel::Search => self.find_files_panel(cx),
            Panel::TileSet => self.tile_set_panel(cx),
            Panel::SpriteFrames => self.sprite_frames_panel(cx),
            Panel::Compare => self.compare_panel(cx),
            Panel::Nodes => self.batch_panel(cx),
        };
        let documents = self.layout.interface().documents() && panels.iter().any(|panel| panel.center());
        let areas = Rc::clone(&self.workspace_controls.areas);
        div()
            .size_full()
            .relative()
            .child(canvas(move |bounds, _, _| areas.borrow_mut().push((active, bounds)), |_, _, _, _| {}).absolute().inset_0())
            .flex()
            .flex_col()
            .rounded(px(theme::style().panel))
            .when(theme::style().card && !(theme::style().flush && active.sidebar()), |panel| panel.border_1().border_color(rgb(theme::get().border)))
            .overflow_hidden()
            .children((theme::godot() && !active.bottom()).then(|| {
                if panels.iter().any(|panel| panel.center()) { self.godot_scene_tabs(cx) } else { self.godot_dock_tabs(active, panels, cx) }
            }))
            .children(documents.then(|| self.document_tabs(active, panels, cx)))
            .children((self.layout.interface() == ProfileId::Object && panels.len() > 1).then(|| self.object_tabs(active, panels, cx)))
            .children((panels.len() > 1 && !theme::godot() && !documents && self.layout.interface() != ProfileId::Object).then(|| {
                let current = panels.iter().position(|panel| *panel == active);
                let tabs = panels.iter().copied().map(|panel| {
                        theme::workspace_tab(panel.label(), panel == active).relative().children(self.point_of(format!("tab:{panel:?}"), cx)).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.update_layout(cx, |layout| layout.activate(panel));
                            }),
                        ).into_any_element()
                    }).collect();
                div()
                    .flex()
                    .flex_none()
                    .items_end()
                    .h(theme::tall(32.))
                    .px_2()
                    .bg(rgb(theme::head(active.sidebar())))
                    .child(self.strip(strip_name("tabs", panels), current, (4., 11.), tabs, cx))
            }))
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(content),
            )
    }
}

/// The same row for the same panels, whichever is shown.
pub(crate) fn strip_name(kind: &str, panels: &[Panel]) -> String {
    format!("{kind}:{:?}", panels[0])
}

fn control(label: impl Into<SharedString>, active: bool) -> Div {
    button(label, active)
        .px_2()
        .text_size(theme::text(12.))
        .cursor_pointer()
}

fn row() -> Div {
    div().w_full().flex().flex_wrap().items_center().gap_1()
}

fn slot(fraction: f32) -> Div {
    div()
        .min_w_0()
        .min_h_0()
        .flex_basis(px(0.))
        .flex_grow(fraction)
        .overflow_hidden()
}

/// Like `hit_point`, with what tells whether a click reaches it.
pub(crate) fn hit_box(read: impl Fn(gpui::Hitbox, &mut gpui::App) + 'static) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let hitbox = window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal);
            read(hitbox, cx);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub(crate) fn hit_point(read: impl Fn(gpui::Point<Pixels>, &mut gpui::App) + 'static) -> impl IntoElement {
    canvas(
        move |bounds, _, cx| read(bounds.center(), cx),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

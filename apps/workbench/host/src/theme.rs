//! The look in use: a set of colors (`colors.rs`), dark or light, and a style
//! (`design.rs`). The widgets here follow both. The Fenêtre menu changes them,
//! and the layout preferences keep them.

pub use crate::colors::{ColorsId, Mode, Palette};
pub use crate::design::{Density, Style, StyleId, Tab, TextSize};
use crate::own_colors::Own;

use gpui::{App, Div, SharedString, Styled, Window, div, prelude::*, px, rgb};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static CURRENT: AtomicU8 = AtomicU8::new(0);
static STYLE: AtomicU8 = AtomicU8::new(0);
static MODE: AtomicU8 = AtomicU8::new(0);
static TEXT: AtomicU8 = AtomicU8::new(TextSize::Normal as u8);
static DENSITY: AtomicU8 = AtomicU8::new(Density::Normal as u8);
static OWN: std::sync::Mutex<Option<Own>> = std::sync::Mutex::new(None);
/// Whether macOS is dark, for `Mode::System`.
static SYSTEM_DARK: AtomicBool = AtomicBool::new(true);

pub fn get() -> &'static Palette {
    current().palette(dark())
}

pub fn current() -> ColorsId {
    ColorsId::ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

pub fn set(id: ColorsId) {
    CURRENT.store(id as u8, Ordering::Relaxed);
}

/// The colors the user made.
pub fn own() -> Own {
    OWN.lock().unwrap().unwrap_or_default()
}

pub fn set_own(own: Own) {
    *OWN.lock().unwrap() = Some(own);
}

pub fn text_size() -> TextSize {
    TextSize::ALL[TEXT.load(Ordering::Relaxed) as usize]
}

pub fn set_text_size(size: TextSize) {
    TEXT.store(size as u8, Ordering::Relaxed);
}

pub fn density() -> Density {
    Density::ALL[DENSITY.load(Ordering::Relaxed) as usize]
}

pub fn set_density(density: Density) {
    DENSITY.store(density as u8, Ordering::Relaxed);
}

/// The size of a text drawn at `size` points when nothing is changed.
pub fn text(size: f32) -> gpui::Pixels {
    px((size * text_size().scale() * 2.).round() / 2.)
}

/// The height of a row or of a button, which holds a line of text.
pub fn scaled(height: f32) -> f32 {
    (height * text_size().scale() * density().scale()).round()
}

pub fn tall(height: f32) -> gpui::Pixels {
    px(scaled(height))
}

/// The width of a menu, which follows its text.
pub fn wide(width: f32) -> f32 {
    (width * text_size().scale().max(1.)).round()
}

pub fn style_id() -> StyleId {
    StyleId::ALL[STYLE.load(Ordering::Relaxed) as usize]
}

pub fn style() -> &'static Style {
    style_id().style()
}

pub fn set_style(id: StyleId) {
    STYLE.store(id as u8, Ordering::Relaxed);
}

pub fn mode() -> Mode {
    Mode::ALL[MODE.load(Ordering::Relaxed) as usize]
}

pub fn set_mode(mode: Mode) {
    MODE.store(mode as u8, Ordering::Relaxed);
}

/// Follows macOS. Returns whether the colors change.
pub fn set_system(appearance: gpui::WindowAppearance) -> bool {
    let dark = matches!(appearance, gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark);
    SYSTEM_DARK.swap(dark, Ordering::Relaxed) != dark && mode() == Mode::System
}

pub fn dark() -> bool {
    match mode() {
        Mode::Dark => true,
        Mode::Light => false,
        Mode::System => SYSTEM_DARK.load(Ordering::Relaxed),
    }
}

static GODOT_INTERFACE: AtomicBool = AtomicBool::new(false);

/// Whether the window is laid out as Godot's editor: its title bar, docks and rows.
pub fn godot() -> bool {
    GODOT_INTERFACE.load(Ordering::Relaxed)
}

pub fn set_godot(on: bool) {
    GODOT_INTERFACE.store(on, Ordering::Relaxed);
}

/// Whether fields and names are drawn as Godot's, wherever the panels are.
pub fn godot_style() -> bool {
    style_id() == StyleId::Godot
}

/// Behind the rows of a panel: a sidebar may be on the window itself.
pub fn surface(sidebar: bool) -> u32 {
    if sidebar && style().flush { get().window } else { get().panel }
}

/// Behind its header and its tabs.
pub fn head(sidebar: bool) -> u32 {
    if sidebar && style().flush { get().window } else { get().chrome }
}

/// The corners of a field, and of a small button.
pub fn small() -> gpui::Pixels {
    px(style().small)
}

/// The corners of a button.
pub fn medium() -> gpui::Pixels {
    px(style().medium)
}

/// The height of a field, and the size of its text.
pub fn field() -> (f32, f32) {
    let (height, size) = style().field;
    (scaled(height), f32::from(text(size)))
}

pub fn tool_group() -> Div {
    div().flex().flex_none().items_center().gap_1()
}

pub fn separator() -> Div {
    div().w(px(1.)).h(px(18.)).flex_none().bg(rgb(get().border))
}

pub fn dot(color: u32) -> Div {
    div().size(px(6.)).flex_none().rounded_full().bg(rgb(color))
}

fn button(label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .h(tall(style().button))
        .rounded(medium())
        .cursor_pointer()
        .child(label.into())
}

/// A 16 px icon of the theme's set, drawn in one color like text. A name
/// ending in `.mirrored` draws the icon flipped, such as redo from undo.
pub fn icon(name: &str, color: u32) -> gpui::Svg {
    let (name, mirrored) = name.strip_suffix(".mirrored").map_or((name, false), |name| (name, true));
    let icon = gpui::svg().size(px(16.)).flex_none().text_color(rgb(color));
    let icon = match crate::icons::path(name) {
        Some(path) => icon.external_path(path),
        None => icon,
    };
    if mirrored {
        icon.with_transformation(gpui::Transformation::scale(gpui::size(-1., 1.)))
    } else {
        icon
    }
}

/// The arrow that opens a menu below its button.
pub fn menu_arrow() -> gpui::Svg {
    icon("GuiOptionArrow", get().muted).size(px(10.))
}

/// The arrow in front of what folds.
pub fn fold_arrow(open: bool) -> gpui::Svg {
    icon(if open { "GuiTreeArrowDown" } else { "GuiTreeArrowRight" }, get().text).size(px(12.))
}

fn icon_button(name: &str, color: u32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(tall(style().button))
        .rounded(medium())
        .cursor_pointer()
        .child(icon(name, color))
}

/// An icon button with no background until the pointer is over it.
pub fn icon_quiet(name: &str) -> Div {
    icon_button(name, get().muted).hover(|style| style.bg(rgb(get().hover)))
}

/// An icon button that stays pressed while `active`, like a tool.
pub fn icon_control(name: &str, active: bool) -> Div {
    let (behind, ink) = active_colors();
    icon_button(name, if active { ink } else { get().text })
        .when(active, |button| button.bg(rgb(behind)))
        .hover(move |style| style.bg(rgb(if active { behind } else { get().hover })))
}

/// An icon button that is dimmed and does nothing unless `enabled`.
pub fn icon_action(name: &str, enabled: bool) -> Div {
    if enabled {
        icon_button(name, get().text).hover(|style| style.bg(rgb(get().hover)))
    } else {
        icon_button(name, get().disabled).cursor_default()
    }
}

/// The icon button of the action that matters now, such as saving changes.
pub fn icon_primary(name: &str) -> Div {
    icon_button(name, get().accent_ink).bg(rgb(get().accent)).hover(|style| style.bg(rgb(get().accent_hover)))
}

/// Behind an active tool, and its text.
fn active_colors() -> (u32, u32) {
    if style().solid { (get().accent, get().accent_ink) } else { (get().selected, get().accent_text) }
}

/// The color of a small icon in a control.
pub fn mark(active: bool) -> u32 {
    if active { active_colors().1 } else { get().muted }
}

pub fn quiet(label: impl Into<SharedString>) -> Div {
    button(label)
        .text_color(rgb(get().muted))
        .hover(|style| style.bg(rgb(get().hover)).text_color(rgb(get().text)))
}

pub fn control(label: impl Into<SharedString>, active: bool) -> Div {
    let (behind, ink) = active_colors();
    button(label)
        .when(active || !style().flat, |button| button.bg(rgb(if active { behind } else { get().control })))
        .when(style().outline, |button| button.border_1().border_color(rgb(get().border)))
        .text_color(rgb(if active { ink } else { get().text }))
        .hover(move |style| style.bg(rgb(if active { behind } else { get().hover })))
}

/// A control whose label is cut at its end when its room is too small.
pub fn short_control(label: impl Into<SharedString>) -> Div {
    control("", false).max_w_full().child(div().min_w_0().truncate().child(label.into()))
}

/// A line above the panels that says what happened, with its buttons.
pub fn banner(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .mx_1()
        .mt_1()
        .px_3()
        .py_1()
        .rounded(crate::theme::medium())
        .bg(rgb(get().control))
        .border_1()
        .border_color(rgb(get().warning))
        .child(div().flex_1().min_w_0().child(text.into()))
}

pub fn action(label: impl Into<SharedString>, enabled: bool) -> Div {
    if enabled {
        quiet(label).text_color(rgb(get().text))
    } else {
        button(label).text_color(rgb(get().disabled)).cursor_default()
    }
}

/// An action whose label is cut when its room is too small.
pub fn short_action(label: impl Into<SharedString>, enabled: bool) -> Div {
    let label = div().min_w_0().truncate().child(label.into());
    let button = div().flex().items_center().justify_center().min_w_0().px_2().h(tall(style().button)).rounded(medium());
    if enabled {
        button.cursor_pointer().text_color(rgb(get().text)).hover(|style| style.bg(rgb(get().hover)).text_color(rgb(get().text))).child(label)
    } else {
        button.cursor_default().text_color(rgb(get().disabled)).child(label)
    }
}

pub fn workspace_tab(label: impl Into<SharedString>, active: bool) -> Div {
    let behind = match style().tab {
        _ if !active => get().chrome,
        Tab::Pill => get().selected,
        Tab::Folder => get().panel,
    };
    div()
        .h(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .px_3()
        .map(|tab| match style().tab {
            Tab::Pill => tab.border_b_2().rounded(medium()),
            Tab::Folder => tab.border_t_2().rounded_t(medium()),
        })
        .border_color(rgb(if active { get().accent } else { get().chrome }))
        .bg(rgb(behind))
        .text_color(rgb(if active { get().text } else { get().muted }))
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::NORMAL
        })
        .hover(|style| style.bg(rgb(get().control)))
        .cursor_pointer()
        .child(label.into())
}

struct Tooltip(SharedString);

impl gpui::Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(get().field))
            .border_1()
            .border_color(rgb(get().border))
            .rounded(crate::theme::medium())
            .shadow_md()
            .px_2()
            .py_1()
            .text_size(px(12.))
            .text_color(rgb(get().text))
            .child(self.0.clone())
    }
}

/// A tooltip that shows `label`, for `.tooltip(theme::hint(…))`.
pub fn hint(label: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let label = label.into();
    move |_, cx| tooltip(cx, label.clone())
}

pub fn tooltip(cx: &mut App, label: impl Into<SharedString>) -> gpui::AnyView {
    let label = crate::keys::label(label);
    SHOWN.with_borrow_mut(|shown| *shown = Some(label.clone()));
    cx.new(|_| Tooltip(label)).into()
}

thread_local! {
    /// The last tooltip that opened, for the tests.
    pub(crate) static SHOWN: std::cell::RefCell<Option<SharedString>> = const { std::cell::RefCell::new(None) };
}

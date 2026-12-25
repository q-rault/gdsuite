//! Several views of the scene in the 3D view, as Godot's 1, 2 and 4 viewports:
//! a perspective view, then views from above, the front and the right. Godot
//! renders them side by side in the one shared image. The view clicked last
//! is the active one: its gizmo takes the pointer, and the other views show
//! the same gizmo, as in Godot. Any view can look through a camera of the
//! scene, and the other views keep their own camera. Godot also draws the name of each
//! view and the lines between them. Turning and zooming act on the view
//! under the pointer.

use crate::commands::Command;
use crate::{TestInput, Workbench, theme};
use gpui::{Context, IntoElement, MouseButton, prelude::*};
use serde::Deserialize;

/// The verify step after the last step of the test.
pub(super) const QUIT_STEP: usize = 13;

/// A view as Godot placed it in the shared image, in pixels, and its direction.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ViewRow {
    pub rect: [f32; 4],
    /// The key of a `ViewAxis`.
    pub axis: String,
    /// The scene camera the view looks through, or "".
    #[serde(default)]
    pub camera_view: String,
    /// Whether the view's camera matches that scene camera now.
    #[serde(default)]
    pub copied: bool,
    /// Where its camera looks and how it draws, for the tests.
    pub look: [f64; 3],
    pub orthogonal: bool,
    /// How far from the center of the view the origin of the world is, in pixels.
    pub origin: f64,
}

/// How a view looks at the scene: from a side of the world, or freely.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ViewAxis {
    Perspective,
    Orthogonal,
    Top,
    Bottom,
    Left,
    Right,
    Front,
    Rear,
}

impl ViewAxis {
    pub const ALL: [Self; 8] = [Self::Top, Self::Bottom, Self::Left, Self::Right, Self::Front, Self::Rear, Self::Perspective, Self::Orthogonal];

    /// Its name in the preview, which reports it in a `ViewRow`.
    fn key(self) -> &'static str {
        match self {
            Self::Perspective => "",
            Self::Orthogonal => "orthogonal",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
            Self::Front => "front",
            Self::Rear => "rear",
        }
    }

    /// The name of a view that looks so, as Godot draws it in the view.
    pub fn name(self) -> &'static str {
        match self {
            Self::Perspective => "Perspective",
            Self::Orthogonal => "Orthogonale",
            Self::Top => "Dessus",
            Self::Bottom => "Dessous",
            Self::Left => "Gauche",
            Self::Right => "Droite",
            Self::Front => "Face",
            Self::Rear => "Arrière",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Perspective => "Perspective",
            Self::Orthogonal => "Orthogonale",
            Self::Top => "Vue de dessus",
            Self::Bottom => "Vue de dessous",
            Self::Left => "Vue de gauche",
            Self::Right => "Vue de droite",
            Self::Front => "Vue de face",
            Self::Rear => "Vue arrière",
        }
    }
}

/// The next layout of the views button: 1, 2, 4, then 1 again.
fn next_count(count: usize) -> u8 {
    match count {
        2 => 4,
        4 => 1,
        _ => 2,
    }
}

impl Workbench {
    /// `scale` is the window's pixels per point: Godot draws the view names at that size.
    pub(super) fn set_view_count(&mut self, count: u8, scale: f32) {
        if self.viewport_drag.is_some() {
            return;
        }
        self.send(&format!("views {count} {scale}"));
    }

    /// How the active view looks at the scene.
    pub(crate) fn view_axis(&self) -> ViewAxis {
        let key = self.views.get(self.active_view).map_or("", |view| view.axis.as_str());
        ViewAxis::ALL.into_iter().find(|axis| axis.key() == key).unwrap_or(ViewAxis::Perspective)
    }

    /// Turns the active view. A view that looks through a camera of the scene stays there.
    pub(crate) fn set_view_axis(&mut self, axis: ViewAxis) {
        if self.can_turn_view() {
            self.send(&format!("view_axis {}", serde_json::json!(axis.key())));
        }
    }

    pub(crate) fn can_turn_view(&self) -> bool {
        !self.canvas_scene() && self.camera_view.is_none() && self.viewport_drag.is_none()
    }

    pub(super) fn views_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.views.len().max(1);
        let label = if count == 1 { "1 vue".to_owned() } else { format!("{count} vues") };
        theme::icon_quiet(crate::icons::PANELS[count.clamp(1, 4) - 1])
            .relative()
            .children(self.modes.views.then(|| {
                let entity = cx.entity();
                crate::workspaces::hit_point(move |point, cx| {
                    entity.update(cx, |this, _| {
                        this.test.points.insert("views".into(), point);
                    });
                })
            }))
            .id("viewport-views")
            .tooltip({
                let keys = [1, 2, 4]
                    .map(|count| self.shortcut_text(Command::Views(count)).unwrap_or_default())
                    .join(", ");
                move |_, cx| theme::tooltip(cx, format!("{label} · 1, 2 ou 4 vues de la scène ({keys})"))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.set_view_count(next_count(count), window.scale_factor());
                    cx.notify();
                }),
            )
    }

    /// The view under a window point, if the scene shows several.
    pub(super) fn view_index_at(&self, point: gpui::Point<gpui::Pixels>, scale: f32) -> Option<usize> {
        let [x, y] = self.point_in_viewport(point, scale);
        self.views.iter().position(|view| {
            let [left, top, width, height] = view.rect;
            x >= left && x < left + width && y >= top && y < top + height
        })
    }

    /// The size of the shared image the views tile.
    fn image_size(&self) -> [f32; 2] {
        self.views.iter().fold([0., 0.], |size, view| [size[0].max(view.rect[0] + view.rect[2]), size[1].max(view.rect[1] + view.rect[3])])
    }

    /// Godot placed the views: two, then four, then the click in the top view makes it active.
    pub(super) fn verify_views_message(&mut self) -> Option<TestInput> {
        let axes: Vec<&str> = self.views.iter().map(|view| view.axis.as_str()).collect();
        match self.test.step {
            2 => {
                assert_eq!(axes, ["", "top"]);
                let [width, height] = self.image_size();
                assert_eq!(self.views[0].rect, [0., 0., (width / 2.).floor(), height], "{:?}", self.views);
                println!("VIEWS TWO PASS a perspective view and a view from above, side by side");
                self.test.step = 3;
                Some(TestInput::Views("four"))
            }
            3 => {
                assert_eq!(axes, ["", "top", "front", "right"]);
                assert_eq!(self.active_view, 0);
                println!("VIEWS FOUR PASS perspective, top, front and right views in a grid");
                self.test.step = 4;
                // A click in a corner of the top view makes it the active view.
                let [x, y, width, height] = self.views[1].rect;
                let size = self.image_size();
                Some(TestInput::Click(self.test_viewport_point([x + width * 0.06, y + height * 0.06], size)))
            }
            4 => {
                assert_eq!(self.active_view, 1, "the click activates the top view");
                println!("VIEWS ACTIVE PASS the top view is active after a click in it");
                self.test.step = 5;
                None
            }
            9 => {
                // The top view looks through the scene camera; the others keep their own.
                assert!(self.views[1].camera_view == "ViewsCamera" && self.views[1].copied, "{:?}", self.views);
                assert!(self.views.iter().enumerate().all(|(index, view)| index == 1 || view.camera_view.is_empty()));
                println!("VIEWS CAMERA PASS the top view looks through ViewsCamera, the other views keep their editor camera");
                self.test.step = 10;
                let [x, y, width, height] = self.views[0].rect;
                let size = self.image_size();
                Some(TestInput::Click(self.test_viewport_point([x + width * 0.06, y + height * 0.06], size)))
            }
            10 => {
                assert_eq!(self.active_view, 0, "a click in the perspective view activates it");
                assert!(self.camera_view.is_none(), "the perspective view has no camera preview");
                assert!(self.views[1].camera_view == "ViewsCamera" && self.views[1].copied, "{:?}", self.views);
                println!("VIEWS CAMERA KEPT PASS the perspective view is active again, the top view still looks through ViewsCamera");
                // The views change once the click is over: Godot answers it with a selection.
                self.test.step = 11;
                None
            }
            12 => {
                assert_eq!(self.views.len(), 1);
                assert_eq!(self.active_view, 0);
                self.save();
                assert!(!self.document.dirty(), "{}", self.status);
                println!("VIEWS PASS");
                self.test.step = QUIT_STEP;
                None
            }
            _ => None,
        }
    }

    /// Godot shows the scene camera in the active view: ask where the views are now.
    pub(super) fn verify_views_camera(&mut self) -> Option<TestInput> {
        if self.test.step == 8 {
            assert_eq!(self.camera_view.as_deref(), Some("ViewsCamera"));
            assert_eq!(self.active_view, 1);
            self.test.step = 9;
            // The same layout again: Godot only reports the views.
            self.send("views 4");
        }
        None
    }

    /// Godot counted the other views whose image shows the gizmo.
    pub(super) fn verify_gizmo_views(&mut self, drawn: usize, others: usize) -> Option<TestInput> {
        assert_eq!((drawn, others), (3, 3), "every other view draws the gizmo");
        println!("VIEWS MIRROR PASS the perspective, front and right views draw the gizmo too");
        self.test.step = 7;
        self.send("gizmo_probe 0");
        None
    }

    /// Godot answered a selection: pick ExtraFloor1 in the top view, then move it with the gizmo there.
    pub(super) fn verify_views_selection(&mut self) -> Option<TestInput> {
        match self.test.step {
            1 => {
                self.test.step = 2;
                Some(TestInput::Views("button"))
            }
            5 => {
                self.test.step = 6;
                self.send("selection_probe ExtraFloor1");
                None
            }
            6 => {
                assert_eq!(self.selected_paths.as_slice(), ["ExtraFloor1"]);
                assert_eq!(self.active_view, 1);
                println!("VIEWS PICK PASS ExtraFloor1 picked in the orthographic top view");
                self.send("gizmo_views_probe");
                None
            }
            11 => {
                self.test.step = 12;
                Some(TestInput::Views("one"))
            }
            7 => {
                let text = self.document.text();
                let start = text.find("[node name=\"ExtraFloor1\"").expect("ExtraFloor1 section");
                let line = text[start..].lines().find(|line| line.starts_with("transform = ")).expect("ExtraFloor1 transform").to_owned();
                let values: Vec<f64> = line
                    .trim_start_matches("transform = Transform3D(")
                    .trim_end_matches(')')
                    .split(", ")
                    .map(|value| value.parse().expect("a number"))
                    .collect();
                assert!(values[9] > 19.01 && values[10] == -3. && values[11] == 17. && values[..9] == [1., 0., 0., 0., 1., 0., 0., 0., 1.], "{line}");
                println!("VIEWS GIZMO PASS the X handle in the top view moved ExtraFloor1 along X only: {line}");
                // The active top view looks through a camera of the scene.
                self.test.step = 8;
                self.set_camera_view("ViewsCamera");
                None
            }
            _ => None,
        }
    }
}

/// The button and shortcuts of the views test.
pub(super) fn verify_step(step: &str, entity: &gpui::WeakEntity<Workbench>, window: &mut gpui::Window, cx: &mut gpui::App) {
    use crate::run_test_input;
    match step {
        "button" => {
            window.draw(cx).clear(cx);
            let point = entity.update(cx, |this, _| *this.test.points.get("views").expect("the views button was drawn")).unwrap();
            run_test_input(TestInput::Click(point), window, cx);
        }
        "one" | "four" => {
            let count = if step == "one" { 1 } else { 4 };
            let key = entity.update(cx, |this, _| {
                let key = Command::Views(count).shortcuts(this.keymap())[0];
                this.key_equivalents.apply(key)
            }).unwrap();
            window.draw(cx).clear(cx);
            crate::test_key(&key, window, cx);
        }
        step => panic!("unknown views step {step}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_through_one_two_and_four_views() {
        assert_eq!([next_count(1), next_count(2), next_count(4)], [2, 4, 1]);
        let keys: std::collections::HashSet<_> = ViewAxis::ALL.iter().map(|axis| axis.key()).collect();
        assert_eq!(keys.len(), ViewAxis::ALL.len());
    }
}
